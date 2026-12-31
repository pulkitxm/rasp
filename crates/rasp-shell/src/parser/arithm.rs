use super::{Lang, Parser, Saved, Slip, ZSH, fail, follow_err, follow_err_exp, quote, show};
use crate::ast::{
    ArithmExpr, BinaryArithm, CallArithm, Lit, ParamExp, ParenArithm, UnaryArithm, Word, WordPart,
};
use crate::error::{ParseError, Res, quoted};
use crate::lexer::valid_name;
use crate::pos::Pos;
use crate::token::Token;

const ASSIGNS: &[Token] = &[
    Token::AddAssgn,
    Token::SubAssgn,
    Token::MulAssgn,
    Token::QuoAssgn,
    Token::RemAssgn,
    Token::AndAssgn,
    Token::OrAssgn,
    Token::XorAssgn,
    Token::ShlAssgn,
    Token::ShrAssgn,
    Token::Assgn,
    Token::AndBoolAssgn,
    Token::OrBoolAssgn,
    Token::XorBoolAssgn,
    Token::PowAssgn,
];

const LEVELS: &[&[Token]] = &[
    &[Token::OrOr, Token::DblCaret],
    &[Token::AndAnd],
    &[Token::Or],
    &[Token::Caret],
    &[Token::And],
    &[Token::Equal, Token::Nequal],
    &[Token::RdrIn, Token::RdrOut, Token::Lequal, Token::Gequal],
    &[Token::Hdoc, Token::AppOut],
    &[Token::Plus, Token::Minus],
    &[Token::Star, Token::Slash, Token::Perc],
];

fn is_name(expr: Option<&ArithmExpr>) -> bool {
    let Some(ArithmExpr::Word(word)) = expr else {
        return false;
    };
    match word.parts.as_slice() {
        [WordPart::Lit(lit)] => valid_name(&lit.value),
        [WordPart::Param(param)] => param.naked_index(),
        _ => false,
    }
}

fn binary(op: Token, x: ArithmExpr, y: ArithmExpr) -> ArithmExpr {
    ArithmExpr::Binary(Box::new(BinaryArithm { op, x, y }))
}

