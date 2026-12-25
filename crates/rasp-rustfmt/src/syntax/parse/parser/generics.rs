/*! Ported from `compiler/rustc_parse/src/parser/generics.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use crate::count::Count;
use thin_vec::ThinVec;

use crate::syntax::ast::token;
use crate::syntax::ast::{
    AttrVec, Block, Expr, FnContract, GenericBound, GenericBounds, GenericParam, GenericParamKind,
    Generics, Stmt, StmtKind, WhereBoundPredicate, WhereClause, WherePredicate, WherePredicateKind,
    WhereRegionPredicate,
};
use crate::syntax::parse::parser::Parser;
use crate::syntax::session::{Diag, PResult};
use crate::syntax::span::kw;

impl Parser {
    fn parse_lt_param_bounds(&mut self) -> PResult<GenericBounds> {
        let mut lifetimes = ThinVec::new();
        while self.check_lifetime() {
            lifetimes.push(GenericBound::Outlives(self.expect_lifetime()?));
            if !self.eat_plus() {
                break;
            }
        }
        self.mark_trailing_plus();
        Ok(lifetimes)
    }

    fn parse_lt_param(&mut self, attrs: AttrVec) -> PResult<GenericParam> {
        let ident = self.expect_lifetime()?.ident;
        let mut colon_span = None;
        let mut bounds = ThinVec::new();
        if self.eat(token::Colon) {
            colon_span = Some(self.prev_token.span);
            bounds = self.parse_lt_param_bounds()?;
        }
        Ok(GenericParam {
            ident,
            attrs,
            bounds,
            kind: GenericParamKind::Lifetime,
            colon_span,
        })
    }

    fn parse_ty_param(&mut self, attrs: AttrVec) -> PResult<GenericParam> {
        let ident = self.parse_ident()?;
        let mut colon_span = None;
        let mut bounds = ThinVec::new();
        if self.eat(token::Colon) {
            colon_span = Some(self.prev_token.span);
            bounds = self.parse_generic_bounds()?;
        }
        let default = if self.eat(token::Eq) {
            Some(self.parse_ty()?)
        } else {
            None
        };
        Ok(GenericParam {
            ident,
            attrs,
            bounds,
            kind: GenericParamKind::Type { default },
            colon_span,
        })
    }

    fn parse_const_param(&mut self, attrs: AttrVec) -> PResult<GenericParam> {
        let const_span = self.token.span;
        self.expect_keyword(kw::Const)?;
        let ident = self.parse_ident()?;
        self.expect(token::Colon)?;
        let ty = self.parse_ty()?;
        let default = if self.eat(token::Eq) {
            Some(self.parse_const_arg()?)
        } else {
            None
        };
        let hi = default
            .as_ref()
            .map_or(ty.span, |default| default.value.span);
        Ok(GenericParam {
            ident,
            attrs,
            bounds: ThinVec::new(),
            kind: GenericParamKind::Const {
                ty,
                span: const_span.to(hi),
                default,
            },
            colon_span: None,
        })
    }

    pub(super) fn parse_generic_params(&mut self) -> PResult<ThinVec<GenericParam>> {
        let mut params = ThinVec::new();
        loop {
            let attrs = self.parse_outer_attributes()?;
            let param = if self.check_lifetime() {
                self.parse_lt_param(attrs)?
            } else if self.check_keyword(kw::Const) {
                self.parse_const_param(attrs)?
            } else if self.token.is_ident() {
                self.parse_ty_param(attrs)?
            } else if attrs.is_empty() {
                return Ok(params);
            } else {
                return self.expected("generic parameter");
            };
            params.push(param);
            if !self.eat(token::Comma) {
                return Ok(params);
            }
        }
    }

    pub(super) fn parse_generics(&mut self) -> PResult<Generics> {
        let lo = self.token.span;
        let (params, span) = if self.eat_lt() {
            let params = self.parse_generic_params()?;
            self.expect_gt()?;
            (params, lo.to(self.prev_token.span))
        } else {
            (ThinVec::new(), self.prev_token.span.shrink_to_hi())
        };
        Ok(Generics {
            params,
            where_clause: WhereClause {
                has_where_token: false,
                predicates: ThinVec::new(),
                span: self.prev_token.span.shrink_to_hi(),
            },
            span,
        })
    }

    pub(super) fn parse_contract(&mut self) -> PResult<Option<Box<FnContract>>> {
        let (declarations, requires) = self.parse_contract_requires()?;
        let ensures = if self.eat_keyword(kw::ContractEnsures) {
            Some(self.parse_expr()?)
        } else {
            None
        };
        if requires.is_none() && ensures.is_none() {
            return Ok(None);
        }
        Ok(Some(Box::new(FnContract {
            declarations,
            requires,
            ensures,
        })))
    }

    fn parse_contract_requires(&mut self) -> PResult<(ThinVec<Stmt>, Option<Box<Expr>>)> {
        if !self.eat_keyword(kw::ContractRequires) {
            return Ok((ThinVec::new(), None));
        }
        let Block {
            mut stmts, span, ..
        } = *self.parse_block()?;
        let precondition = match stmts.pop().map(|stmt| stmt.kind) {
            Some(StmtKind::Expr(expr)) => expr,
            _ => Self::mk_unit_expr(span),
        };
        let requires = Self::mk_closure_expr(precondition.span, precondition);
        Ok((stmts, Some(requires)))
    }

    pub(super) fn parse_where_clause(&mut self) -> PResult<WhereClause> {
        if !self.eat_keyword(kw::Where) {
            return Ok(WhereClause {
                has_where_token: false,
                predicates: ThinVec::new(),
                span: self.prev_token.span.shrink_to_hi(),
            });
        }
        let lo = self.prev_token.span;
        if self.choose_generics_over_qpath(0) {
            return Err(Diag::new(
                self.token.span,
                "generic parameters on `where` clauses are reserved for future use",
            ));
        }
        let mut predicates = ThinVec::new();
        while let Some(predicate) = self.parse_where_predicate()? {
            predicates.push(predicate);
            let ate_comma = self.eat(token::Comma);
            if self.check_keyword(kw::Where) {
                return Err(Diag::new(
                    self.token.span,
                    "cannot define duplicate `where` clauses on an item",
                ));
            }
            if !ate_comma {
                break;
            }
        }
        Ok(WhereClause {
            has_where_token: true,
            predicates,
            span: lo.to(self.prev_token.span),
        })
    }

    fn parse_where_predicate(&mut self) -> PResult<Option<WherePredicate>> {
        let attrs = self.parse_outer_attributes()?;
        let lo = self.token.span;
        let kind = if self.check_lifetime() && self.look_ahead(1, |token| !token.is_like_plus()) {
            let lifetime = self.expect_lifetime()?;
            self.expect(token::Colon)?;
            let bounds = self.parse_lt_param_bounds()?;
            WherePredicateKind::RegionPredicate(WhereRegionPredicate { lifetime, bounds })
        } else if self.token.can_begin_type() {
            WherePredicateKind::BoundPredicate(self.parse_ty_where_predicate_kind()?)
        } else if attrs.is_empty() {
            return Ok(None);
        } else {
            return self.expected("where predicate");
        };
        Ok(Some(WherePredicate {
            attrs,
            kind,
            span: lo.to(self.prev_token.span),
        }))
    }

    pub(super) fn parse_ty_where_predicate_kind(&mut self) -> PResult<WhereBoundPredicate> {
        let (bound_generic_params, _) = self.parse_higher_ranked_binder()?;
        let bounded_ty = self.parse_ty_for_where_clause()?;
        self.expect(token::Colon)?;
        let bounds = self.parse_generic_bounds()?;
        Ok(WhereBoundPredicate {
            bound_generic_params,
            bounded_ty,
            bounds,
        })
    }

    pub(super) fn choose_generics_over_qpath(&self, start: usize) -> bool {
        self.look_ahead(start, |token| token.kind == token::Lt)
            && (self.look_ahead(start.plus(1), |token| {
                matches!(token.kind, token::Pound | token::Gt)
            }) || self.look_ahead(start.plus(1), |token| {
                token.is_lifetime() || token.is_ident()
            }) && self.look_ahead(start.plus(2), |token| {
                matches!(
                    token.kind,
                    token::Gt | token::Comma | token::Colon | token::Eq | token::Question
                )
            }) || self.is_keyword_ahead(start.plus(1), &[kw::Const]))
    }
}
