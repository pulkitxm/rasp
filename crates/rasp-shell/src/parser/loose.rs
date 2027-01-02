use super::{Parser, Res, quote};
use crate::ast::{File, Lit, ParamExp, Stmt};
use crate::lexer::EOF;
use crate::pos::Pos;
use crate::token::Token;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slip {
    GluedBrace,
    Glued,
    Parameters,
    CallParen,
    NoBody,
    EmptyGroup,
    OpenGroup,
    NestedCommand,
    NestedGroup,
    Decimals,
    GluedBracket,
    IndentedEnd,
    NoDo,
    ExtraParen,
    ExtraClose,
    Extra,
    ExtraWord,
    AfterTest,
    IfWithoutThen,
    NoThen,
    IfWithoutFi,
    NoFi,
    DoWithoutDone,
    NoDone,
}

#[derive(Debug)]
pub struct Stop {
    pub at: usize,
    pub open: Vec<usize>,
    pub text: String,
}

#[derive(Debug)]
pub struct Reading {
    pub file: File,
    pub slips: Vec<(Slip, (usize, usize))>,
    pub stop: Option<Stop>,
}

#[derive(Debug, Default)]
pub(crate) struct Loose {
    slips: Vec<(Slip, (usize, usize))>,
    open: Vec<usize>,
    wants_statement: bool,
    retries: usize,
}

const NUMERIC: &[&str] = &["-eq", "-ne", "-lt", "-le", "-gt", "-ge"];

const MOST_RETRIES: usize = 200;

pub(crate) struct Mark {
    at: Pos,
    quote: u32,
    spaced: bool,
    word_cont: bool,
    naked_index: bool,
    open_nodes: u32,
    buried_hdocs: usize,
    heredocs: usize,
    comments: usize,
    slips: usize,
    open: usize,
    finished: usize,
}

const RESERVED: &[&str] = &[
    "}", "then", "elif", "else", "fi", "do", "done", "esac", "]]",
];

pub(crate) fn read(src: &str, lang: super::Lang) -> Reading {
    let mut parser = Parser::new(src, lang, crate::INLINE_NESTING);
    parser.loose = Some(Box::default());
    _ = parser.rune();
    let read = super::check_size(src)
        .and_then(|()| parser.next())
        .and_then(|()| parser.stmt_list(&[]))
        .and_then(|read| parser.do_heredocs().map(|()| read));
    let loose = parser.loose.take().map_or_default(|loose| *loose);
    let mut slips = loose.slips;
    let (stmts, last, stop) = match read {
        Ok((stmts, last)) => {
            let stop = behind_the_last(&mut parser, &mut slips);
            (stmts, last, stop)
        }
        Err(error) => {
            let mut stop_at = parser.failed_at(loose.wants_statement);
            let read = src.get(..stop_at).unwrap_or_default().trim_end();
            let in_test = read
                .strip_suffix("]]")
                .filter(|_| parser.quote == quote::TEST_EXPR);
            if let Some(inside) = in_test {
                stop_at = read.len();
                if inside.ends_with(char::is_whitespace) {
                    stop_at -= 1;
                } else {
                    slips.push((Slip::GluedBracket, (stop_at, stop_at)));
                }
            } else if parser.tok == Token::LeftParen
                && !parser.spaced
                && parser.quote == quote::TEST_EXPR
            {
                slips.push((Slip::CallParen, (at(parser.pos), at(parser.pos))));
            }
            let mut stmts = std::mem::take(&mut parser.finished);
            stmts.sort_by_key(|stmt| stmt.position.offset());
            let stop = Stop {
                at: stop_at,
                open: loose.open,
                text: error.text().to_owned(),
            };
            (stmts, Vec::new(), Some(stop))
        }
    };
    Reading {
        file: File {
            stmts,
            last,
            comments: parser.comments,
        },
        slips,
        stop,
    }
}