impl Parser<'_> {
    pub(crate) fn arithm_expr(&mut self, compact: bool) -> Res<Option<ArithmExpr>> {
        self.enter_node()?;
        let open_nodes = self.open_nodes;
        let mut value = self.arithm_assign(compact)?;
        while self.tok == Token::Comma && !(compact && self.spaced) {
            value = Some(self.arithm_operand(compact, value, Self::arithm_assign)?);
        }
        self.open_nodes = open_nodes;
        self.leave_node();
        Ok(value)
    }

    fn arithm_operand(
        &mut self,
        compact: bool,
        value: Option<ArithmExpr>,
        next: impl FnOnce(&mut Self, bool) -> Res<Option<ArithmExpr>>,
    ) -> Res<ArithmExpr> {
        let op = self.tok;
        let Some(value) = value else {
            return Err(self.missing_left());
        };
        self.enter_node()?;
        let pos = self.pos;
        self.next_arith_op(compact)?;
        let Some(y) = next(self, compact)? else {
            return Err(follow_err_exp(pos, op.text()));
        };
        Ok(binary(op, value, y))
    }

    fn missing_left(&self) -> ParseError {
        self.cur_err(format!("{} must follow an expression", show(self.tok)))
    }

    fn arithm_assign(&mut self, compact: bool) -> Res<Option<ArithmExpr>> {
        let value = self.arithm_ternary(compact)?;
        if !ASSIGNS.contains(&self.tok) || (compact && self.spaced) {
            return Ok(value);
        }
        let tok = self.tok;
        let pos = self.pos;
        let Some(value) = value.filter(|value| is_name(Some(value))) else {
            return Err(fail(pos, format!("{} must follow a name", show(tok))));
        };
        self.next_arith_op(compact)?;
        self.enter_node()?;
        let y = self.arithm_assign(compact)?;
        self.leave_node();
        let Some(y) = y else {
            return Err(follow_err_exp(pos, tok.text()));
        };
        Ok(Some(binary(tok, value, y)))
    }

    fn arithm_ternary(&mut self, compact: bool) -> Res<Option<ArithmExpr>> {
        let value = self.arithm_level(compact, LEVELS)?;
        if self.tok != Token::Quest || (compact && self.spaced) {
            return Ok(value);
        }
        let Some(value) = value else {
            return Err(self.missing_left());
        };
        let quest = self.pos;
        self.next_arith_op(compact)?;
        if self.tok == Token::Colon {
            return Err(follow_err_exp(quest, "?"));
        }
        let Some(on_true) = self.arithm_expr(compact)? else {
            return Err(follow_err_exp(quest, "?"));
        };
        if self.tok != Token::Colon {
            return Err(fail(quest, "ternary operator missing `:` after `?`"));
        }
        let colon = self.pos;
        self.next_arith_op(compact)?;
        self.enter_node()?;
        let on_false = self.arithm_ternary(compact)?;
        self.leave_node();
        let Some(on_false) = on_false else {
            return Err(follow_err_exp(colon, ":"));
        };
        Ok(Some(binary(
            Token::Quest,
            value,
            binary(Token::Colon, on_true, on_false),
        )))
    }

    fn arithm_level(&mut self, compact: bool, levels: &[&[Token]]) -> Res<Option<ArithmExpr>> {
        let Some((ops, tighter)) = levels.split_first() else {
            return self.arithm_power(compact);
        };
        let open_nodes = self.open_nodes;
        let mut value = self.arithm_level(compact, tighter)?;
        while ops.contains(&self.tok) && !(compact && self.spaced) {
            value = Some(self.arithm_operand(compact, value, |parser, compact| {
                parser.arithm_level(compact, tighter)
            })?);
        }
        self.open_nodes = open_nodes;
        Ok(value)
    }

    fn arithm_power(&mut self, compact: bool) -> Res<Option<ArithmExpr>> {
        let value = self.arithm_unary(compact)?;
        if self.tok != Token::Power || (compact && self.spaced) {
            return Ok(value);
        }
        let Some(value) = value else {
            return Err(self.missing_left());
        };
        let pos = self.pos;
        self.next_arith_op(compact)?;
        self.enter_node()?;
        let y = self.arithm_power(compact)?;
        self.leave_node();
        let Some(y) = y else {
            return Err(follow_err_exp(pos, "**"));
        };
        Ok(Some(binary(Token::Power, value, y)))
    }

    fn arithm_unary(&mut self, compact: bool) -> Res<Option<ArithmExpr>> {
        if !compact {
            _ = self.got(Token::Newl)?;
        }
        if !matches!(
            self.tok,
            Token::ExclMark | Token::Tilde | Token::Plus | Token::Minus
        ) {
            return self.arithm_value(compact);
        }
        let op_pos = self.pos;
        let op = self.tok;
        self.next_arith_op(compact)?;
        self.enter_node()?;
        let x = self.arithm_unary(compact)?;
        self.leave_node();
        let Some(x) = x else {
            return Err(follow_err_exp(op_pos, op.text()));
        };
        Ok(Some(ArithmExpr::Unary(Box::new(UnaryArithm {
            op_pos,
            op,
            post: false,
            x,
        }))))
    }

    fn arithm_value(&mut self, compact: bool) -> Res<Option<ArithmExpr>> {
        let x = match self.tok {
            Token::AddAdd | Token::SubSub => return self.arithm_increment(compact).map(Some),
            Token::LeftParen => self.arithm_paren(compact)?,
            Token::LeftBrack => return Err(self.cur_err("`[` must follow a name like a[i]")),
            Token::Colon if !self.is_loose() => {
                return Err(self.cur_err("ternary operator missing `?` before `:`"));
            }
            Token::LitWord => {
                let mut lit = self.cur_lit()?;
                self.decimals(&mut lit)?;
                if self.tok == Token::LeftParen && !self.spaced && valid_name(&lit.value) {
                    self.arithm_call(lit)?
                } else if self.tok == Token::LeftBrack {
                    let index = self.either_index()?;
                    ArithmExpr::Word(Word {
                        parts: vec![WordPart::Param(Box::new(ParamExp {
                            short: true,
                            param: Some(lit),
                            index: Some(index),
                            ..ParamExp::default()
                        }))],
                    })
                } else {
                    ArithmExpr::Word(Word {
                        parts: vec![WordPart::Lit(lit)],
                    })
                }
            }
            Token::Backquote if self.quote == quote::ARITHM_EXPR_LET && self.open_bquotes > 0 => {
                return Ok(None);
            }
            _ => match self.get_word()? {
                Some(word) => ArithmExpr::Word(word),
                None => return Ok(None),
            },
        };
        if compact && self.spaced {
            return Ok(Some(x));
        }
        if !compact {
            _ = self.got(Token::Newl)?;
        }
        if !matches!(self.tok, Token::AddAdd | Token::SubSub) {
            return Ok(Some(x));
        }
        if !is_name(Some(&x)) {
            return Err(self.cur_err(format!("{} must follow a name", show(self.tok))));
        }
        let op_pos = self.pos;
        let op = self.tok;
        _ = self.next_arith(compact)?;
        Ok(Some(ArithmExpr::Unary(Box::new(UnaryArithm {
            op_pos,
            op,
            post: true,
            x,
        }))))
    }

    fn arithm_increment(&mut self, compact: bool) -> Res<ArithmExpr> {
        let op_pos = self.pos;
        let op = self.tok;
        _ = self.next_arith(compact)?;
        if self.tok != Token::LitWord {
            return Err(follow_err(op_pos, op.text(), "a literal"));
        }
        let Some(x) = self.arithm_value(compact)? else {
            return Err(follow_err(op_pos, op.text(), "a literal"));
        };
        Ok(ArithmExpr::Unary(Box::new(UnaryArithm {
            op_pos,
            op,
            post: false,
            x,
        })))
    }

    fn arithm_paren(&mut self, compact: bool) -> Res<ArithmExpr> {
        let lparen = self.pos;
        self.next_arith_op(compact)?;
        let x = self.follow_arithm(Token::LeftParen, lparen)?;
        let rparen = self.matched(lparen, Token::LeftParen, Token::RightParen)?;
        if self.quote == quote::PARAM_EXP_ARITHM && self.tok == Token::LitWord {
            self.check_lang(lparen, ZSH, "subscript flags")?;
        }
        Ok(ArithmExpr::Paren(Box::new(ParenArithm {
            lparen,
            rparen,
            x,
        })))
    }

    fn arithm_call(&mut self, name: Lit) -> Res<ArithmExpr> {
        self.check_lang(self.pos, ZSH, "math function calls")?;
        let lparen = self.pos;
        self.enter_node()?;
        _ = self.next_arith(false)?;
        let mut separator = (Token::LeftParen, lparen);
        let mut args = Vec::new();
        while self.tok != Token::RightParen || !args.is_empty() {
            let Some(arg) = self.arithm_assign(false)? else {
                return Err(follow_err_exp(separator.1, separator.0.text()));
            };
            args.push(arg);
            if self.tok != Token::Comma {
                break;
            }
            separator = (self.tok, self.pos);
            _ = self.next_arith(false)?;
        }
        self.leave_node();
        let rparen = self.matched(lparen, Token::LeftParen, Token::RightParen)?;
        Ok(ArithmExpr::Call(Box::new(CallArithm {
            name,
            rparen,
            args,
        })))
    }

    fn next_arith(&mut self, compact: bool) -> Res<bool> {
        self.next()?;
        if compact && self.spaced {
            return Ok(true);
        }
        if !compact {
            _ = self.got(Token::Newl)?;
        }
        Ok(false)
    }

    fn next_arith_op(&mut self, compact: bool) -> Res<()> {
        let pos = self.pos;
        let tok = self.tok;
        if self.next_arith(compact)? {
            return Err(follow_err_exp(pos, tok.text()));
        }
        Ok(())
    }

    pub(crate) fn loose_index(&mut self, lpos: Pos) -> Res<ArithmExpr> {
        let mut whole = self.arithm_expr(false)?;
        while !matches!(self.tok, Token::RightBrack | Token::Eof) {
            self.next()?;
            let next = self.arithm_expr(false)?;
            whole = match (whole, next) {
                (Some(x), Some(y)) => Some(binary(Token::Comma, x, y)),
                (x, y) => x.or(y),
            };
        }
        whole.ok_or_else(|| follow_err_exp(lpos, Token::LeftBrack.text()))
    }

    fn decimals(&mut self, lit: &mut Lit) -> Res<()> {
        let is_number = lit.value.bytes().all(|byte| byte.is_ascii_digit());
        if !self.is_loose() || self.spaced || self.tok != Token::Period || !is_number {
            return Ok(());
        }
        self.next()?;
        lit.value.push('.');
        lit.end = self.pos;
        if self.tok == Token::LitWord && !self.spaced {
            let rest = self.cur_lit()?;
            lit.value.push_str(&rest.value);
            lit.end = rest.end;
        }
        self.slip_over(Slip::Decimals, lit.pos, lit.end);
        Ok(())
    }

    pub(crate) fn follow_arithm(&mut self, tok: Token, pos: Pos) -> Res<ArithmExpr> {
        self.arithm_expr(false)?
            .ok_or_else(|| follow_err_exp(pos, tok.text()))
    }

    pub(crate) fn arithm_matching_err(&self, pos: Pos, left: Token, right: Token) -> ParseError {
        match self.tok {
            Token::Lit | Token::LitWord => self.cur_err(format!(
                "not a valid arithmetic operator: {}",
                quoted(&self.val)
            )),
            Token::LeftBrack => self.cur_err("`[` must follow a name like a[i]"),
            Token::Colon => self.cur_err("ternary operator missing `?` before `:`"),
            Token::RightParen | Token::Eof => self.matching_err(pos, left, right),
            Token::Period if self.lang != Lang::Zsh => self
                .check_lang(self.pos, ZSH, "floating point arithmetic")
                .err()
                .unwrap_or_else(|| self.matching_err(pos, left, right)),
            _ if self.quote & quote::ALL_ARITHM_EXPR != 0 => self.cur_err(format!(
                "not a valid arithmetic operator: {}",
                show(self.tok)
            )),
            _ => self.matching_err(pos, left, right),
        }
    }

    pub(crate) fn matched_arithm(&mut self, lpos: Pos, left: Token, right: Token) -> Res<()> {
        if self.got(right)? {
            return Ok(());
        }
        Err(self.arithm_matching_err(lpos, left, right))
    }

    pub(crate) fn arithm_end(&mut self, ltok: Token, lpos: Pos, old: Saved) -> Res<Pos> {
        if self.tok != Token::RightParen || self.r != ')' {
            return Err(self.arithm_matching_err(lpos, ltok, Token::DblRightParen));
        }
        _ = self.rune();
        self.post_nested(old);
        let pos = self.pos;
        self.next()?;
        Ok(pos)
    }
}
