use super::{NOT_POSIX, Parser, follow_err, quote};
use crate::ast::{ArrayElem, ArrayExpr, Assign, Lit, Word, WordPart};
use crate::error::Res;
use crate::lexer::valid_name;
use crate::token::Token;

impl Parser<'_> {
    pub(crate) fn has_valid_ident(&self) -> bool {
        if !self.tok.is_lit() {
            return false;
        }
        let Some(end) = self.eql_offs.filter(|end| *end > 0) else {
            return self.r == '[';
        };
        let name = self.val.get(..end).unwrap_or_default();
        let name = if self.appends() {
            name.strip_suffix('+').unwrap_or(name)
        } else {
            name
        };
        valid_name(name)
    }

    fn appends(&self) -> bool {
        self.lang != super::Lang::Posix
    }

    pub(crate) fn get_assign(&mut self, need_equal: bool) -> Res<Assign> {
        let mut assign = self.assign(need_equal)?;
        if assign.naked || assign.array.is_some() || !self.zsh_split {
            return Ok(assign);
        }
        let part = self.new_literal(self.pos, self.val.as_str());
        match &mut assign.value {
            None => {
                assign.value = Some(Word {
                    parts: vec![WordPart::Lit(part)],
                });
            }
            Some(value) => match value.parts.last_mut() {
                Some(WordPart::Lit(last)) if last.end == self.pos => {
                    last.value.push_str(&self.val);
                    last.end = self.lit_end(last.pos);
                }
                _ => value.parts.push(WordPart::Lit(part)),
            },
        }
        self.next()?;
        Ok(assign)
    }

    fn assign(&mut self, need_equal: bool) -> Res<Assign> {
        let mut assign = Assign::default();
        if let Some(eql) = self.eql_offs.filter(|eql| *eql > 0) {
            self.named_assign(&mut assign, eql)?;
        } else if !self.indexed_assign(&mut assign, need_equal)? {
            return Ok(assign);
        }
        if self.spaced || self.stop_token() {
            return Ok(assign);
        }
        if assign.value.is_none() && self.tok == Token::LeftParen {
            self.opened(assign.pos());
            assign.array = Some(self.array()?);
            self.closed();
        } else if let Some(mut word) = self.get_word()? {
            match &mut assign.value {
                Some(value) => value.parts.append(&mut word.parts),
                None => assign.value = Some(word),
            }
        }
        Ok(assign)
    }

    fn named_assign(&mut self, assign: &mut Assign, eql: usize) -> Res<()> {
        let name = self.val.get(..eql).unwrap_or_default();
        let name = match name.strip_suffix('+') {
            Some(short) if self.appends() => {
                assign.append = true;
                short
            }
            _ => name,
        };
        let value = self.val.get(eql + 1..).unwrap_or_default();
        assign.name = Some(Lit {
            pos: self.pos,
            end: self.pos.add_len(name.len()),
            value: name.into(),
        });
        if !value.is_empty() {
            let mut lit = self.new_literal(self.pos.add_col(1), value);
            lit.pos = lit.pos.add_len(eql);
            assign.value = Some(Word {
                parts: vec![WordPart::Lit(lit)],
            });
        }
        self.next()
    }

    fn indexed_assign(&mut self, assign: &mut Assign, need_equal: bool) -> Res<bool> {
        let name = self.new_literal(self.pos, self.val.as_str());
        let start = name.pos;
        assign.name = Some(name);
        _ = self.rune();
        self.pos = self.pos.add_col(1);
        assign.index = Some(self.either_index()?);
        if self.spaced || self.stop_token() {
            if need_equal {
                return Err(follow_err(start, "a[b]", "`=`"));
            }
            assign.naked = true;
            return Ok(false);
        }
        if self.tok == Token::AssgnParen {
            if !self.is_zsh() && !self.is_loose() {
                return Err(self.cur_err("arrays cannot be nested"));
            }
            self.tok = Token::LeftParen;
            self.pos = self.pos.add_col(1);
            return Ok(true);
        }
        if self.val.starts_with('+') {
            assign.append = true;
            _ = self.val.remove(0);
            self.pos = self.pos.add_col(1);
        }
        if !self.val.starts_with('=') {
            let left = if assign.append { "a[b]+" } else { "a[b]" };
            return Err(follow_err(start, left, "`=`"));
        }
        self.pos = self.pos.add_col(1);
        _ = self.val.remove(0);
        if self.val.is_empty() {
            self.next()?;
        }
        Ok(true)
    }

    fn array(&mut self) -> Res<ArrayExpr> {
        self.check_lang(self.pos, NOT_POSIX, "arrays")?;
        let mut array = ArrayExpr {
            lparen: self.pos,
            ..ArrayExpr::default()
        };
        self.opened(self.pos);
        let new_quote = if self.lang.is_bash() || self.is_zsh() {
            quote::ARRAY_ELEMS
        } else {
            self.quote
        };
        let old = self.pre_nested(new_quote);
        self.next()?;
        _ = self.got(Token::Newl)?;
        while !matches!(self.tok, Token::Eof | Token::RightParen) {
            let elem = self.array_elem()?;
            array.elems.push(elem);
            _ = self.got(Token::Newl)?;
        }
        array.last = std::mem::take(&mut self.acc_coms);
        self.post_nested(old);
        array.rparen = self.matched(array.lparen, Token::LeftParen, Token::RightParen)?;
        self.closed();
        Ok(array)
    }

    fn array_elem(&mut self) -> Res<ArrayElem> {
        let mut elem = ArrayElem {
            comments: std::mem::take(&mut self.acc_coms),
            ..ArrayElem::default()
        };
        if self.tok == Token::LeftBrack {
            let left = self.pos;
            elem.index = Some(self.either_index()?);
            if self.tok == Token::AssgnParen {
                return Err(self.cur_err("arrays cannot be nested"));
            }
            self.follow(left, "[x]", Token::Assgn)?;
        }
        elem.value = self.get_word()?;
        if elem.value.is_none()
            && (elem.index.is_none()
                || !matches!(self.tok, Token::Newl | Token::RightParen | Token::LeftBrack))
        {
            return Err(self.cur_err("array element values must be words"));
        }
        if self
            .acc_coms
            .first()
            .is_some_and(|comment| comment.hash.line() == elem.end().line())
        {
            elem.comments.push(self.acc_coms.remove(0));
        }
        Ok(elem)
    }
}