fn behind_the_last(
    parser: &mut Parser<'_>,
    slips: &mut Vec<(Slip, (usize, usize))>,
) -> Option<Stop> {
    let slip = match parser.tok {
        Token::Eof => return None,
        Token::LeftParen | Token::DblLeftParen => Slip::ExtraParen,
        _ if parser.ends_a_list() => Slip::ExtraClose,
        _ => Slip::Extra,
    };
    let start = at(parser.pos);
    let before = parser.src.get(..start).unwrap_or_default();
    if slip == Slip::Extra && !before.trim_end().ends_with("]]") {
        match parser.get_word() {
            Ok(Some(word)) => {
                slips.push((slip, (start, start)));
                slips.push((Slip::ExtraWord, (start, at(word.end()))));
                return None;
            }
            Ok(None) => {}
            Err(error) => {
                return Some(Stop {
                    at: parser.src.len(),
                    open: vec![start],
                    text: error.text().to_owned(),
                });
            }
        }
    } else if slip == Slip::Extra {
        slips.push((slip, (start, start)));
        slips.push((Slip::AfterTest, (start, start)));
        return None;
    }
    slips.push((slip, (start, start)));
    None
}

#[must_use]
pub fn names_function(name: &str) -> bool {
    !name.contains([
        '{', '}', '[', ']', '%', '!', '*', '~', '=', '\\', '"', '\'', '$',
    ])
}

fn closing_brace(text: &str, in_quotes: bool) -> Option<usize> {
    let mut depth = 0_usize;
    let mut quoted = in_quotes;
    let mut bytes = text.bytes().enumerate().peekable();
    while let Some((at, byte)) = bytes.next() {
        match byte {
            b'\\' => _ = bytes.next(),
            b'"' => quoted = !quoted,
            b'\'' if !quoted => _ = bytes.find(|(_, byte)| *byte == b'\''),
            b'$' if bytes.next_if(|(_, byte)| *byte == b'{').is_some() => depth += 1,
            b'}' if depth == 0 => return Some(at),
            b'}' => depth -= 1,
            _ => {}
        }
    }
    None
}

const fn at(pos: Pos) -> usize {
    pos.offset() as usize
}

