use super::{Parser, quote};
use crate::ast::{ArithmExpr, BinaryArithm, DblQuoted, Lit, ParamExp, Stmt, Word, WordPart};
use crate::error::Res;
use crate::lexer::{is_number, is_single_param, valid_name};
use crate::pos::Pos;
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
        let Some(after) = after_index(rest) else {
            return false;
        };
        rest = after;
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

impl Parser<'_> {
    fn rest(&self) -> &str {
        usize::try_from(self.next_pos().offset())
            .ok()
            .and_then(|at| self.src.get(at..))
            .unwrap_or_default()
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

    pub(super) fn key_index(&mut self, left: Pos) -> Res<ArithmExpr> {
        let old = std::mem::replace(&mut self.quote, quote::ZSH_SUBSCRIPT);
        let depth = std::mem::replace(&mut self.zsh_sub_depth, 0);
        self.next()?;
        let word = self.get_word()?.unwrap_or_default();
        self.quote = old;
        self.zsh_sub_depth = depth;
        self.matched_arithm(left, Token::LeftBrack, Token::RightBrack)?;
        Ok(ArithmExpr::Word(word))
    }

    pub(super) fn more_index(&mut self, first: ArithmExpr) -> Res<ArithmExpr> {
        if !self.wide || self.tok != Token::RightBrack || self.r != '[' {
            return Ok(first);
        }
        let left = self.next_pos();
        _ = self.rune();
        self.next()?;
        self.enter_node()?;
        let second = self.follow_arithm(Token::LeftBrack, left)?;
        let y = self.more_index(second)?;
        self.leave_node();
        Ok(ArithmExpr::Binary(Box::new(BinaryArithm {
            op: Token::Comma,
            x: first,
            y,
        })))
    }

    pub(super) fn plain_let(&self) -> bool {
        self.loose && self.rest().trim_start_matches([' ', '\t']).starts_with('=')
    }

    pub(super) fn loose_negation(&mut self, stmt: &mut Stmt) -> Res<()> {
        while self.loose && self.got_rsrv("!")?.is_some() {
            stmt.negated = true;
        }
        Ok(())
    }

    pub(super) fn loose_paren(&mut self, args: &mut Vec<Word>) -> Res<bool> {
        let text = match self.tok {
            Token::LeftParen => "(",
            Token::RightParen => ")",
            _ => return Ok(false),
        };
        let bracket = args
            .first()
            .and_then(Word::lit)
            .is_some_and(|name| name == "[");
        if !self.loose || !bracket {
            return Ok(false);
        }
        args.push(Word {
            parts: vec![WordPart::Lit(Lit {
                pos: self.pos,
                end: self.pos.add_len(1),
                value: text.to_owned(),
            })],
        });
        self.next()?;
        Ok(true)
    }
}
