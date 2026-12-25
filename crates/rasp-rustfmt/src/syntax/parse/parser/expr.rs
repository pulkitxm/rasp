/*! Ported from `compiler/rustc_parse/src/parser/expr.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use crate::count::Count;
use std::mem;
use std::ops::Bound;

use thin_vec::{ThinVec, thin_vec};

use super::ty::{AllowPlus, RecoverQPath, RecoverReturnSign};
use super::{Parser, PathStyle, Restrictions, SeqSep, Trailing};
use crate::syntax::ast::token::{self, IdentKind, Token};
use crate::syntax::ast::util::classify;
use crate::syntax::ast::util::parser::{
    AssocOp, ExprPrecedence, Fixity, prec_let_scrutinee_needs_par,
};
use crate::syntax::ast::{
    AnonConst, Arm, AssignOpKind, AttrStyle, AttrVec, BinOpKind, BlockCheckMode, BorrowKind,
    CaptureBy, Closure, ClosureBinder, Const, CoroutineKind, Expr, ExprField, ExprKind, FnDecl,
    FnRetTy, ForLoop, ForLoopKind, Guard, Label, MacCall, MatchKind, MethodCall, Movability,
    Mutability, Param, Pat, PatKind, Path, Pinnedness, QSelf, RangeLimits, StrLit, StrStyle,
    StructExpr, StructRest, TyKind, UnOp, UnsafeBinderCastKind, YieldKind,
};
use crate::syntax::session::{Diag, Edition, PResult, current_edition};
use crate::syntax::span::{BytePos, Ident, Span, Symbol, kw, respan, sym};

enum DestructuredFloat {
    Single(Ident),
    TrailingDot(Ident, Span),
    MiddleDot(Ident, Ident),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LetChainsPolicy {
    AlwaysAllowed,
    EditionDependent,
}

impl LetChainsPolicy {
    fn allows_chains(self) -> bool {
        match self {
            Self::AlwaysAllowed => true,
            Self::EditionDependent => current_edition() >= Edition::Edition2024,
        }
    }
}

fn check_let_placement(expr: &Expr, allowed: bool, policy: LetChainsPolicy) -> PResult<()> {
    match &expr.kind {
        ExprKind::Let(..) if !allowed => Err(Diag::new(
            expr.span,
            "`let` is not allowed in this position of a condition",
        )),
        ExprKind::Binary(op, lhs, rhs) if op.node == BinOpKind::And => {
            let allowed = allowed && policy.allows_chains();
            check_let_placement(lhs, allowed, policy)?;
            check_let_placement(rhs, allowed, policy)
        }
        ExprKind::Binary(_, lhs, rhs)
        | ExprKind::Assign(lhs, rhs, _)
        | ExprKind::AssignOp(_, lhs, rhs)
        | ExprKind::Index(lhs, rhs, _) => {
            check_let_placement(lhs, false, policy)?;
            check_let_placement(rhs, false, policy)
        }
        ExprKind::Range(start, end, _) => start
            .iter()
            .chain(end)
            .try_for_each(|expr| check_let_placement(expr, false, policy)),
        ExprKind::Unary(_, inner)
        | ExprKind::Await(inner, _)
        | ExprKind::Move(inner, _)
        | ExprKind::Use(inner, _)
        | ExprKind::Try(inner)
        | ExprKind::AddrOf(_, _, inner)
        | ExprKind::Field(inner, _)
        | ExprKind::Paren(inner)
        | ExprKind::Cast(inner, _)
        | ExprKind::Type(inner, _)
        | ExprKind::UnsafeBinderCast(_, inner, _) => check_let_placement(inner, false, policy),
        ExprKind::Call(callee, args) => {
            check_let_placement(callee, false, policy)?;
            args.iter()
                .try_for_each(|arg| check_let_placement(arg, false, policy))
        }
        ExprKind::MethodCall(call) => {
            check_let_placement(&call.receiver, false, policy)?;
            call.args
                .iter()
                .try_for_each(|arg| check_let_placement(arg, false, policy))
        }
        ExprKind::Tup(elements) => elements
            .iter()
            .try_for_each(|element| check_let_placement(element, false, policy)),
        ExprKind::Let(..)
        | ExprKind::Array(_)
        | ExprKind::ConstBlock(_)
        | ExprKind::Lit(_)
        | ExprKind::If(..)
        | ExprKind::While(..)
        | ExprKind::ForLoop(_)
        | ExprKind::Loop(..)
        | ExprKind::Match(..)
        | ExprKind::Closure(_)
        | ExprKind::Block(..)
        | ExprKind::Gen(..)
        | ExprKind::TryBlock(..)
        | ExprKind::Underscore
        | ExprKind::Path(..)
        | ExprKind::Break(..)
        | ExprKind::Continue(_)
        | ExprKind::Ret(_)
        | ExprKind::OffsetOf(..)
        | ExprKind::MacCall(_)
        | ExprKind::Struct(_)
        | ExprKind::Repeat(..)
        | ExprKind::Yield(_)
        | ExprKind::Yeet(_)
        | ExprKind::Become(_) => Ok(()),
    }
}

fn break_up_float(lit: token::Lit, span: Span) -> PResult<DestructuredFloat> {
    check_tuple_index_suffix(lit.suffix, span)?;
    let text = lit.symbol.as_str();
    if text.contains(['+', '-']) {
        return Err(Diag::new(span, "unexpected float literal after `.`"));
    }
    let Some((left, right)) = text.split_once('.') else {
        return Ok(DestructuredFloat::Single(Ident::new(lit.symbol, span)));
    };
    let dot_lo = span.lo() + BytePos::from_usize(left.len());
    let dot_hi = dot_lo + BytePos(1);
    let left = Ident::new(Symbol::intern(left), span.with_hi(dot_lo));
    if right.is_empty() {
        Ok(DestructuredFloat::TrailingDot(left, span.with_lo(dot_lo)))
    } else {
        let right = Ident::new(Symbol::intern(right), span.with_lo(dot_hi));
        Ok(DestructuredFloat::MiddleDot(left, right))
    }
}

fn check_tuple_index_suffix(suffix: Option<Symbol>, span: Span) -> PResult<()> {
    match suffix {
        Some(_) => Err(Diag::new(span, "suffixes on a tuple index are invalid")),
        None => Ok(()),
    }
}

fn invalid_offset_of<T>(span: Span) -> PResult<T> {
    Err(Diag::new(
        span,
        "offset_of expects dot-separated field and variant names",
    ))
}

fn mk_range(
    op_span: Span,
    start: Option<Box<Expr>>,
    end: Option<Box<Expr>>,
    limits: RangeLimits,
) -> PResult<ExprKind> {
    if end.is_none() && limits == RangeLimits::Closed {
        return Err(Diag::new(op_span, "inclusive range with no end"));
    }
    Ok(ExprKind::Range(start, end, limits))
}

fn mk_expr_sp(lhs: &Expr, lhs_span: Span, op_span: Span, rhs_span: Span) -> Span {
    lhs.attrs
        .iter()
        .find(|attr| attr.style == AttrStyle::Outer)
        .map_or(lhs_span, |attr| attr.span)
        .to(op_span)
        .to(rhs_span)
}

fn is_comparison(expr: &Expr) -> bool {
    matches!(&expr.kind, ExprKind::Binary(op, ..) if op.node.is_comparison())
}

impl Parser {
    pub(crate) fn parse_expr(&mut self) -> PResult<Box<Expr>> {
        self.parse_expr_with(Restrictions::empty())
    }

    pub(super) fn parse_expr_anon_const(&mut self) -> PResult<AnonConst> {
        self.parse_expr().map(|value| AnonConst { value })
    }

    fn parse_expr_paren_seq(&mut self) -> PResult<ThinVec<Box<Expr>>> {
        self.parse_paren_comma_seq(Self::parse_expr)
            .map(|(exprs, _)| exprs)
    }

    fn parse_expr_with(&mut self, restrictions: Restrictions) -> PResult<Box<Expr>> {
        let attrs = self.parse_outer_attributes()?;
        self.parse_expr_res(restrictions, attrs)
            .map(|(expr, _)| expr)
    }

    pub(super) fn parse_expr_res(
        &mut self,
        restrictions: Restrictions,
        attrs: AttrVec,
    ) -> PResult<(Box<Expr>, bool)> {
        self.with_res(restrictions, |this| {
            this.with_own_links(|this| this.parse_expr_assoc_after_attrs(Bound::Unbounded, attrs))
        })
    }

    fn parse_expr_assoc(&mut self, min_prec: Bound<ExprPrecedence>) -> PResult<Box<Expr>> {
        let attrs = self.parse_outer_attributes()?;
        self.with_own_links(|this| this.parse_expr_assoc_after_attrs(min_prec, attrs))
            .map(|(expr, _)| expr)
    }

    fn parse_expr_assoc_after_attrs(
        &mut self,
        min_prec: Bound<ExprPrecedence>,
        attrs: AttrVec,
    ) -> PResult<(Box<Expr>, bool)> {
        if self.token.is_range_separator() {
            return self
                .parse_expr_prefix_range(&attrs)
                .map(|expr| (expr, false));
        }
        let lhs = self.parse_expr_prefix(attrs)?;
        self.parse_expr_assoc_rest(min_prec, lhs)
    }

    pub(super) fn parse_expr_assoc_rest(
        &mut self,
        min_prec: Bound<ExprPrecedence>,
        mut lhs: Box<Expr>,
    ) -> PResult<(Box<Expr>, bool)> {
        let mut parsed_something = false;
        if !self.should_continue_as_assoc_expr(&lhs)? {
            return Ok((lhs, parsed_something));
        }

        while let Some(op) = self.check_assoc_op() {
            let op_span = self.token.span;
            let lhs_span = lhs.span;
            let restrictions = if op.is_assign_like() {
                self.restrictions & Restrictions::NO_STRUCT_LITERAL
            } else {
                self.restrictions
            };
            let prec = op.precedence();
            let binds_too_weakly = match min_prec {
                Bound::Included(min_prec) => prec < min_prec,
                Bound::Excluded(min_prec) => prec <= min_prec,
                Bound::Unbounded => false,
            };
            if binds_too_weakly {
                break;
            }

            if matches!(self.token.kind, token::DotDotDot | token::LArrow) {
                return self.unexpected();
            }

            parsed_something = true;
            self.link()?;
            self.bump();

            if op.is_comparison() && is_comparison(&lhs) {
                return Err(Diag::new(op_span, "comparison operators cannot be chained"));
            }
            self.check_no_postfix_decrement()?;

            let min_prec = match op.fixity() {
                Fixity::Right => Bound::Included(prec),
                Fixity::Left | Fixity::None => Bound::Excluded(prec),
            };

            match op {
                AssocOp::Cast => {
                    lhs = self.parse_assoc_op_cast(lhs, lhs_span, op_span)?;
                    continue;
                }
                AssocOp::Range(limits) => {
                    lhs = self.parse_expr_range(min_prec, lhs, limits, op_span)?;
                    break;
                }
                AssocOp::Binary(_) | AssocOp::AssignOp(_) | AssocOp::Assign => {}
            }

            let rhs = self.with_res(restrictions - Restrictions::STMT_EXPR, |this| {
                this.parse_expr_assoc(min_prec)
            })?;
            let span = mk_expr_sp(&lhs, lhs_span, op_span, rhs.span);
            let kind = match op {
                AssocOp::Binary(op) => ExprKind::Binary(respan(op_span, op), lhs, rhs),
                AssocOp::AssignOp(op) => ExprKind::AssignOp(respan(op_span, op), lhs, rhs),
                _ => ExprKind::Assign(lhs, rhs, op_span),
            };
            lhs = Self::mk_expr(span, kind);
        }

        Ok((lhs, parsed_something))
    }

    fn should_continue_as_assoc_expr(&self, lhs: &Expr) -> PResult<bool> {
        if !self.expr_is_complete(lhs) {
            return Ok(true);
        }
        match AssocOp::from_token(&self.token) {
            Some(
                AssocOp::Assign
                | AssocOp::AssignOp(_)
                | AssocOp::Cast
                | AssocOp::Binary(
                    BinOpKind::BitXor
                    | BinOpKind::Div
                    | BinOpKind::Rem
                    | BinOpKind::Shr
                    | BinOpKind::Le
                    | BinOpKind::Gt
                    | BinOpKind::Ge,
                ),
            ) => self.expected("expression"),
            _ => Ok(false),
        }
    }

    fn check_assoc_op(&self) -> Option<AssocOp> {
        let op = AssocOp::from_token(&self.token)?;
        let ends_const_arg = matches!(
            op,
            AssocOp::Binary(BinOpKind::Shr | BinOpKind::Gt | BinOpKind::Ge)
                | AssocOp::AssignOp(AssignOpKind::ShrAssign)
        );
        let ends_pat = matches!(
            op,
            AssocOp::Assign
                | AssocOp::AssignOp(_)
                | AssocOp::Binary(BinOpKind::BitOr)
                | AssocOp::Range(_)
        );
        if ends_const_arg && self.restrictions.contains(Restrictions::CONST_EXPR)
            || ends_pat && self.restrictions.contains(Restrictions::IS_PAT)
        {
            None
        } else {
            Some(op)
        }
    }

    fn check_no_postfix_decrement(&self) -> PResult<()> {
        if self.prev_token.kind == token::Minus
            && self.token.kind == token::Minus
            && self.prev_token.span.hi() == self.token.span.lo()
            && !self.look_ahead(1, Token::can_begin_expr)
        {
            return Err(Diag::new(
                self.prev_token.span.to(self.token.span),
                "Rust has no postfix decrement operator",
            ));
        }
        Ok(())
    }

    fn expr_is_complete(&self, expr: &Expr) -> bool {
        self.restrictions.contains(Restrictions::STMT_EXPR) && classify::expr_is_complete(expr)
    }

    fn parse_expr_range(
        &mut self,
        min_prec: Bound<ExprPrecedence>,
        lhs: Box<Expr>,
        limits: RangeLimits,
        op_span: Span,
    ) -> PResult<Box<Expr>> {
        let rhs = if self.is_at_start_of_range_notation_rhs() {
            Some(self.parse_expr_assoc(min_prec)?)
        } else {
            None
        };
        let rhs_span = rhs.as_ref().map_or(op_span, |rhs| rhs.span);
        let span = mk_expr_sp(&lhs, lhs.span, op_span, rhs_span);
        let kind = mk_range(op_span, Some(lhs), rhs, limits)?;
        Ok(Self::mk_expr(span, kind))
    }

    fn is_at_start_of_range_notation_rhs(&self) -> bool {
        if self.check(token::OpenBrace) {
            !self.restrictions.contains(Restrictions::NO_STRUCT_LITERAL)
        } else {
            self.token.can_begin_expr()
        }
    }

    fn parse_expr_prefix_range(&mut self, attrs: &AttrVec) -> PResult<Box<Expr>> {
        let lo = self.token.span;
        if !attrs.is_empty() {
            return Err(Diag::new(
                lo,
                "attributes are not allowed on range expressions starting with `..`",
            ));
        }
        let limits = match self.token.kind {
            token::DotDot => RangeLimits::HalfOpen,
            token::DotDotEq => RangeLimits::Closed,
            _ => return self.unexpected(),
        };
        self.bump();
        let end = if self.is_at_start_of_range_notation_rhs() {
            Some(self.parse_expr_assoc(Bound::Excluded(ExprPrecedence::Range))?)
        } else {
            None
        };
        let span = end.as_ref().map_or(lo, |end| lo.to(end.span));
        let kind = mk_range(lo, None, end, limits)?;
        Ok(Self::mk_expr(span, kind))
    }

    fn parse_expr_prefix(&mut self, attrs: AttrVec) -> PResult<Box<Expr>> {
        self.descend()?;
        let lo = self.token.span;
        let (span, kind) = match self.token.kind {
            token::Bang => self.parse_expr_unary(lo, UnOp::Not)?,
            token::Minus => self.parse_expr_unary(lo, UnOp::Neg)?,
            token::Star => self.parse_expr_unary(lo, UnOp::Deref)?,
            token::And | token::AndAnd => self.parse_expr_borrow(lo)?,
            token::Ident(kw::Move, IdentKind::Normal)
                if self.look_ahead(1, |token| token.kind == token::OpenParen) =>
            {
                self.parse_expr_move(lo)?
            }
            _ => return self.parse_expr_dot_or_call(attrs),
        };
        Ok(Self::mk_expr_with_attrs(span, kind, attrs))
    }

    fn parse_expr_prefix_common(&mut self, lo: Span) -> PResult<(Span, Box<Expr>)> {
        let attrs = self.parse_outer_attributes()?;
        let expr = if self.token.is_range_separator() {
            self.parse_expr_prefix_range(&attrs)?
        } else {
            self.parse_expr_prefix(attrs)?
        };
        Ok((lo.to(expr.span), expr))
    }

    fn parse_expr_unary(&mut self, lo: Span, op: UnOp) -> PResult<(Span, ExprKind)> {
        self.bump();
        let (span, expr) = self.parse_expr_prefix_common(lo)?;
        Ok((span, ExprKind::Unary(op, expr)))
    }

    fn parse_expr_move(&mut self, move_kw: Span) -> PResult<(Span, ExprKind)> {
        self.bump();
        self.expect(token::OpenParen)?;
        let expr = self.parse_expr()?;
        self.expect(token::CloseParen)?;
        let span = move_kw.to(self.prev_token.span);
        Ok((span, ExprKind::Move(expr, move_kw)))
    }

    fn parse_assoc_op_cast(
        &mut self,
        lhs: Box<Expr>,
        lhs_span: Span,
        op_span: Span,
    ) -> PResult<Box<Expr>> {
        let ty = self.parse_ty_no_plus()?;
        let span = mk_expr_sp(&lhs, lhs_span, op_span, ty.span);
        let cast = Self::mk_expr(span, ExprKind::Cast(lhs, ty));
        let with_postfix = self.parse_expr_dot_or_call_with(AttrVec::new(), cast, span)?;
        if !matches!(with_postfix.kind, ExprKind::Cast(..)) {
            return Err(Diag::new(
                span,
                "a cast cannot be followed by a postfix operator",
            ));
        }
        Ok(with_postfix)
    }

    fn parse_expr_borrow(&mut self, lo: Span) -> PResult<(Span, ExprKind)> {
        self.expect_and()?;
        if self.token.is_lifetime() && self.look_ahead(1, |token| token.kind != token::Colon) {
            return Err(Diag::new(
                self.token.span,
                "borrow expressions cannot be annotated with lifetimes",
            ));
        }
        let (borrow_kind, mutbl) = self.parse_borrow_modifiers();
        let (span, expr) = self.parse_expr_prefix_common(lo)?;
        Ok((span, ExprKind::AddrOf(borrow_kind, mutbl, expr)))
    }

    fn parse_borrow_modifiers(&mut self) -> (BorrowKind, Mutability) {
        if self.check_keyword(kw::Raw) && self.look_ahead(1, Token::is_mutability) {
            self.bump();
            let mutbl = self.parse_mut_or_const().unwrap_or(Mutability::Not);
            return (BorrowKind::Raw, mutbl);
        }
        match self.parse_pin_and_mut() {
            (Pinnedness::Not, mutbl) => (BorrowKind::Ref, mutbl),
            (Pinnedness::Pinned, mutbl) => (BorrowKind::Pin, mutbl),
        }
    }

    fn parse_expr_dot_or_call(&mut self, attrs: AttrVec) -> PResult<Box<Expr>> {
        let base = self.parse_expr_bottom()?;
        let span = base.span;
        self.parse_expr_dot_or_call_with(attrs, base, span)
    }

    pub(super) fn parse_expr_dot_or_call_with(
        &mut self,
        mut attrs: AttrVec,
        mut expr: Box<Expr>,
        lo: Span,
    ) -> PResult<Box<Expr>> {
        loop {
            if !matches!(
                self.token.kind,
                token::Question | token::Dot | token::OpenParen | token::OpenBracket
            ) {
                break;
            }
            self.link()?;
            expr = if self.eat(token::Question) {
                Self::mk_expr(lo.to(self.prev_token.span), ExprKind::Try(expr))
            } else if self.eat(token::Dot) {
                self.parse_dot_suffix_expr(lo, expr)?
            } else if self.expr_is_complete(&expr) {
                break;
            } else if self.check(token::OpenParen) {
                self.parse_expr_fn_call(lo, expr)?
            } else {
                self.parse_expr_index(lo, expr)?
            };
        }
        if !attrs.is_empty() {
            mem::swap(&mut expr.attrs, &mut attrs);
            expr.attrs.extend(attrs);
        }
        Ok(expr)
    }

    fn parse_dot_suffix_expr(&mut self, lo: Span, base: Box<Expr>) -> PResult<Box<Expr>> {
        let span = self.token.span;
        match self.token.kind {
            token::Ident(..) => self.parse_dot_suffix(base, lo),
            token::Literal(lit) if lit.kind == token::Integer => {
                check_tuple_index_suffix(lit.suffix, span)?;
                self.bump();
                Ok(Self::mk_field_access(
                    lo,
                    base,
                    Ident::new(lit.symbol, span),
                ))
            }
            token::Literal(lit) if lit.kind == token::Float => match break_up_float(lit, span)? {
                DestructuredFloat::Single(field) => {
                    self.bump();
                    Ok(Self::mk_field_access(lo, base, field))
                }
                DestructuredFloat::TrailingDot(field, dot_span) => {
                    self.token =
                        Token::new(token::Ident(field.name, IdentKind::Normal), field.span);
                    self.bump_with(Token::new(token::Dot, dot_span), self.token_spacing);
                    Ok(Self::mk_field_access(lo, base, field))
                }
                DestructuredFloat::MiddleDot(first, second) => {
                    let second_token =
                        Token::new(token::Ident(second.name, IdentKind::Normal), second.span);
                    self.bump_with(second_token, self.token_spacing);
                    self.bump();
                    let base = Self::mk_field_access(lo, base, first);
                    Ok(Self::mk_field_access(lo, base, second))
                }
            },
            _ => self.unexpected(),
        }
    }

    #[expect(
        clippy::unnecessary_box_returns,
        reason = "the syntax tree keeps its nodes in boxes"
    )]
    fn mk_field_access(lo: Span, base: Box<Expr>, field: Ident) -> Box<Expr> {
        Self::mk_expr(lo.to(field.span), ExprKind::Field(base, field))
    }

    pub(super) fn parse_floating_field_access(&mut self) -> PResult<ThinVec<Ident>> {
        let mut fields = ThinVec::new();
        loop {
            let expr = self.parse_expr()?;
            let start = fields.len();
            let mut current = &expr;
            while let ExprKind::Field(base, field) = &current.kind {
                fields.insert(start, *field);
                current = base;
            }
            let leaf = match &current.kind {
                ExprKind::Lit(lit) if matches!(lit.kind, token::Float | token::Integer) => {
                    break_up_float(*lit, current.span)?
                }
                ExprKind::Path(None, path) => match path.as_single_argless_ident() {
                    Some(field) => DestructuredFloat::Single(field),
                    None => return invalid_offset_of(current.span),
                },
                _ => return invalid_offset_of(current.span),
            };
            let trailing_dot = match leaf {
                DestructuredFloat::Single(field) => {
                    fields.insert(start, field);
                    None
                }
                DestructuredFloat::TrailingDot(field, dot_span) => {
                    fields.insert(start, field);
                    Some(dot_span)
                }
                DestructuredFloat::MiddleDot(first, second) => {
                    fields.insert(start, second);
                    fields.insert(start, first);
                    None
                }
            };
            let is_end = self.token.kind.close_delim().is_some() || self.check(token::Comma);
            match trailing_dot {
                None if is_end => return Ok(fields),
                Some(_) if !is_end => {}
                _ => return invalid_offset_of(trailing_dot.unwrap_or(self.token.span)),
            }
        }
    }

    fn parse_expr_fn_call(&mut self, lo: Span, callee: Box<Expr>) -> PResult<Box<Expr>> {
        let args = self.parse_expr_paren_seq()?;
        Ok(Self::mk_expr(
            lo.to(self.prev_token.span),
            ExprKind::Call(callee, args),
        ))
    }

    fn parse_expr_index(&mut self, lo: Span, base: Box<Expr>) -> PResult<Box<Expr>> {
        let open_span = self.token.span;
        self.bump();
        let index = self.parse_expr()?;
        self.expect(token::CloseBracket)?;
        let brackets_span = open_span.to(self.prev_token.span);
        Ok(Self::mk_expr(
            lo.to(self.prev_token.span),
            ExprKind::Index(base, index, brackets_span),
        ))
    }

    fn parse_dot_suffix(&mut self, receiver: Box<Expr>, lo: Span) -> PResult<Box<Expr>> {
        if current_edition() >= Edition::Edition2018 && self.eat_keyword(kw::Await) {
            self.check_not_called_without_args("await")?;
            let await_span = self.prev_token.span;
            return Ok(Self::mk_expr(
                lo.to(await_span),
                ExprKind::Await(receiver, await_span),
            ));
        }
        if self.eat_keyword(kw::Use) {
            self.check_not_called_without_args("use")?;
            let use_span = self.prev_token.span;
            return Ok(Self::mk_expr(
                lo.to(use_span),
                ExprKind::Use(receiver, use_span),
            ));
        }
        if self.eat_keyword(kw::Match) {
            return self.parse_match_block(lo, receiver, MatchKind::Postfix);
        }
        if self.eat_keyword(kw::Yield) {
            let kind = ExprKind::Yield(YieldKind::Postfix(receiver));
            return Ok(Self::mk_expr(lo.to(self.prev_token.span), kind));
        }

        let fn_span_lo = self.token.span;
        let seg = self.parse_path_segment(PathStyle::Expr)?;
        let kind = if self.check(token::OpenParen) {
            let args = self.parse_expr_paren_seq()?;
            ExprKind::MethodCall(Box::new(MethodCall {
                seg,
                receiver,
                args,
                span: fn_span_lo.to(self.prev_token.span),
            }))
        } else if let Some(args) = seg.args {
            return Err(Diag::new(
                args.span(),
                "field expressions cannot have generic arguments",
            ));
        } else {
            ExprKind::Field(receiver, seg.ident)
        };
        Ok(Self::mk_expr(lo.to(self.prev_token.span), kind))
    }

    fn check_not_called_without_args(&self, keyword: &str) -> PResult<()> {
        if self.check(token::OpenParen)
            && self.look_ahead(1, |token| token.kind == token::CloseParen)
        {
            return Err(Diag::new(
                self.token.span,
                format!("incorrect use of `{keyword}`"),
            ));
        }
        Ok(())
    }

    fn parse_expr_bottom(&mut self) -> PResult<Box<Expr>> {
        self.descend()?;
        let restrictions = self.restrictions;
        self.with_res(restrictions - Restrictions::ALLOW_LET, |this| {
            this.parse_expr_bottom_without_let(restrictions)
        })
    }

    fn parse_expr_bottom_without_let(
        &mut self,
        outer_restrictions: Restrictions,
    ) -> PResult<Box<Expr>> {
        let lo = self.token.span;
        if self.token.is_lit() {
            self.parse_expr_lit()
        } else if self.check(token::OpenParen) {
            self.parse_expr_tuple_parens(outer_restrictions)
        } else if self.check(token::OpenBrace) {
            self.parse_expr_block(None, lo, BlockCheckMode::Default)
        } else if self.check(token::Or) || self.check(token::OrOr) {
            self.parse_expr_closure()
        } else if self.check(token::OpenBracket) {
            self.parse_expr_array_or_repeat()
        } else if self.is_builtin() {
            self.parse_expr_builtin()
        } else if self.token.is_path_start() {
            self.parse_expr_path_start()
        } else if self.check_keyword(kw::Move)
            || self.check_keyword(kw::Use)
            || self.check_keyword(kw::Static)
            || self.check_const_closure()
        {
            self.parse_expr_closure()
        } else if self.eat_keyword(kw::If) {
            self.parse_expr_if()
        } else if self.check_keyword(kw::For) {
            if self.choose_generics_over_qpath(1) {
                self.parse_expr_closure()
            } else {
                self.bump();
                self.parse_expr_for(None, lo)
            }
        } else if self.eat_keyword(kw::While) {
            self.parse_expr_while(None, lo)
        } else if let Some(label) = self.eat_label()? {
            self.parse_expr_labeled(label)
        } else if self.eat_keyword(kw::Loop) {
            self.parse_expr_loop(None, lo)
        } else if self.eat_keyword(kw::Match) {
            self.parse_expr_match()
        } else if self.eat_keyword(kw::Unsafe) {
            self.parse_expr_block(None, lo, BlockCheckMode::Unsafe)
        } else if self.check_inline_const(0) {
            self.parse_const_block(lo)
        } else if self.is_try_block() {
            self.bump();
            self.parse_try_block(lo)
        } else if self.eat_keyword(kw::Return) {
            self.parse_expr_return()
        } else if self.eat_keyword(kw::Continue) {
            self.parse_expr_continue(lo)
        } else if self.eat_keyword(kw::Break) {
            self.parse_expr_break()
        } else if self.eat_keyword(kw::Yield) {
            self.parse_expr_yield()
        } else if self.is_do_yeet() {
            self.parse_expr_yeet()
        } else if self.eat_keyword(kw::Become) {
            self.parse_expr_become()
        } else if self.check_keyword(kw::Let) {
            self.parse_expr_let(outer_restrictions)
        } else if self.eat_keyword(kw::Underscore) {
            Ok(Self::mk_expr(lo, ExprKind::Underscore))
        } else {
            let edition = current_edition();
            let at_async = edition >= Edition::Edition2018 && self.check_keyword(kw::Async);
            let is_gen_block = edition >= Edition::Edition2024
                && self.is_gen_block(kw::Gen, usize::from(at_async))
                || at_async && self.is_gen_block(kw::Async, 0);
            if is_gen_block {
                self.parse_gen_block()
            } else if at_async {
                self.parse_expr_closure()
            } else {
                self.parse_expr_lit()
            }
        }
    }

    fn parse_expr_lit(&mut self) -> PResult<Box<Expr>> {
        let Some(lit) = token::Lit::from_token(&self.token) else {
            return self.expected("expression");
        };
        self.bump();
        Ok(Self::mk_expr(self.prev_token.span, ExprKind::Lit(lit)))
    }

    fn parse_expr_tuple_parens(&mut self, restrictions: Restrictions) -> PResult<Box<Expr>> {
        let lo = self.token.span;
        let (mut exprs, trailing) = self.parse_paren_comma_seq(|this| {
            this.parse_expr_with(restrictions & Restrictions::ALLOW_LET)
        })?;
        let kind = if exprs.len() == 1
            && trailing == Trailing::No
            && let Some(expr) = exprs.pop()
        {
            ExprKind::Paren(expr)
        } else {
            self.mark_single(lo, exprs.len());
            ExprKind::Tup(exprs)
        };
        Ok(Self::mk_expr(lo.to(self.prev_token.span), kind))
    }

    fn parse_expr_array_or_repeat(&mut self) -> PResult<Box<Expr>> {
        let lo = self.token.span;
        self.bump();
        let kind = if self.eat(token::CloseBracket) {
            ExprKind::Array(ThinVec::new())
        } else {
            let first = self.parse_expr()?;
            if self.eat(token::Semi) {
                let count = self.parse_expr_anon_const()?;
                self.expect(token::CloseBracket)?;
                ExprKind::Repeat(first, count)
            } else if self.eat(token::Comma) {
                let sep = SeqSep::trailing_allowed(token::Comma);
                let (rest, _) =
                    self.parse_seq_to_end(token::CloseBracket, sep, Self::parse_expr)?;
                let mut exprs = thin_vec![first];
                exprs.extend(rest);
                ExprKind::Array(exprs)
            } else {
                self.expect(token::CloseBracket)?;
                ExprKind::Array(thin_vec![first])
            }
        };
        Ok(Self::mk_expr(lo.to(self.prev_token.span), kind))
    }

    fn parse_expr_path_start(&mut self) -> PResult<Box<Expr>> {
        let (qself, path) = if self.eat_lt() {
            let (qself, path) = self.parse_qpath(PathStyle::Expr)?;
            (Some(qself), path)
        } else {
            (None, self.parse_path(PathStyle::Expr)?)
        };
        let lo = path.span;
        if self.eat(token::Bang) {
            if qself.is_some() {
                return Err(Diag::new(lo, "macros cannot use qualified paths"));
            }
            let args = self.parse_delim_args()?;
            let kind = ExprKind::MacCall(Box::new(MacCall { path, args }));
            Ok(Self::mk_expr(lo.to(self.prev_token.span), kind))
        } else if self.is_at_struct_literal_brace()? {
            self.bump();
            self.parse_expr_struct(qself, path)
        } else {
            Ok(Self::mk_expr(lo, ExprKind::Path(qself, path)))
        }
    }

    fn parse_expr_labeled(&mut self, label: Label) -> PResult<Box<Expr>> {
        let lo = label.ident.span;
        self.expect(token::Colon)?;
        if self.eat_keyword(kw::While) {
            self.parse_expr_while(Some(label), lo)
        } else if self.eat_keyword(kw::For) {
            self.parse_expr_for(Some(label), lo)
        } else if self.eat_keyword(kw::Loop) {
            self.parse_expr_loop(Some(label), lo)
        } else if self.check(token::OpenBrace) {
            self.parse_expr_block(Some(label), lo, BlockCheckMode::Default)
        } else {
            self.expected("`while`, `for`, `loop` or `{` after a label")
        }
    }

    fn parse_expr_opt(&mut self) -> PResult<Option<Box<Expr>>> {
        if self.token.can_begin_expr() {
            self.parse_expr().map(Some)
        } else {
            Ok(None)
        }
    }

    fn parse_expr_return(&mut self) -> PResult<Box<Expr>> {
        let lo = self.prev_token.span;
        let kind = ExprKind::Ret(self.parse_expr_opt()?);
        Ok(Self::mk_expr(lo.to(self.prev_token.span), kind))
    }

    fn parse_expr_yeet(&mut self) -> PResult<Box<Expr>> {
        let lo = self.token.span;
        self.bump();
        self.bump();
        let kind = ExprKind::Yeet(self.parse_expr_opt()?);
        Ok(Self::mk_expr(lo.to(self.prev_token.span), kind))
    }

    fn parse_expr_become(&mut self) -> PResult<Box<Expr>> {
        let lo = self.prev_token.span;
        let kind = ExprKind::Become(self.parse_expr()?);
        Ok(Self::mk_expr(lo.to(self.prev_token.span), kind))
    }

    fn parse_expr_break(&mut self) -> PResult<Box<Expr>> {
        let lo = self.prev_token.span;
        let label = self.eat_label()?;
        if label.is_some() && self.check(token::Colon) {
            return Err(Diag::new(
                self.token.span,
                "a labeled expression after `break` needs parentheses",
            ));
        }
        let value = if self.check(token::OpenBrace)
            && self.restrictions.contains(Restrictions::NO_STRUCT_LITERAL)
        {
            None
        } else {
            self.parse_expr_opt()?
        };
        let kind = ExprKind::Break(label, value);
        Ok(Self::mk_expr(lo.to(self.prev_token.span), kind))
    }

    fn parse_expr_continue(&mut self, lo: Span) -> PResult<Box<Expr>> {
        let label = self.eat_label()?;
        if label.is_none() && self.token.is_ident() {
            return self.expected("a label");
        }
        Ok(Self::mk_expr(
            lo.to(self.prev_token.span),
            ExprKind::Continue(label),
        ))
    }

    fn parse_expr_yield(&mut self) -> PResult<Box<Expr>> {
        let lo = self.prev_token.span;
        let kind = ExprKind::Yield(YieldKind::Prefix(self.parse_expr_opt()?));
        Ok(Self::mk_expr(lo.to(self.prev_token.span), kind))
    }

    fn parse_expr_builtin(&mut self) -> PResult<Box<Expr>> {
        self.parse_builtin(|this, lo, ident| {
            let kind = match ident.name {
                sym::offset_of => this.parse_expr_offset_of()?,
                sym::type_ascribe => this.parse_expr_type_ascribe()?,
                sym::wrap_binder => {
                    this.parse_expr_unsafe_binder_cast(UnsafeBinderCastKind::Wrap)?
                }
                sym::unwrap_binder => {
                    this.parse_expr_unsafe_binder_cast(UnsafeBinderCastKind::Unwrap)?
                }
                _ => return Ok(None),
            };
            Ok(Some(Self::mk_expr(lo.to(this.token.span), kind)))
        })
    }

    pub(super) fn parse_builtin<T>(
        &mut self,
        parse: impl FnOnce(&mut Self, Span, Ident) -> PResult<Option<T>>,
    ) -> PResult<T> {
        let lo = self.token.span;
        self.bump();
        self.bump();
        let Some((ident, IdentKind::Normal)) = self.token.ident() else {
            return self.expected("identifier after `builtin #`");
        };
        self.bump();
        self.expect(token::OpenParen)?;
        let Some(result) = parse(self, lo, ident)? else {
            return Err(Diag::new(
                lo.to(ident.span),
                format!("unknown `builtin #` construct `{ident}`"),
            ));
        };
        self.expect(token::CloseParen)?;
        Ok(result)
    }

    fn parse_expr_offset_of(&mut self) -> PResult<ExprKind> {
        let container = self.parse_ty()?;
        self.expect(token::Comma)?;
        let fields = self.parse_floating_field_access()?;
        self.eat(token::Comma);
        Ok(ExprKind::OffsetOf(container, fields))
    }

    fn parse_expr_type_ascribe(&mut self) -> PResult<ExprKind> {
        let expr = self.parse_expr()?;
        self.expect(token::Comma)?;
        Ok(ExprKind::Type(expr, self.parse_ty()?))
    }

    fn parse_expr_unsafe_binder_cast(&mut self, kind: UnsafeBinderCastKind) -> PResult<ExprKind> {
        let expr = self.parse_expr()?;
        let ty = if self.eat(token::Comma) {
            Some(self.parse_ty()?)
        } else {
            None
        };
        Ok(ExprKind::UnsafeBinderCast(kind, expr, ty))
    }

    pub(super) fn parse_opt_str_lit(&mut self) -> PResult<Option<StrLit>> {
        let span = self.token.span;
        let Some(lit) = token::Lit::from_token(&self.token) else {
            return Ok(None);
        };
        let style = match lit.kind {
            token::StrRaw(hashes) => StrStyle::Raw(hashes),
            _ => StrStyle::Cooked,
        };
        match lit.unescaped_str() {
            Some(symbol_unescaped) if lit.suffix.is_none() => {
                self.bump();
                Ok(Some(StrLit {
                    symbol: lit.symbol,
                    suffix: None,
                    symbol_unescaped,
                    style,
                    span,
                }))
            }
            _ => Err(Diag::new(span, "expected a string literal without suffix")),
        }
    }

    pub(super) fn parse_literal_maybe_minus(&mut self) -> PResult<Box<Expr>> {
        let lo = self.token.span;
        let has_minus = self.eat(token::Minus);
        let expr = self.parse_expr_lit()?;
        if has_minus {
            let span = lo.to(self.prev_token.span);
            Ok(Self::mk_expr(span, ExprKind::Unary(UnOp::Neg, expr)))
        } else {
            Ok(expr)
        }
    }

    pub(super) fn parse_expr_block(
        &mut self,
        label: Option<Label>,
        lo: Span,
        mode: BlockCheckMode,
    ) -> PResult<Box<Expr>> {
        let (attrs, block) = self.parse_block_common(lo, mode)?;
        Ok(Self::mk_expr_with_attrs(
            block.span,
            ExprKind::Block(block, label),
            attrs,
        ))
    }

    fn parse_expr_closure(&mut self) -> PResult<Box<Expr>> {
        let lo = self.token.span;
        let binder = if self.check_keyword(kw::For) {
            let (generic_params, _) = self.parse_higher_ranked_binder()?;
            ClosureBinder::For {
                span: lo.to(self.prev_token.span),
                generic_params,
            }
        } else {
            ClosureBinder::NotPresent
        };
        let constness = self.parse_closure_constness();
        let movability = if self.eat_keyword(kw::Static) {
            Movability::Static
        } else {
            Movability::Movable
        };
        let coroutine_marker = if current_edition() >= Edition::Edition2018 {
            self.parse_coroutine_marker()
        } else {
            None
        };
        let capture_clause = self.parse_capture_clause();
        let (fn_decl, fn_arg_span) = self.parse_fn_block_decl()?;
        let decl_hi = self.prev_token.span;
        let body = match fn_decl.output {
            FnRetTy::Default(_) => {
                let restrictions =
                    self.restrictions - Restrictions::STMT_EXPR - Restrictions::ALLOW_LET;
                self.parse_expr_with(restrictions)?
            }
            FnRetTy::Ty(_) => {
                self.parse_expr_block(None, self.token.span, BlockCheckMode::Default)?
            }
        };
        Ok(Self::mk_expr(
            lo.to(body.span),
            ExprKind::Closure(Box::new(Closure {
                binder,
                capture_clause,
                constness,
                coroutine_marker,
                movability,
                fn_decl,
                body,
                fn_decl_span: lo.to(decl_hi),
                fn_arg_span,
            })),
        ))
    }

    fn parse_capture_clause(&mut self) -> CaptureBy {
        if self.eat_keyword(kw::Move) {
            CaptureBy::Value {
                move_kw: self.prev_token.span,
            }
        } else if self.eat_keyword(kw::Use) {
            CaptureBy::Use {
                use_kw: self.prev_token.span,
            }
        } else {
            CaptureBy::Ref
        }
    }

    fn parse_fn_block_decl(&mut self) -> PResult<(Box<FnDecl>, Span)> {
        let arg_start = self.token.span.lo();
        self.marks.closure(arg_start.to_usize());
        let inputs = if self.eat(token::OrOr) {
            self.marks.split((arg_start + BytePos(1)).to_usize());
            ThinVec::new()
        } else {
            self.expect(token::Or)?;
            let (params, _) = self.parse_seq_to_before_tokens(
                &[token::Or, token::OrOr],
                SeqSep::trailing_allowed(token::Comma),
                Self::parse_fn_block_param,
            )?;
            self.expect_or()?;
            params
        };
        let arg_span = self.prev_token.span.with_lo(arg_start);
        let output =
            self.parse_ret_ty(AllowPlus::Yes, RecoverQPath::Yes, RecoverReturnSign::Yes)?;
        Ok((Box::new(FnDecl { inputs, output }), arg_span))
    }

    fn parse_fn_block_param(&mut self) -> PResult<Param> {
        let lo = self.token.span;
        let attrs = self.parse_outer_attributes()?;
        let pat = Box::new(self.parse_pat_no_top_alt()?);
        let ty = if self.eat(token::Colon) {
            self.parse_ty()?
        } else {
            Self::mk_ty(pat.span, TyKind::Infer)
        };
        Ok(Param {
            attrs,
            ty,
            pat,
            span: lo.to(self.prev_token.span),
        })
    }

    fn parse_expr_if(&mut self) -> PResult<Box<Expr>> {
        self.descend()?;
        let lo = self.prev_token.span;
        let cond = self.parse_expr_cond()?;
        let then = self.parse_block()?;
        let otherwise = if self.eat_keyword(kw::Else) {
            Some(self.parse_expr_else()?)
        } else {
            None
        };
        Ok(Self::mk_expr(
            lo.to(self.prev_token.span),
            ExprKind::If(cond, then, otherwise),
        ))
    }

    fn parse_expr_cond(&mut self) -> PResult<Box<Expr>> {
        let cond =
            self.parse_expr_with(Restrictions::NO_STRUCT_LITERAL | Restrictions::ALLOW_LET)?;
        check_let_placement(&cond, true, LetChainsPolicy::EditionDependent)?;
        Ok(cond)
    }

    fn parse_expr_let(&mut self, restrictions: Restrictions) -> PResult<Box<Expr>> {
        if !restrictions.contains(Restrictions::ALLOW_LET) {
            return self.expected("expression");
        }
        self.bump();
        let lo = self.prev_token.span;
        let pat = self.parse_pat_no_top_guard()?;
        self.expect(token::Eq)?;
        let expr = self.parse_expr_assoc(Bound::Excluded(prec_let_scrutinee_needs_par()))?;
        let span = lo.to(expr.span);
        Ok(Self::mk_expr(
            span,
            ExprKind::Let(Box::new(pat), expr, span),
        ))
    }

    fn parse_expr_else(&mut self) -> PResult<Box<Expr>> {
        if self.eat_keyword(kw::If) {
            return self.parse_expr_if();
        }
        let block = self.parse_block()?;
        Ok(Self::mk_expr(block.span, ExprKind::Block(block, None)))
    }

    fn parse_expr_for(&mut self, label: Option<Label>, lo: Span) -> PResult<Box<Expr>> {
        let is_await = current_edition() >= Edition::Edition2018 && self.eat_keyword(kw::Await);
        let kind = if is_await {
            ForLoopKind::ForAwait
        } else {
            ForLoopKind::For
        };
        let pat = Box::new(self.parse_pat_allow_top_guard()?);
        self.expect_keyword(kw::In)?;
        let iter = self.parse_expr_with(Restrictions::NO_STRUCT_LITERAL)?;
        let (attrs, body) = self.parse_inner_attrs_and_block()?;
        let kind = ExprKind::ForLoop(Box::new(ForLoop {
            pat,
            iter,
            body,
            label,
            kind,
        }));
        Ok(Self::mk_expr_with_attrs(
            lo.to(self.prev_token.span),
            kind,
            attrs,
        ))
    }

    fn parse_expr_while(&mut self, label: Option<Label>, lo: Span) -> PResult<Box<Expr>> {
        let cond = self.parse_expr_cond()?;
        let (attrs, body) = self.parse_inner_attrs_and_block()?;
        let kind = ExprKind::While(cond, body, label);
        Ok(Self::mk_expr_with_attrs(
            lo.to(self.prev_token.span),
            kind,
            attrs,
        ))
    }

    fn parse_expr_loop(&mut self, label: Option<Label>, lo: Span) -> PResult<Box<Expr>> {
        let loop_span = self.prev_token.span;
        let (attrs, body) = self.parse_inner_attrs_and_block()?;
        let kind = ExprKind::Loop(body, label, loop_span);
        Ok(Self::mk_expr_with_attrs(
            lo.to(self.prev_token.span),
            kind,
            attrs,
        ))
    }

    fn eat_label(&mut self) -> PResult<Option<Label>> {
        let Some((ident, kind)) = self.token.lifetime() else {
            return Ok(None);
        };
        let is_keyword = kind == IdentKind::Normal
            && ident
                .as_str()
                .strip_prefix('\'')
                .is_some_and(|name| Symbol::intern(name).is_reserved());
        if is_keyword {
            return Err(Diag::new(ident.span, "labels cannot use keyword names"));
        }
        self.bump();
        Ok(Some(Label { ident }))
    }

    fn parse_expr_match(&mut self) -> PResult<Box<Expr>> {
        let lo = self.prev_token.span;
        let scrutinee = self.parse_expr_with(Restrictions::NO_STRUCT_LITERAL)?;
        self.parse_match_block(lo, scrutinee, MatchKind::Prefix)
    }

    fn parse_match_block(
        &mut self,
        lo: Span,
        scrutinee: Box<Expr>,
        match_kind: MatchKind,
    ) -> PResult<Box<Expr>> {
        self.expect(token::OpenBrace)?;
        let attrs = self.parse_inner_attributes()?;
        let mut arms = ThinVec::new();
        while !self.eat(token::CloseBrace) {
            arms.push(self.parse_arm()?);
        }
        let kind = ExprKind::Match(scrutinee, arms, match_kind);
        Ok(Self::mk_expr_with_attrs(
            lo.to(self.prev_token.span),
            kind,
            attrs,
        ))
    }

    fn parse_arm(&mut self) -> PResult<Arm> {
        let attrs = self.parse_outer_attributes()?;
        let lo = self.token.span;
        let (pat, guard) = self.parse_match_arm_pat_and_guard()?;
        let pat = Box::new(pat);
        let span_before_body = self.prev_token.span;
        let (body, needs_comma) = if matches!(self.token.kind, token::Comma | token::CloseBrace) {
            (None, true)
        } else {
            self.expect(token::FatArrow)?;
            let body = self.parse_expr_with(Restrictions::STMT_EXPR)?;
            let needs_comma = !classify::expr_is_complete(&body);
            (Some(body), needs_comma)
        };
        if !self.eat(token::Comma) && needs_comma && !self.check(token::CloseBrace) {
            return self.expected("`,` or `}`");
        }
        let hi = body.as_ref().map_or(span_before_body, |body| body.span);
        Ok(Arm {
            attrs,
            pat,
            guard,
            body,
            span: lo.to(hi),
        })
    }

    fn parse_match_arm_pat_and_guard(&mut self) -> PResult<(Pat, Option<Box<Guard>>)> {
        let pat = self.parse_pat_no_top_guard()?;
        if let PatKind::Paren(inner) = &pat.kind
            && matches!(inner.kind, PatKind::Guard(..))
        {
            return Err(Diag::new(
                pat.span,
                "unexpected parentheses surrounding `match` arm pattern",
            ));
        }
        let guard = if self.eat_keyword(kw::If) {
            Some(self.parse_match_arm_guard_cond()?)
        } else {
            None
        };
        Ok((pat, guard))
    }

    fn parse_match_arm_guard_cond(&mut self) -> PResult<Box<Guard>> {
        let if_span = self.prev_token.span;
        let cond = self.parse_expr_with(Restrictions::ALLOW_LET)?;
        check_let_placement(&cond, true, LetChainsPolicy::AlwaysAllowed)?;
        let span_with_leading_if = if_span.to(cond.span);
        Ok(Box::new(Guard {
            cond: *cond,
            span_with_leading_if,
        }))
    }

    pub(super) fn is_builtin(&self) -> bool {
        self.token.is_keyword(kw::Builtin) && self.look_ahead(1, |token| token.kind == token::Pound)
    }

    fn parse_try_block(&mut self, lo: Span) -> PResult<Box<Expr>> {
        let annotation = if self.eat_keyword(sym::bikeshed) {
            Some(self.parse_ty()?)
        } else {
            None
        };
        let (attrs, body) = self.parse_inner_attrs_and_block()?;
        if self.check_keyword(kw::Catch) {
            return Err(Diag::new(
                self.token.span,
                "keyword `catch` cannot follow a `try` block",
            ));
        }
        let span = lo.to(body.span);
        Ok(Self::mk_expr_with_attrs(
            span,
            ExprKind::TryBlock(body, annotation),
            attrs,
        ))
    }

    fn is_do_yeet(&self) -> bool {
        self.token.is_keyword(kw::Do) && self.is_keyword_ahead(1, &[kw::Yeet])
    }

    fn is_try_block(&self) -> bool {
        self.token.is_keyword(kw::Try)
            && self.look_ahead(1, |token| {
                token.kind == token::OpenBrace || token.is_keyword(sym::bikeshed)
            })
            && current_edition() >= Edition::Edition2018
    }

    fn parse_gen_block(&mut self) -> PResult<Box<Expr>> {
        let lo = self.token.span;
        let kind = if !self.eat_keyword(kw::Async) {
            self.expect_keyword(kw::Gen)?;
            CoroutineKind::Gen
        } else if self.eat_keyword(kw::Gen) {
            CoroutineKind::AsyncGen
        } else {
            CoroutineKind::Async
        };
        let capture_clause = self.parse_capture_clause();
        let decl_span = lo.to(self.prev_token.span);
        let (attrs, body) = self.parse_inner_attrs_and_block()?;
        let kind = ExprKind::Gen(capture_clause, body, kind, decl_span);
        Ok(Self::mk_expr_with_attrs(
            lo.to(self.prev_token.span),
            kind,
            attrs,
        ))
    }

    fn is_gen_block(&self, keyword: Symbol, lookahead: usize) -> bool {
        let is_brace_ahead =
            |dist| self.look_ahead(dist, |token: &Token| token.kind == token::OpenBrace);
        self.is_keyword_ahead(lookahead, &[keyword])
            && (is_brace_ahead(lookahead.plus(1))
                || self.is_keyword_ahead(lookahead.plus(1), &[kw::Move, kw::Use])
                    && is_brace_ahead(lookahead.plus(2)))
    }

    pub(super) fn is_async_gen_block(&self) -> bool {
        self.token.is_keyword(kw::Async) && self.is_gen_block(kw::Gen, 1)
    }

    fn is_likely_struct_lit(&self) -> bool {
        self.look_ahead(1, Token::is_ident)
            && self.look_ahead(2, |token| matches!(token.kind, token::Comma | token::Colon))
    }

    fn is_at_struct_literal_brace(&self) -> PResult<bool> {
        if !self.check(token::OpenBrace) {
            return Ok(false);
        }
        if !self.restrictions.contains(Restrictions::NO_STRUCT_LITERAL) {
            return Ok(true);
        }
        if self.is_likely_struct_lit() {
            let mut trial = self.clone();
            trial.bump();
            if trial.parse_struct_fields().is_ok()
                && matches!(trial.token.kind, token::CloseBrace | token::Comma)
            {
                return Err(Diag::new(
                    self.token.span,
                    "struct literals are not allowed here",
                ));
            }
        }
        Ok(false)
    }

    fn parse_struct_fields(&mut self) -> PResult<(ThinVec<ExprField>, StructRest)> {
        let mut fields = ThinVec::new();
        while !self.check(token::CloseBrace) {
            if self.eat(token::DotDot) {
                let rest = if self.check(token::CloseBrace) {
                    StructRest::Rest(self.prev_token.span)
                } else {
                    StructRest::Base(self.parse_expr()?)
                };
                return Ok((fields, rest));
            }
            fields.push(self.parse_expr_field()?);
            self.expect_one_of(&[token::Comma], &[token::CloseBrace])?;
        }
        Ok((fields, StructRest::None))
    }

    pub(super) fn parse_expr_struct(
        &mut self,
        qself: Option<Box<QSelf>>,
        path: Path,
    ) -> PResult<Box<Expr>> {
        let lo = path.span;
        let (fields, rest) = self.parse_struct_fields()?;
        self.expect(token::CloseBrace)?;
        let kind = ExprKind::Struct(Box::new(StructExpr {
            qself,
            path,
            fields,
            rest,
        }));
        Ok(Self::mk_expr(lo.to(self.prev_token.span), kind))
    }

    fn parse_expr_field(&mut self) -> PResult<ExprField> {
        let attrs = self.parse_outer_attributes()?;
        let lo = self.token.span;
        let is_shorthand =
            !self.look_ahead(1, |token| matches!(token.kind, token::Colon | token::Eq));
        let (ident, expr) = if is_shorthand {
            let ident = self.parse_ident()?;
            let path = Path::from_ident(ident);
            (ident, Self::mk_expr(ident.span, ExprKind::Path(None, path)))
        } else {
            let ident = self.parse_field_name()?;
            self.expect(token::Colon)?;
            (ident, self.parse_expr()?)
        };
        Ok(ExprField {
            ident,
            span: lo.to(expr.span),
            expr,
            is_shorthand,
            attrs,
        })
    }

    #[expect(
        clippy::unnecessary_box_returns,
        reason = "the syntax tree keeps its nodes in boxes"
    )]
    pub(super) fn mk_expr_with_attrs(span: Span, kind: ExprKind, attrs: AttrVec) -> Box<Expr> {
        Box::new(Expr { kind, span, attrs })
    }

    #[expect(
        clippy::unnecessary_box_returns,
        reason = "the syntax tree keeps its nodes in boxes"
    )]
    pub(super) fn mk_expr(span: Span, kind: ExprKind) -> Box<Expr> {
        Self::mk_expr_with_attrs(span, kind, AttrVec::new())
    }

    #[expect(
        clippy::unnecessary_box_returns,
        reason = "the syntax tree keeps its nodes in boxes"
    )]
    pub(super) fn mk_unit_expr(span: Span) -> Box<Expr> {
        Self::mk_expr(span, ExprKind::Tup(ThinVec::new()))
    }

    #[expect(
        clippy::unnecessary_box_returns,
        reason = "the syntax tree keeps its nodes in boxes"
    )]
    pub(super) fn mk_closure_expr(span: Span, body: Box<Expr>) -> Box<Expr> {
        Self::mk_expr(
            span,
            ExprKind::Closure(Box::new(Closure {
                binder: ClosureBinder::NotPresent,
                capture_clause: CaptureBy::Ref,
                constness: Const::No,
                coroutine_marker: None,
                movability: Movability::Movable,
                fn_decl: Box::new(FnDecl {
                    inputs: ThinVec::new(),
                    output: FnRetTy::Default(span),
                }),
                body,
                fn_decl_span: span,
                fn_arg_span: span,
            })),
        )
    }
}