impl Parser<'_> {
    pub(crate) const fn is_loose(&self) -> bool {
        self.loose.is_some()
    }

    pub(crate) fn opened(&mut self, pos: Pos) {
        if let Some(loose) = &mut self.loose {
            loose.open.push(at(pos));
        }
    }

    pub(crate) fn closed(&mut self) {
        if let Some(loose) = &mut self.loose {
            _ = loose.open.pop();
        }
    }

    pub(crate) fn slip(&mut self, slip: Slip, pos: Pos) {
        let place = if self.tok == Token::Eof {
            self.src.len()
        } else {
            at(pos)
        };
        if let Some(loose) = &mut self.loose {
            loose.slips.push((slip, (place, place)));
        }
    }

    pub(crate) fn kept<T>(&mut self, read: Res<T>, stmts: &mut Vec<Stmt>) -> Res<T> {
        if read.is_err() && self.is_loose() {
            self.finished.append(stmts);
        }
        read
    }

    pub(crate) fn unended<T>(&mut self, read: &Res<T>, start: Pos, slips: [Slip; 2]) {
        if read.is_err() && self.is_loose() {
            let [left, right] = slips;
            self.slip_over(left, start, start);
            self.slip(right, self.pos);
        }
    }

    pub(crate) fn slip_over(&mut self, slip: Slip, start: Pos, end: Pos) {
        if let Some(loose) = &mut self.loose {
            loose.slips.push((slip, (at(start), at(end))));
        }
    }

    pub(crate) fn wants_statement(&mut self, wants: bool) {
        if let Some(loose) = &mut self.loose {
            loose.wants_statement = wants;
        }
    }

    pub(crate) fn ends_a_list(&self) -> bool {
        match self.tok {
            Token::LitWord => RESERVED.contains(&self.val.as_str()),
            Token::RightParen
            | Token::DblSemicolon
            | Token::SemiAnd
            | Token::DblSemiAnd
            | Token::SemiOr => true,
            _ => false,
        }
    }

    fn failed_at(&self, wants_statement: bool) -> usize {
        if self.tok == Token::Eof || self.r == EOF && self.tok == Token::Illegal {
            return self.src.len();
        }
        let start = at(self.pos);
        if wants_statement && self.ends_a_list() {
            let len = match self.tok {
                Token::LitWord => self.val.len(),
                tok => tok.text().len(),
            };
            return self.past_blanks(start + len);
        }
        let rest = self.src.get(start..).unwrap_or_default();
        if rest.starts_with('#') {
            return start + rest.find('\n').unwrap_or(rest.len());
        }
        start + usize::from(rest.starts_with(['<', '>']))
    }

    fn past_blanks(&self, from: usize) -> usize {
        let rest = self.src.get(from..).unwrap_or_default();
        from + rest.len() - rest.trim_start_matches([' ', '\t']).len()
    }

    pub(crate) fn indented_ends(&mut self, start: usize, end: &str) {
        let src = self.src;
        let mut at = start;
        for line in src.get(start..).unwrap_or_default().split_inclusive('\n') {
            let text = line.trim_end_matches('\n');
            if text != end
                && text.trim_start_matches([' ', '\t']) == end
                && let Some(loose) = &mut self.loose
            {
                loose.slips.push((Slip::IndentedEnd, (at, at)));
            }
            at += line.len();
        }
    }

    pub(crate) fn forgive_decimals(&mut self, from: Pos) {
        if let Some(loose) = &mut self.loose {
            loose
                .slips
                .retain(|(slip, (start, _))| *slip != Slip::Decimals || *start < at(from));
        }
    }

    pub(crate) fn jump(&mut self, pos: Pos) {
        self.bsp = at(pos);
        self.line = pos.line();
        self.col = pos.col();
        self.w = 0;
        self.r = '\0';
        self.lit_active = false;
        _ = self.rune();
    }

    pub(crate) fn split_brace(&mut self) -> bool {
        let is_glued = self.is_loose()
            && matches!(self.tok, Token::LitWord | Token::Lit)
            && self.val.starts_with('{')
            && !self.is_word("{");
        if is_glued {
            let inside = self.pos.add_col(1);
            if !self.val.starts_with("{#") {
                self.slip(Slip::GluedBrace, inside);
            }
            self.jump(inside);
            self.tok = Token::LitWord;
            "{".clone_into(&mut self.val);
        }
        is_glued
    }

    pub(crate) fn is_before_return(&self) -> bool {
        self.src.as_bytes().get(at(self.pos) + 1) == Some(&b'\r')
    }

    pub(crate) fn split_not(&mut self) {
        let start = at(self.pos);
        let is_glued = self.is_loose()
            && matches!(self.tok, Token::LitWord | Token::Lit | Token::GlobExcl)
            && !self.is_word("!")
            && self
                .src
                .get(start..)
                .is_some_and(|rest| rest.starts_with('!'));
        if is_glued {
            let behind = self.pos.add_col(1);
            self.slip(Slip::Glued, behind);
            self.jump(behind);
            self.tok = Token::LitWord;
            "!".clone_into(&mut self.val);
        }
    }

    pub(crate) fn split_operator(&mut self) {
        if !self.is_loose() || !matches!(self.tok, Token::LitWord | Token::Lit) {
            return;
        }
        let word = self.val.as_str();
        let is_named = |name: &&&str| {
            word.strip_prefix(**name)
                .is_some_and(|rest| !rest.starts_with(|letter: char| letter.is_alphabetic()))
        };
        let found = ["==", "=~", "!=", "="]
            .iter()
            .find(|sign| word.starts_with(**sign))
            .or_else(|| NUMERIC.iter().find(is_named));
        let Some(sign) = found.filter(|sign| self.tok == Token::Lit || sign.len() < word.len())
        else {
            return;
        };
        let behind = self.pos.add_len(sign.len());
        self.slip(Slip::Glued, behind);
        self.jump(behind);
        self.tok = Token::LitWord;
        (*sign).clone_into(&mut self.val);
    }

    pub(crate) fn split_closing_brace(&mut self) {
        if self.is_loose()
            && matches!(self.tok, Token::LitWord | Token::Lit)
            && self.val.starts_with('}')
            && (self.val.len() > 1 || self.tok == Token::Lit)
        {
            self.jump(self.pos.add_col(1));
            self.tok = Token::LitWord;
            "}".clone_into(&mut self.val);
        }
    }

    pub(crate) fn skip_parameters(&mut self) -> Res<bool> {
        if !self.is_loose() || self.tok == Token::RightParen {
            return Ok(true);
        }
        self.slip(Slip::Parameters, self.pos);
        let rest = self.src.get(at(self.pos)..).unwrap_or_default();
        let end = rest.find(['(', ')', '{', '}', '\n']);
        if end.is_none_or(|end| rest.as_bytes().get(end) != Some(&b')')) {
            return Ok(false);
        }
        while !matches!(self.tok, Token::RightParen | Token::Eof) {
            self.next()?;
        }
        Ok(true)
    }

    pub(crate) fn mark(&self) -> Option<Mark> {
        let loose = self
            .loose
            .as_ref()
            .filter(|loose| loose.retries < MOST_RETRIES)?;
        Some(Mark {
            at: self.pos,
            quote: self.quote,
            spaced: self.spaced,
            word_cont: self.word_cont,
            naked_index: self.naked_index,
            open_nodes: self.open_nodes,
            buried_hdocs: self.buried_hdocs,
            heredocs: self.heredocs.len(),
            comments: self.comments.len(),
            slips: loose.slips.len(),
            open: loose.open.len(),
            finished: self.finished.len(),
        })
    }

    pub(crate) fn back_to_command(&mut self, mark: &Mark, slip: Slip, tok: Token) {
        self.back_to(mark);
        self.tok = tok;
        self.slip(slip, mark.at);
        let len = i32::try_from(tok.text().len()).unwrap_or(1);
        self.jump(mark.at.add_col(len));
        self.pos = mark.at;
    }

    pub(crate) fn unknown_expansion(&mut self, mark: &Mark) -> Res<Option<ParamExp>> {
        let src = self.src;
        let text = src.get(at(mark.at) + 2..).unwrap_or_default();
        if text.starts_with([' ', '\t', '\n', '|']) {
            return Ok(None);
        }
        let in_quotes = mark.quote == quote::DBL_QUOTES;
        let Some(len) = closing_brace(text, in_quotes) else {
            return Ok(None);
        };
        self.back_to(mark);
        let inside = text.get(..len).unwrap_or_default();
        let name_start = mark.at.add_col(2);
        let inner = inside.trim_start_matches(['!', '#', '"', '\'']);
        let name = inner
            .split(|letter: char| !letter.is_ascii_alphanumeric() && letter != '_')
            .next()
            .filter(|name| crate::lexer::valid_name(name))
            .unwrap_or("_");
        let lines = inside.bytes().filter(|byte| *byte == b'\n').count();
        let mut rbrace = name_start.add_len(len);
        if lines > 0 {
            let line = mark.at.line() + u32::try_from(lines).unwrap_or_default();
            rbrace = Pos::new(rbrace.offset(), line, 1);
        }
        self.jump(rbrace.add_col(1));
        self.next()?;
        Ok(Some(ParamExp {
            dollar: mark.at,
            rbrace,
            param: Some(Lit {
                pos: name_start,
                end: name_start.add_len(name.len()),
                value: name.into(),
            }),
            ..ParamExp::default()
        }))
    }

    fn back_to(&mut self, mark: &Mark) {
        self.quote = mark.quote;
        self.spaced = mark.spaced;
        self.word_cont = mark.word_cont;
        self.naked_index = mark.naked_index;
        self.open_nodes = mark.open_nodes;
        self.buried_hdocs = mark.buried_hdocs;
        self.heredocs.truncate(mark.heredocs);
        self.comments.truncate(mark.comments);
        self.finished.truncate(mark.finished);
        if let Some(loose) = &mut self.loose {
            loose.slips.truncate(mark.slips);
            loose.open.truncate(mark.open);
            loose.retries += 1;
        }
    }
}
