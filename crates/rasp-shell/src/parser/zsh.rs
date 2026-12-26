use super::{Lang, Parser};
use crate::ast::{Block, CaseItem, Lit, WordPart};
use crate::error::Res;
use crate::lexer::{EOF, ESC_NEWL};
use crate::pos::Pos;
use crate::token::Token;

pub(super) fn subscript_flags_valid(flags: &str) -> bool {
    let mut chars = flags.chars();
    while let Some(c) = chars.next() {
        match c {
            'w' | 'p' | 'f' | 'r' | 'R' | 'i' | 'I' | 'k' | 'K' | 'e' => {}
            's' | 'n' | 'b' => {
                let Some(delimiter) = chars.next() else {
                    return false;
                };
                if !chars.any(|c| c == delimiter) {
                    return false;
                }
            }
            _ => return false,
        }
    }
    true
}

fn lbrace_end(text: &str) -> usize {
    let mut depth = 0_i32;
    let mut bytes = text.bytes().enumerate();
    while let Some((at, b)) = bytes.next() {
        match b {
            b'\\' => _ = bytes.next(),
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return at + 1;
                }
            }
            _ => {}
        }
    }
    0
}

impl Parser<'_> {
    pub(super) fn zsh_flags(&mut self) -> Res<Lit> {
        let lparen = self.next_pos();
        _ = self.rune();
        self.pos = self.next_pos();
        self.new_lit(self.r);
        while self.r != EOF && self.r != ')' {
            _ = self.rune();
        }
        self.end_val();
        if self.r != ')' {
            self.tok = Token::Eof;
            return Err(self.matching_err(lparen, Token::LeftParen, Token::RightParen));
        }
        let flags = self.new_literal(self.pos, self.val.as_str());
        _ = self.rune();
        Ok(flags)
    }

    pub(super) fn zsh_glob_qualifier(&mut self) -> Res<WordPart> {
        let pos = self.pos;
        self.pos = self.next_pos();
        let mut depth = 1;
        self.new_lit(self.r);
        while self.r != EOF {
            match self.r {
                '\\' => _ = self.rune(),
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
            _ = self.rune();
        }
        if self.r != ')' {
            self.tok = Token::Eof;
            return Err(self.matching_err(pos, Token::LeftParen, Token::RightParen));
        }
        _ = self.rune();
        self.end_val();
        let lit = self.new_literal(pos, format!("({}", self.val));
        self.next()?;
        Ok(WordPart::Lit(lit))
    }

    pub(super) fn zsh_open_block(&mut self, lbrace: Pos) -> Res<Option<Block>> {
        if self.is_word("{}") {
            let last = std::mem::take(&mut self.acc_coms);
            self.next()?;
            return Ok(Some(Block {
                lbrace,
                rbrace: lbrace.add_col(1),
                stmts: Vec::new(),
                last,
            }));
        }
        let rest = match self.val.strip_prefix('{') {
            Some(rest)
                if matches!(self.tok, Token::LitWord | Token::Lit)
                    && self.val != "{}"
                    && !rest.starts_with('#') =>
            {
                rest.to_owned()
            }
            _ => return Ok(None),
        };
        let end = lbrace_end(&self.val);
        if end == 0 && self.zsh_brace_depth > 0 {
            self.zsh_brace_depth -= 1;
        }
        if rest.is_empty() {
            self.next()?;
            return self.block_body(lbrace).map(Some);
        }
        self.pos = self.pos.add_col(1);
        if let Some(eql) = self.eql_offs.as_mut()
            && *eql > 0
        {
            *eql -= 1;
        }
        let whole = self.tok == Token::LitWord && end == self.val.len();
        self.val = rest;
        if whole {
            let rbrace = self.pos.add_len(self.val.len().saturating_sub(1));
            if self.zsh_rbrace.is_valid() {
                self.zsh_kept_rbrace = rbrace;
            } else if self.r != '(' && !self.val.contains('\n') {
                _ = self.val.pop();
                self.zsh_rbrace = rbrace;
            }
        }
        self.block_body(lbrace).map(Some)
    }

    pub(super) fn zsh_case_group(&mut self, item: &mut CaseItem) -> Res<()> {
        if " \t\r\n;&|<>".contains(self.r) || self.r == EOF || self.r == ESC_NEWL {
            return Ok(());
        }
        let mut literals = Vec::new();
        let mut end = item.lparen;
        for word in &item.patterns {
            match word.lit() {
                Some(lit) if !lit.is_empty() && word.pos() == end.add_col(1) => literals.push(lit),
                _ => return Ok(()),
            }
            end = word.end();
        }
        if self.pos != end {
            return Ok(());
        }
        let group = Lit {
            pos: item.lparen,
            end: end.add_col(1),
            value: compact_str::format_compact!("({})", literals.join("|")),
        };
        item.lparen = Pos::NONE;
        let word_cont = std::mem::replace(&mut self.word_cont, true);
        self.next()?;
        self.word_cont = word_cont;
        let mut parts: Vec<WordPart> = vec![WordPart::Lit(group)];
        parts.append(&mut self.word_parts()?);
        item.patterns = vec![crate::ast::Word { parts }];
        Ok(())
    }

    pub(super) fn is_zsh(&self) -> bool {
        self.lang == Lang::Zsh
    }
}
