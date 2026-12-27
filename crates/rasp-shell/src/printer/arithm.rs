use super::{Printer, Space};
use crate::ast::{ArithmExpr, BinaryArithm, CStyleLoop};
use crate::pos::Pos;
use crate::token::Token;

impl<'a> Printer<'a> {
    pub(super) fn arithm_expr(
        &mut self,
        expr: Option<&'a ArithmExpr>,
        compact: bool,
        space_sign: bool,
    ) {
        if let Some(expr) = expr {
            self.arithm(expr, compact || self.style.minify, space_sign);
        }
    }

    const fn arithm_wants_newline(&self, pos: Pos) -> bool {
        !self.in_let && self.wants_newline(pos, true)
    }

    fn arithm_newline(&mut self) {
        if self.escape_newlines {
            self.escaped_newline();
        } else {
            self.byte(b'\n');
            self.indent();
            self.space = Space::Written;
        }
    }

    pub(super) fn arithm_space(&mut self, expr: Option<&ArithmExpr>) {
        let new_line =
            !self.escape_newlines && expr.is_some_and(|expr| self.arithm_wants_newline(expr.pos()));
        if !new_line {
            self.put_space();
        }
    }

    fn arithm_start(&mut self, pos: Pos) {
        if self.arithm_wants_newline(pos) {
            self.arithm_newline();
        }
        self.advance(pos);
    }

    fn arithm(&mut self, expr: &'a ArithmExpr, compact: bool, space_sign: bool) {
        if !matches!(expr, ArithmExpr::Binary(_)) {
            self.arithm_start(expr.pos());
        }
        match expr {
            ArithmExpr::Word(word) => self.word(word),
            ArithmExpr::Binary(expr) => self.arithm_binary(expr, compact, space_sign),
            ArithmExpr::Unary(expr) if expr.post => {
                self.arithm(&expr.x, compact, space_sign);
                self.raw(expr.op.text());
            }
            ArithmExpr::Unary(expr) => {
                if space_sign && matches!(expr.op, Token::Plus | Token::Minus) {
                    self.put_space();
                }
                let op = expr.op.text().as_bytes();
                if matches!(op, [b'+' | b'-', ..]) && self.out.buf.last() == op.first() {
                    self.byte(b' ');
                }
                self.raw(expr.op.text());
                if expr.op == Token::ExclMark && !compact {
                    self.arithm_space(Some(&expr.x));
                }
                self.arithm(&expr.x, compact, false);
            }
            ArithmExpr::Paren(expr) => {
                self.byte(b'(');
                self.arithm(&expr.x, false, false);
                self.byte(b')');
            }
            ArithmExpr::Flags(expr) => {
                self.byte(b'(');
                self.lit(&expr.flags.value);
                self.byte(b')');
                if let Some(word) = &expr.x {
                    self.arithm_start(word.pos());
                    self.word(word);
                    self.advance(word.end());
                }
            }
            ArithmExpr::Call(expr) => {
                self.raw(&expr.name.value);
                self.byte(b'(');
                for (at, arg) in expr.args.iter().enumerate() {
                    if at > 0 {
                        self.byte(b',');
                        self.arithm_space(Some(arg));
                    }
                    self.arithm(arg, false, false);
                }
                self.byte(b')');
            }
        }
        self.advance(expr.end());
    }

    fn arithm_binary(&mut self, expr: &'a BinaryArithm, compact: bool, space_sign: bool) {
        self.arithm(&expr.x, compact, space_sign);
        if compact {
            self.raw(expr.op.text());
            self.arithm(&expr.y, compact, false);
            return;
        }
        let comma = expr.op == Token::Comma;
        let next_line =
            self.style.binary_next_line && !comma && self.arithm_wants_newline(expr.y.pos());
        if next_line {
            self.inc_level();
            self.arithm_newline();
            self.advance(expr.y.pos());
        } else if !comma {
            self.put_space();
        }
        self.raw(expr.op.text());
        self.arithm_space(Some(&expr.y));
        self.arithm(&expr.y, compact, false);
        if next_line {
            self.dec_level();
        }
    }

    pub(super) fn c_style_loop(&mut self, header: &'a CStyleLoop) {
        self.raw("((");
        if header.init.is_none() {
            self.put_space();
        }
        self.arithm_expr(header.init.as_ref(), false, false);
        self.byte(b';');
        self.arithm_space(header.cond.as_ref());
        self.arithm_expr(header.cond.as_ref(), false, false);
        self.byte(b';');
        self.arithm_space(header.post.as_ref());
        self.arithm_expr(header.post.as_ref(), false, false);
        self.raw("))");
    }
}
