use super::{Parser, ZSH, fail, follow_err, follow_err_exp, quote};
use crate::ast::{
    Assign, Command, CoprocClause, DeclClause, FuncDecl, LetClause, Lit, Stmt, TestDecl, TimeClause,
};
use crate::error::Res;
use crate::lexer::valid_name;
use crate::pos::Pos;
use crate::token::Token;

pub(super) fn is_compound(tok: Token, val: &str) -> bool {
    match tok {
        Token::LeftParen | Token::DblLeftParen => true,
        Token::LitWord => matches!(
            val,
            "{" | "if"
                | "while"
                | "until"
                | "for"
                | "case"
                | "[["
                | "coproc"
                | "let"
                | "function"
                | "declare"
                | "local"
                | "export"
                | "readonly"
                | "typeset"
                | "nameref"
        ),
        _ => false,
    }
}

impl Parser<'_> {
    pub(super) fn decl_clause(&mut self, stmt: &mut Stmt, assigns: Vec<Assign>) -> Res<()> {
        let variant = self.new_literal(self.pos, self.val.clone());
        let mut args = Vec::new();
        self.naked_index = true;
        self.next()?;
        while !self.stop_token() {
            if !self.peek_redir() {
                args.push(self.decl_arg(&variant)?);
            } else if self.loose {
                self.do_redirect(stmt)?;
            } else {
                break;
            }
        }
        self.naked_index = false;
        stmt.cmd = Some(Command::Decl(Box::new(DeclClause {
            variant,
            args,
            assigns,
        })));
        Ok(())
    }

    fn decl_arg(&mut self, variant: &Lit) -> Res<Assign> {
        if self.has_valid_ident() {
            return self.get_assign(false);
        }
        let assigns = self.tok.is_lit()
            && self.eql_offs.is_some_and(|eql| {
                eql > 0 && !self.val.get(..eql).is_some_and(|name| name.contains('{'))
            });
        if assigns && !self.loose {
            return Err(self.cur_err("invalid var name"));
        }
        if self.tok == Token::LitWord && valid_name(&self.val) {
            return Ok(Assign {
                naked: true,
                name: Some(self.cur_lit()?),
                ..Assign::default()
            });
        }
        let pos = self.pos;
        let Some(word) = self.get_word()? else {
            return Err(follow_err(pos, &variant.value, "names or assignments"));
        };
        Ok(Assign {
            naked: true,
            value: Some(word),
            ..Assign::default()
        })
    }

    pub(super) fn time_clause(&mut self, stmt: &mut Stmt) -> Res<()> {
        let time = self.pos;
        self.next()?;
        let posix_format = self.got_rsrv("-p")?.is_some();
        self.enter_node()?;
        let mut timed = Stmt::at(self.pos);
        self.loose_negation(&mut timed)?;
        let timed = self.stmt_pipe(timed, false)?;
        self.leave_node();
        stmt.cmd = Some(Command::Time(Box::new(TimeClause {
            time,
            posix_format,
            stmt: timed,
        })));
        Ok(())
    }

    pub(super) fn coproc_clause(&mut self, stmt: &mut Stmt) -> Res<()> {
        let coproc = self.pos;
        self.enter_node()?;
        self.next()?;
        let assigns = self.wide && self.has_valid_ident();
        let mut name = if assigns || (is_compound(self.tok, &self.val) && !self.plain_sign()) {
            None
        } else {
            self.get_word()?
        };
        let body = self.stmt_pipe(Stmt::at(self.pos), false)?;
        self.leave_node();
        let body = match body {
            None => {
                let Some(word) = name.take() else {
                    return Err(fail(coproc, "coproc clause requires a command"));
                };
                let mut body = Stmt::at(word.pos());
                body.cmd = Some(Command::Call(Box::new(crate::ast::CallExpr {
                    assigns: Vec::new(),
                    args: vec![word],
                })));
                body
            }
            Some(mut body) => {
                if let Some(Command::Call(call)) = &mut body.cmd
                    && let Some(word) = name.take()
                {
                    call.args.insert(0, word);
                } else if self.wide
                    && body.cmd.is_none()
                    && let Some(word) = name.take()
                {
                    body.position = word.pos();
                    body.cmd = Some(Command::Call(Box::new(crate::ast::CallExpr {
                        assigns: Vec::new(),
                        args: vec![word],
                    })));
                }
                body
            }
        };
        stmt.cmd = Some(Command::Coproc(Box::new(CoprocClause {
            coproc,
            name,
            stmt: body,
        })));
        Ok(())
    }

    pub(super) fn let_clause(&mut self, stmt: &mut Stmt) -> Res<()> {
        let let_pos = self.pos;
        let old = self.pre_nested(quote::ARITHM_EXPR_LET);
        self.next()?;
        let mut exprs = Vec::new();
        while !self.stop_token() {
            if self.peek_redir() {
                if !self.wide {
                    break;
                }
                let own = std::mem::replace(&mut self.quote, old.quote);
                self.do_redirect(stmt)?;
                self.quote = own;
                continue;
            }
            let Some(expr) = self.arithm_expr(true)? else {
                break;
            };
            exprs.push(expr);
        }
        if exprs.is_empty() && !self.wide {
            return Err(follow_err_exp(let_pos, "let"));
        }
        self.post_nested(old);
        stmt.cmd = Some(Command::Let(Box::new(LetClause { let_pos, exprs })));
        Ok(())
    }

    pub(super) fn keyword_func(&mut self, stmt: &mut Stmt) -> Res<()> {
        let pos = self.pos;
        self.next()?;
        let mut names = Vec::new();
        while self.tok == Token::LitWord && self.val != "{" {
            if !self.valid_func_name(&self.val) {
                return Err(self.cur_err("invalid func name"));
            }
            names.push(self.cur_lit()?);
        }
        let parens = self.got(Token::LeftParen)?;
        match names.len() {
            0 if parens || self.is_word("{") => {
                self.check_lang(pos, ZSH, "anonymous functions")?;
            }
            0 if !self.is_zsh() => return Err(follow_err(pos, "function", "a name")),
            0 | 1 => {}
            _ => self.check_lang(pos, ZSH, "multi-name functions")?,
        }
        if parens {
            self.follow(pos, "function foo(", Token::RightParen)?;
        }
        self.func_decl(stmt, pos, (true, parens), names)
    }

    pub(super) fn test_decl(&mut self, stmt: &mut Stmt) -> Res<()> {
        let position = self.pos;
        self.next()?;
        let Some(description) = self.get_word()? else {
            return Err(follow_err(position, "@test", "a description word"));
        };
        let Some(body) = self.get_stmt(false, false, true)? else {
            return Err(follow_err(position, "@test \"desc\"", "a statement"));
        };
        stmt.cmd = Some(Command::TestDecl(Box::new(TestDecl {
            position,
            description,
            body,
        })));
        Ok(())
    }

    pub(super) fn func_decl(
        &mut self,
        stmt: &mut Stmt,
        position: Pos,
        (rsrv_word, parens): (bool, bool),
        names: Vec<Lit>,
    ) -> Res<()> {
        _ = self.got(Token::Newl)?;
        let body = if self.wide {
            let start = Stmt::at(self.pos);
            self.stmt_pipe(start, true)?
        } else {
            self.get_stmt(false, false, true)?
        };
        let Some(body) = body else {
            return Err(follow_err(position, "foo()", "a statement"));
        };
        if let Some(Command::Try(clause)) = &body.cmd {
            return Err(fail(
                clause.always_pos,
                "`always` cannot follow a function body",
            ));
        }
        let mut args = Vec::new();
        while names.is_empty() && self.is_zsh() && !self.stop_token() {
            if self.peek_redir() {
                self.do_redirect(stmt)?;
                continue;
            }
            if self.tok == Token::LeftParen && self.r == ')' {
                break;
            }
            let Some(word) = self.get_word()? else {
                break;
            };
            args.push(word);
        }
        stmt.cmd = Some(Command::Func(Box::new(FuncDecl {
            position,
            rsrv_word,
            parens,
            names,
            body,
            args,
        })));
        Ok(())
    }
}
