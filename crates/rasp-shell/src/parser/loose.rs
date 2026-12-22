use super::{Parser, quote};
use crate::ast::{ArithmExpr, BinaryArithm, DblQuoted, Lit, ParamExp, Stmt, Word, WordPart};
use crate::error::Res;
use crate::lexer::{is_number, is_single_param, valid_name};
use crate::token::Token;

const TRANSFORMS: &str = "akuAEKLPUQ#";

fn name_end(text: &str) -> usize {
    text.bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
        .count()
}

fn after_index(text: &str) -> Option<&str> {
    let mut open = 0_usize;
    for (at, c) in text.char_indices() {
        match c {
            '[' => open += 1,
            ']' if open == 1 => return text.get(at + 1..),
            ']' => open -= 1,
            '\n' => return None,
            _ => {}
        }
    }
    None
}

fn known_param(text: &str, prefix: Option<char>) -> bool {
    let body = text
        .get(usize::from(prefix.is_some())..)
        .unwrap_or_default();
    let name = body.get(..name_end(body)).unwrap_or_default();
    let name = if name.is_empty() && body.starts_with(is_single_param) {
        body.get(..1).unwrap_or_default()
    } else if is_number(name) || valid_name(name) {
        name
    } else {
        return false;
    };
    let mut rest = body.get(name.len()..).unwrap_or_default();
    if rest.starts_with('[') && valid_name(name) {
        rest = after_index(rest).unwrap_or_default();
    }
    let mut chars = rest.chars();
    let (first, second, third) = (chars.next(), chars.next(), chars.next());
    match first {
        None | Some('}') => true,
        _ if prefix == Some('#') => false,
        Some('@' | '*') if prefix.is_some() && second == Some('}') => true,
        Some('@') => third == Some('}') && second.is_some_and(|c| TRANSFORMS.contains(c)),
        Some('\\') => second == Some('\n'),
        Some(c) => "/:^,+-?=%#".contains(c),
    }
}

fn is_operator(text: &str) -> bool {
    let bare = text.trim_matches(['"', '\'', '\\']);
    let flag = bare.strip_prefix('-');
    flag.is_some_and(|flag| flag.bytes().all(|b| b.is_ascii_alphabetic()))
        || (!bare.is_empty() && bare.bytes().all(|b| b"=!<>~".contains(&b)))
}

fn split_word(word: Word, at: u32) -> (Word, Word) {
    let (mut before, mut after) = (Word::default(), Word::default());
    for part in word.parts {
        let start = part.pos();
        match part {
            WordPart::Lit(mut lit) if start.offset() < at && lit.end.offset() > at => {
                let len = (at - start.offset()) as usize;
                let pos = start.add_len(len);
                if let Some(value) = lit.value.get(len..).map(str::to_owned) {
                    lit.value.truncate(len);
                    let end = std::mem::replace(&mut lit.end, pos);
                    after.parts.push(WordPart::Lit(Lit { pos, end, value }));
                }
                before.parts.push(WordPart::Lit(lit));
            }
            part if start.offset() < at => before.parts.push(part),
            part => after.parts.push(part),
        }
    }
    (before, after)
}

impl Parser<'_> {
    fn rest(&self) -> &str {
        usize::try_from(self.next_pos().offset())
            .ok()
            .and_then(|at| self.src.get(at..))
            .unwrap_or_default()
    }

    pub(super) fn split_operators(&self, args: Vec<Word>) -> Vec<Word> {
        let mut found = Vec::with_capacity(args.len());
        let mut bracket = false;
        for mut word in args {
            if found.is_empty() {
                bracket = matches!(word.parts.as_slice(), [WordPart::Lit(lit)] if lit.value == "[");
            }
            while bracket && let Some(at) = self.glued(&word) {
                let (before, after) = split_word(word, at);
                found.push(before);
                word = after;
            }
            found.push(word);
        }
        found
    }

    fn glued(&self, word: &Word) -> Option<u32> {
        let (start, stop) = (word.pos().offset() as usize, word.end().offset() as usize);
        let next = self.plain.partition_point(|at| *at <= start);
        let at = *self.plain.get(next).filter(|at| **at < stop)?;
        self.src
            .get(start..at)
            .filter(|text| is_operator(text))
            .and_then(|_| u32::try_from(at).ok())
    }

    pub(super) fn odd_param(&self) -> bool {
        let rest = self.rest();
        let mut chars = rest.chars();
        let (first, second, third) = (chars.next(), chars.next(), chars.next());
        let named =
            second.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || is_single_param(c));
        let length = first == Some('#') && matches!(second, Some('?' | '-')) && third != Some('}');
        let prefix = first.filter(|c| matches!(c, '#' | '!') && named && !length);
        !known_param(rest, prefix)
    }

    pub(super) fn loose_param(&mut self, pe: &mut ParamExp, old: u32) -> Res<()> {
        let rest = self.rest();
        let pos = self.next_pos();
        let len = match name_end(rest) {
            0 => usize::from(rest.starts_with(|c| c != '$' && is_single_param(c))),
            len => len,
        };
        if let Some(name) = rest.get(..len).filter(|name| !name.is_empty()) {
            pe.param = Some(Lit {
                pos,
                end: pos.add_len(len),
                value: name.to_owned(),
            });
        }
        let word = self.loose_word()?;
        pe.nested = Some(WordPart::Double(DblQuoted {
            left: pos,
            right: self.pos,
            dollar: false,
            parts: word.parts,
        }));
        self.quote = old;
        pe.rbrace = self.matched(pe.dollar, Token::DollBrace, Token::RightBrace)?;
        Ok(())
    }

    fn loose_word(&mut self) -> Res<Word> {
        self.quote = quote::PARAM_EXP_EXP;
        self.next()?;
        Ok(self.get_word()?.unwrap_or_default())
    }

    pub(super) fn more_index(&mut self, first: ArithmExpr) -> Res<ArithmExpr> {
        if !self.wide || self.tok != Token::RightBrack || self.r != '[' {
            return Ok(first);
        }
        let left = self.next_pos();
        _ = self.rune();
        self.enter_node()?;
        let second = self.index_expr(left)?;
        let y = self.more_index(second)?;
        self.leave_node();
        Ok(ArithmExpr::Binary(Box::new(BinaryArithm {
            op: Token::Comma,
            x: first,
            y,
        })))
    }

    fn is_flag(&self) -> bool {
        let letters = self.val.strip_prefix('-').filter(|_| self.loose);
        letters
            .is_some_and(|text| !text.is_empty() && text.bytes().all(|b| b.is_ascii_alphabetic()))
    }

    pub(super) fn unknown_test(&self) -> Option<Token> {
        self.is_flag().then_some(Token::TsExists)
    }

    pub(super) fn unknown_operator(&self) -> Option<Token> {
        self.is_flag().then_some(Token::TsNewer)
    }

    pub(super) fn empty_test(&self) -> bool {
        self.loose && self.rest().trim_start_matches([' ', '\t']).starts_with(']')
    }

    pub(super) fn plain_let(&self) -> bool {
        let rest = self.rest().trim_start_matches([' ', '\t']);
        self.loose && (rest.is_empty() || rest.starts_with(['=', '\n', ';', '&', '|', ')', '#']))
    }

    pub(super) fn loose_negation(&mut self, stmt: &mut Stmt) -> Res<()> {
        while self.loose && self.got_rsrv("!")?.is_some() {
            stmt.negated = true;
        }
        Ok(())
    }
}
