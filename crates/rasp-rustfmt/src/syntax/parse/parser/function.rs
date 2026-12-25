/*! Ported from `compiler/rustc_parse/src/parser/function.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use crate::count::Count;
use thin_vec::ThinVec;

use super::Parser;
use super::ty::{AllowPlus, RecoverQPath, RecoverReturnSign};
use crate::syntax::ast::token::{self, Token};
use crate::syntax::ast::tokenstream::TokenTree;
use crate::syntax::ast::{
    AttrVec, Const, CoroutineKind, Defaultness, Fn, FnDecl, FnHeader, FnSig, Mutability, Param,
    PatKind, SelfKind,
};
use crate::syntax::session::{Diag, Edition, PResult, current_edition};
use crate::syntax::span::{Span, Symbol, kw, respan};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum IsDotDotDot {
    Yes,
    No,
}

#[derive(Clone, Copy)]
pub(super) struct FnParseMode {
    pub(super) req_name: fn(Edition, IsDotDotDot) -> bool,
    pub(super) req_body: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FrontMatterParsingMode {
    Function,
    FunctionPtrType,
}

impl Parser {
    pub(super) fn parse_fn(
        &mut self,
        attrs: &mut AttrVec,
        fn_parse_mode: FnParseMode,
        sig_lo: Span,
        defaultness: Defaultness,
    ) -> PResult<Fn> {
        let header = self.parse_fn_front_matter(FrontMatterParsingMode::Function)?;
        let ident = self.parse_ident()?;
        let mut generics = self.parse_generics()?;
        let decl = self.parse_fn_decl(&fn_parse_mode, AllowPlus::Yes, RecoverReturnSign::Yes)?;
        let contract = self.parse_contract()?;
        generics.where_clause = self.parse_where_clause()?;

        let mut sig_hi = self.prev_token.span;
        let body = if self.eat(token::Semi) {
            sig_hi = self.prev_token.span;
            None
        } else if self.check(token::OpenBrace) {
            let (inner_attrs, body) = self.parse_inner_attrs_and_block()?;
            attrs.extend(inner_attrs);
            Some(body)
        } else if fn_parse_mode.req_body {
            return self.expected("`{`");
        } else {
            return self.expected("`;` or `{`");
        };
        Ok(Fn {
            defaultness,
            ident,
            generics,
            sig: FnSig {
                header,
                decl,
                span: sig_lo.to(sig_hi),
            },
            contract,
            body,
        })
    }

    pub(super) fn check_fn_front_matter(&self, check_pub: bool) -> bool {
        const QUALIFIERS: &[Symbol] = &[
            kw::Gen,
            kw::Const,
            kw::Async,
            kw::Unsafe,
            kw::Safe,
            kw::Extern,
        ];
        let is_qualifier = |token: &Token| {
            QUALIFIERS.iter().any(|keyword| token.is_keyword(*keyword))
                || check_pub && token.is_keyword(kw::Pub)
        };
        let is_followed_by_fn_or_qualifier = || {
            self.look_ahead(1, |token| {
                token.is_keyword(kw::Fn)
                    || is_qualifier(token)
                        && token.is_reserved_ident()
                        && !self.is_unsafe_foreign_mod()
                        && !self.is_async_gen_block()
                        && !self.is_keyword_ahead(2, &[kw::Auto, kw::Trait, kw::Impl])
            })
        };
        let is_extern_abi_fn = || {
            self.look_ahead(1, Token::can_begin_string_literal)
                && self.tree_look_ahead(
                    2,
                    |tree| matches!(tree, TokenTree::Token(token, _) if token.is_keyword(kw::Fn)),
                ) == Some(true)
        };
        self.check_keyword(kw::Fn)
            || is_qualifier(&self.token) && is_followed_by_fn_or_qualifier()
            || self.check_keyword(kw::Extern) && is_extern_abi_fn()
    }

    pub(super) fn parse_fn_front_matter(
        &mut self,
        parsing_mode: FrontMatterParsingMode,
    ) -> PResult<FnHeader> {
        let is_pointer = parsing_mode == FrontMatterParsingMode::FunctionPtrType;
        let constness = self.parse_constness();
        if is_pointer && let Const::Yes(span) = constness {
            return Err(Diag::new(span, "an `fn` pointer type cannot be `const`"));
        }
        let coroutine_marker = self.parse_coroutine_marker();
        if let Some(marker) = coroutine_marker
            && marker.kind == CoroutineKind::Async
        {
            if is_pointer {
                return Err(Diag::new(
                    marker.span,
                    "an `fn` pointer type cannot be `async`",
                ));
            }
            if current_edition() == Edition::Edition2015 {
                return Err(Diag::new(
                    marker.span,
                    "`async fn` is not permitted in Rust 2015",
                ));
            }
        }
        let safety = self.parse_safety();
        let ext = self.parse_extern()?;
        self.expect_keyword(kw::Fn)?;
        Ok(FnHeader {
            constness,
            coroutine_marker,
            safety,
            ext,
        })
    }

    pub(super) fn parse_fn_decl(
        &mut self,
        fn_parse_mode: &FnParseMode,
        ret_allow_plus: AllowPlus,
        recover_return_sign: RecoverReturnSign,
    ) -> PResult<Box<FnDecl>> {
        Ok(Box::new(FnDecl {
            inputs: self.parse_fn_params(fn_parse_mode)?,
            output: self.parse_ret_ty(ret_allow_plus, RecoverQPath::Yes, recover_return_sign)?,
        }))
    }

    fn parse_fn_params(&mut self, fn_parse_mode: &FnParseMode) -> PResult<ThinVec<Param>> {
        let mut first_param = true;
        let (params, _) = self.parse_paren_comma_seq(|this| {
            let param = this.parse_param_general(fn_parse_mode, first_param)?;
            first_param = false;
            Ok(param)
        })?;
        Ok(params)
    }

    pub(super) fn parse_param_general(
        &mut self,
        fn_parse_mode: &FnParseMode,
        first_param: bool,
    ) -> PResult<Param> {
        let lo = self.token.span;
        let attrs = self.parse_outer_attributes()?;
        if let Some(mut param) = self.parse_self_param()? {
            if !first_param {
                return Err(Diag::new(
                    param.pat.span,
                    "unexpected `self` parameter in function",
                ));
            }
            param.attrs = attrs;
            return Ok(param);
        }

        let is_dot_dot_dot = if self.check(token::DotDotDot) {
            IsDotDotDot::Yes
        } else {
            IsDotDotDot::No
        };
        let is_name_required = is_dot_dot_dot == IsDotDotDot::No
            && (fn_parse_mode.req_name)(current_edition(), is_dot_dot_dot);
        let (pat, ty) = if is_name_required || self.is_named_param() {
            let (pat, colon) = self.parse_pat_before_ty()?;
            if !colon {
                return self.expected("`:`");
            }
            (pat, self.parse_ty_for_param()?)
        } else {
            let ty = self.parse_ty_for_param()?;
            if !self.check(token::Comma) && !self.check(token::CloseParen) {
                return self.expected("`,` or `)`");
            }
            (Box::new(Self::mk_pat(ty.span, PatKind::Missing)), ty)
        };
        Ok(Param {
            attrs,
            ty,
            pat,
            span: lo.to(self.prev_token.span),
        })
    }

    fn parse_self_param(&mut self) -> PResult<Option<Param>> {
        let lo = self.token.span;
        let (eself, ident) = if self.check(token::And) {
            let has_lifetime = self.look_ahead(1, Token::is_lifetime);
            let start = usize::from(has_lifetime).plus(1);
            let is_pin = self.is_keyword_ahead(start, &[kw::Pin]);
            let is_mut = |dist| self.is_keyword_ahead(dist, &[kw::Mut]);
            let (is_pinned, mutability, modifiers) = if self.is_isolated_self(start) {
                (false, Mutability::Not, 0)
            } else if is_mut(start) && self.is_isolated_self(start.plus(1)) {
                (false, Mutability::Mut, 1)
            } else if !is_pin || !self.is_isolated_self(start.plus(2)) {
                return Ok(None);
            } else if self.is_keyword_ahead(start.plus(1), &[kw::Const]) {
                (true, Mutability::Not, 2)
            } else if is_mut(start.plus(1)) {
                (true, Mutability::Mut, 2)
            } else {
                return Ok(None);
            };
            self.bump();
            let lifetime = if has_lifetime {
                Some(self.expect_lifetime()?)
            } else {
                None
            };
            for _ in 0..modifiers {
                self.bump();
            }
            let ident = self.parse_path_segment_ident()?;
            if self.eat(token::Colon) && !self.check(token::Comma) && !self.check(token::CloseParen)
            {
                return Err(Diag::new(
                    ident.span,
                    "a `self` parameter with a type cannot start with `&`",
                ));
            }
            let eself = if is_pinned {
                SelfKind::Pinned(lifetime, mutability)
            } else {
                SelfKind::Region(lifetime, mutability)
            };
            (eself, ident)
        } else if self.check(token::Star)
            && (self.is_isolated_self(1)
                || self.look_ahead(1, Token::is_mutability) && self.is_isolated_self(2))
        {
            return Err(Diag::new(lo, "cannot pass `self` by raw pointer"));
        } else if self.is_isolated_self(0)
            || self.check_keyword(kw::Mut) && self.is_isolated_self(1)
        {
            let mutability = self.parse_mutability();
            let ident = self.parse_path_segment_ident()?;
            let eself = if self.eat(token::Colon) {
                SelfKind::Explicit(self.parse_ty()?, mutability)
            } else {
                SelfKind::Value(mutability)
            };
            (eself, ident)
        } else {
            return Ok(None);
        };
        let eself = respan(lo.to(ident.span), eself);
        Ok(Some(Param::from_self(AttrVec::new(), eself, ident)))
    }

    fn is_isolated_self(&self, dist: usize) -> bool {
        self.is_keyword_ahead(dist, &[kw::SelfLower])
            && self.look_ahead(dist.plus(1), |token| token.kind != token::PathSep)
    }

    fn is_named_param(&self) -> bool {
        let is_prefixed =
            matches!(self.token.kind, token::And | token::AndAnd) || self.token.is_keyword(kw::Mut);
        let offset = usize::from(is_prefixed);
        self.look_ahead(offset, Token::is_ident)
            && self.look_ahead(offset.plus(1), |token| token.kind == token::Colon)
    }
}
