/*! Ported from `compiler/rustc_parse/src/parser/stmt.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use std::ops::Bound;

use thin_vec::ThinVec;

use super::function::FnParseMode;
use super::{AllowConstBlockItems, Parser, PathStyle, Restrictions};
use crate::syntax::ast::token::{self, Delimiter};
use crate::syntax::ast::util::classify;
use crate::syntax::ast::{
    AttrVec, Block, BlockCheckMode, Expr, ExprKind, Local, LocalKind, MacCall, MacCallStmt,
    MacStmtStyle, Path, Stmt, StmtKind,
};
use crate::syntax::session::{Diag, PResult};
use crate::syntax::span::{Span, kw};

impl Parser {
    fn parse_stmt_without_recovery(&mut self) -> PResult<Stmt> {
        let attrs = self.parse_outer_attributes()?;
        let lo = self.token.span;

        if self.token.is_keyword(kw::Super) && self.is_keyword_ahead(1, &[kw::Let]) {
            self.bump();
            self.bump();
            let local = self.parse_local(Some(lo), attrs)?;
            return Ok(Self::mk_stmt(
                lo.to(self.prev_token.span),
                StmtKind::Let(local),
            ));
        }
        if self.eat_keyword(kw::Let) {
            let local = self.parse_local(None, attrs)?;
            return Ok(Self::mk_stmt(
                lo.to(self.prev_token.span),
                StmtKind::Let(local),
            ));
        }
        if self.token.is_path_start()
            && !self.token.is_qpath_start()
            && !self.is_path_start_item()
            && !self.is_builtin()
        {
            return self.with_own_links(|this| this.parse_stmt_path_start(lo, attrs));
        }
        let mode = FnParseMode {
            req_name: |_, _| true,
            req_body: true,
        };
        if let Some(item) =
            self.parse_item_common(attrs.clone(), false, true, mode, AllowConstBlockItems::No)?
        {
            return Ok(Self::mk_stmt(
                lo.to(item.span),
                StmtKind::Item(Box::new(item)),
            ));
        }
        if self.eat(token::Semi) {
            return match attrs.last() {
                Some(attr) => Err(Diag::new(attr.span, "expected statement after attribute")),
                None => Ok(Self::mk_stmt(lo, StmtKind::Empty)),
            };
        }
        let (expr, _) = self.parse_expr_res(Restrictions::STMT_EXPR, attrs)?;
        Ok(Self::mk_stmt(lo.to(expr.span), StmtKind::Expr(expr)))
    }

    fn parse_stmt_path_start(&mut self, lo: Span, attrs: AttrVec) -> PResult<Stmt> {
        let path = self.parse_path(PathStyle::Expr)?;
        let expr = if self.eat(token::Bang) {
            let stmt = self.parse_stmt_mac(lo, attrs, path)?;
            match stmt.kind {
                StmtKind::Expr(expr) => expr,
                _ => return Ok(stmt),
            }
        } else {
            let expr = if self.eat(token::OpenBrace) {
                self.parse_expr_struct(None, path)?
            } else {
                Self::mk_expr(lo.to(self.prev_token.span), ExprKind::Path(None, path))
            };
            self.with_res(Restrictions::STMT_EXPR, |this| {
                this.parse_expr_dot_or_call_with(attrs, expr, lo)
            })?
        };
        let (expr, _) = self.with_res(Restrictions::STMT_EXPR, |this| {
            this.parse_expr_assoc_rest(Bound::Unbounded, expr)
        })?;
        Ok(Self::mk_stmt(
            lo.to(self.prev_token.span),
            StmtKind::Expr(expr),
        ))
    }

    fn parse_stmt_mac(&mut self, lo: Span, attrs: AttrVec, path: Path) -> PResult<Stmt> {
        let args = self.parse_delim_args()?;
        let span = lo.to(self.prev_token.span);
        let style = match args.delim {
            Delimiter::Brace => MacStmtStyle::Braces,
            _ => MacStmtStyle::NoBraces,
        };
        let mac = Box::new(MacCall { path, args });
        let is_stmt = match style {
            MacStmtStyle::Braces => !matches!(self.token.kind, token::Dot | token::Question),
            _ => matches!(self.token.kind, token::Semi | token::Eof),
        };
        let kind = if is_stmt {
            StmtKind::MacCall(Box::new(MacCallStmt { mac, style, attrs }))
        } else {
            let expr = Self::mk_expr(span, ExprKind::MacCall(mac));
            let expr = self.parse_expr_dot_or_call_with(attrs, expr, lo)?;
            let (expr, _) = self.parse_expr_assoc_rest(Bound::Unbounded, expr)?;
            StmtKind::Expr(expr)
        };
        Ok(Self::mk_stmt(span, kind))
    }

    fn parse_local(&mut self, super_: Option<Span>, attrs: AttrVec) -> PResult<Box<Local>> {
        let lo = super_.unwrap_or(self.prev_token.span);
        let (pat, has_colon) = self.parse_pat_before_ty()?;
        let (ty, colon_sp) = if has_colon {
            let colon_sp = self.prev_token.span;
            (Some(self.parse_ty()?), Some(colon_sp))
        } else {
            (None, None)
        };
        let kind = match self.parse_initializer()? {
            None => LocalKind::Decl,
            Some(init) => {
                let ends_with_brace = self.prev_token.kind == token::CloseBrace;
                if self.eat_keyword(kw::Else) {
                    let els = self.parse_block()?;
                    Self::check_let_else_init(&init, ends_with_brace)?;
                    LocalKind::InitElse(init, els)
                } else {
                    LocalKind::Init(init)
                }
            }
        };
        let hi = if self.check(token::Semi) {
            self.token.span
        } else {
            self.prev_token.span
        };
        Ok(Box::new(Local {
            super_,
            pat,
            ty,
            kind,
            span: lo.to(hi),
            colon_sp,
            attrs,
        }))
    }

    fn check_let_else_init(init: &Expr, ends_with_brace: bool) -> PResult<()> {
        if let ExprKind::Binary(op, ..) = &init.kind
            && op.node.is_lazy()
        {
            return Err(Diag::new(
                init.span,
                "a lazy boolean expression cannot be directly assigned in `let...else`",
            ));
        }
        if ends_with_brace && classify::ends_with_brace(init) {
            return Err(Diag::new(
                init.span,
                "right curly brace `}` before `else` in a `let...else` statement",
            ));
        }
        Ok(())
    }

    fn parse_initializer(&mut self) -> PResult<Option<Box<Expr>>> {
        if !self.eat(token::Eq) {
            return Ok(None);
        }
        let attrs = self.parse_outer_attributes()?;
        let (init, _) = self.parse_expr_res(Restrictions::IN_LET, attrs)?;
        Ok(Some(init))
    }

    pub(super) fn parse_block(&mut self) -> PResult<Box<Block>> {
        let (attrs, block) = self.parse_inner_attrs_and_block()?;
        match attrs.last() {
            Some(attr) => Err(Diag::new(
                attr.span,
                "an inner attribute is not permitted in this context",
            )),
            None => Ok(block),
        }
    }

    pub(super) fn parse_inner_attrs_and_block(&mut self) -> PResult<(AttrVec, Box<Block>)> {
        self.parse_block_common(self.token.span, BlockCheckMode::Default)
    }

    pub(super) fn parse_block_common(
        &mut self,
        lo: Span,
        rules: BlockCheckMode,
    ) -> PResult<(AttrVec, Box<Block>)> {
        self.expect(token::OpenBrace)?;
        let attrs = self.parse_inner_attributes()?;
        let block = self.parse_block_tail(lo, rules)?;
        Ok((attrs, block))
    }

    fn parse_block_tail(&mut self, lo: Span, rules: BlockCheckMode) -> PResult<Box<Block>> {
        let mut stmts = ThinVec::new();
        while !self.eat(token::CloseBrace) {
            if self.check(token::Eof) {
                break;
            }
            stmts.push(self.parse_full_stmt()?);
        }
        Ok(Self::mk_block(stmts, rules, lo.to(self.prev_token.span)))
    }

    fn parse_full_stmt(&mut self) -> PResult<Stmt> {
        let mut stmt = self.parse_stmt_without_recovery()?;
        match &stmt.kind {
            StmtKind::Expr(expr)
                if classify::expr_requires_semi_to_be_stmt(expr)
                    && !matches!(
                        self.token.kind,
                        token::Eof | token::Semi | token::CloseBrace
                    ) =>
            {
                return self.expected("`;` or `}`");
            }
            StmtKind::Expr(_) | StmtKind::MacCall(_) => {
                if self.eat(token::Semi) {
                    stmt = stmt.add_trailing_semicolon();
                }
            }
            StmtKind::Let(_) => self.expect(token::Semi)?,
            StmtKind::Empty | StmtKind::Item(_) | StmtKind::Semi(_) => {}
        }
        stmt.span = stmt.span.to(self.prev_token.span);
        Ok(stmt)
    }

    #[expect(
        clippy::unnecessary_box_returns,
        reason = "the syntax tree keeps its nodes in boxes"
    )]
    fn mk_block(stmts: ThinVec<Stmt>, rules: BlockCheckMode, span: Span) -> Box<Block> {
        Box::new(Block { stmts, rules, span })
    }

    fn mk_stmt(span: Span, kind: StmtKind) -> Stmt {
        Stmt { kind, span }
    }
}
