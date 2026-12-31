use super::{Parser, Res};
use crate::ast::File;
use crate::error::ParseError;
use crate::lexer::EOF;
use crate::pos::Pos;
use crate::token::Token;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slip {
    GluedBrace,
    Parameters,
    CallParen,
    NoBody,
    EmptyGroup,
    OpenGroup,
    NestedCommand,
    NestedGroup,
    ExtraParen,
    ExtraClose,
    Extra,
}

#[derive(Debug)]
pub struct Stop {
    pub at: usize,
    pub open: Vec<usize>,
    pub error: ParseError,
}

#[derive(Debug)]
pub struct Reading {
    pub file: File,
    pub slips: Vec<(Slip, usize)>,
    pub stop: Option<Stop>,
}

#[derive(Debug, Default)]
pub(crate) struct Loose {
    slips: Vec<(Slip, usize)>,
    open: Vec<usize>,
    wants_statement: bool,
    retries: usize,
}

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
    let loose = parser.loose.take().map(|loose| *loose).unwrap_or_default();
    let mut slips = loose.slips;
    let (stmts, last, stop) = match read {
        Ok((stmts, last)) => {
            if parser.tok != Token::Eof {
                let slip = match parser.tok {
                    Token::LeftParen | Token::DblLeftParen => Slip::ExtraParen,
                    _ if parser.ends_a_list() => Slip::ExtraClose,
                    _ => Slip::Extra,
                };
                slips.push((slip, at(parser.pos)));
            }
            (stmts, last, None)
        }
        Err(error) => {
            let mut stmts = std::mem::take(&mut parser.finished);
            stmts.sort_by_key(|stmt| stmt.position.offset());
            let stop = Stop {
                at: parser.failed_at(loose.wants_statement),
                open: loose.open,
                error,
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

fn at(pos: Pos) -> usize {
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
            loose.slips.push((slip, place));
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
            return start + len;
        }
        start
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
            self.slip(Slip::GluedBrace, inside);
            self.jump(inside);
            self.tok = Token::LitWord;
            "{".clone_into(&mut self.val);
        }
        is_glued
    }

    pub(crate) fn split_closing_brace(&mut self) {
        if self.is_loose()
            && matches!(self.tok, Token::LitWord | Token::Lit)
            && self.val.starts_with('}')
            && self.val.len() > 1
        {
            self.jump(self.pos.add_col(1));
            self.tok = Token::LitWord;
            "}".clone_into(&mut self.val);
        }
    }

    pub(crate) fn skip_parameters(&mut self) -> Res<()> {
        if !self.is_loose() || self.tok == Token::RightParen {
            return Ok(());
        }
        self.slip(Slip::Parameters, self.pos);
        while !matches!(self.tok, Token::RightParen | Token::Eof) {
            self.next()?;
        }
        Ok(())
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
        self.tok = tok;
        self.slip(slip, mark.at);
        let len = i32::try_from(tok.text().len()).unwrap_or(1);
        self.jump(mark.at.add_col(len));
        self.pos = mark.at;
    }
}
