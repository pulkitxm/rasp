/*! Ported from `compiler/rustc_parse/src/parser/ty.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use thin_vec::{ThinVec, thin_vec};

use super::function::{FnParseMode, FrontMatterParsingMode};
use super::{Parser, PathStyle, SeqSep, Trailing};
use crate::syntax::ast::token::{self, IdentKind, Token, TokenKind};
use crate::syntax::ast::{
    BoundAsyncness, BoundConstness, BoundPolarity, FnHeader, FnPtrTy, FnRetTy, GenericBound,
    GenericBounds, GenericParam, Lifetime, MacCall, MutTy, Mutability, Parens, Path, Pinnedness,
    PolyTraitRef, PreciseCapturingArg, TraitBoundModifiers, TraitObjectSyntax, Ty, TyKind,
    UnsafeBinderTy,
};
use crate::syntax::session::{Diag, Edition, PResult, current_edition};
use crate::syntax::span::{Span, Symbol, kw, sym};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AllowPlus {
    Yes,
    No,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RecoverQPath {
    Yes,
    No,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RecoverReturnSign {
    Yes,
    OnlyFatArrow,
    No,
}

impl RecoverReturnSign {
    fn can_recover(self, token: TokenKind) -> bool {
        match self {
            Self::Yes => matches!(token, token::FatArrow | token::Colon),
            Self::OnlyFatArrow => token == token::FatArrow,
            Self::No => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AllowCVariadic {
    Yes,
    No,
}

fn can_begin_dyn_bound_in_rust_2015(token: &Token) -> bool {
    if token.is_path_start() {
        return !matches!(token.kind, token::PathSep | token::Lt | token::Shl);
    }
    matches!(token.kind, token::OpenParen | token::Question)
        || token.is_lifetime()
        || token.is_keyword(kw::For)
}

impl Parser {
    pub(crate) fn parse_ty(&mut self) -> PResult<Box<Ty>> {
        self.parse_ty_common(
            AllowPlus::Yes,
            AllowCVariadic::No,
            RecoverQPath::Yes,
            RecoverReturnSign::Yes,
        )
    }

    pub(super) fn parse_ty_for_param(&mut self) -> PResult<Box<Ty>> {
        self.parse_ty_common(
            AllowPlus::Yes,
            AllowCVariadic::Yes,
            RecoverQPath::Yes,
            RecoverReturnSign::Yes,
        )
    }

    pub(super) fn parse_ty_no_plus(&mut self) -> PResult<Box<Ty>> {
        self.parse_ty_common(
            AllowPlus::No,
            AllowCVariadic::No,
            RecoverQPath::Yes,
            RecoverReturnSign::Yes,
        )
    }

    pub(super) fn parse_ty_for_where_clause(&mut self) -> PResult<Box<Ty>> {
        self.parse_ty_common(
            AllowPlus::Yes,
            AllowCVariadic::No,
            RecoverQPath::Yes,
            RecoverReturnSign::OnlyFatArrow,
        )
    }

    pub(super) fn parse_ret_ty(
        &mut self,
        allow_plus: AllowPlus,
        recover_qpath: RecoverQPath,
        recover_return_sign: RecoverReturnSign,
    ) -> PResult<FnRetTy> {
        if self.eat(token::RArrow) {
            let ty = self.parse_ty_common(
                allow_plus,
                AllowCVariadic::No,
                recover_qpath,
                recover_return_sign,
            )?;
            Ok(FnRetTy::Ty(ty))
        } else if recover_return_sign.can_recover(self.token.kind) {
            self.expected("`->`")
        } else {
            Ok(FnRetTy::Default(self.prev_token.span.shrink_to_hi()))
        }
    }

    fn parse_ty_common(
        &mut self,
        allow_plus: AllowPlus,
        allow_c_variadic: AllowCVariadic,
        recover_qpath: RecoverQPath,
        recover_return_sign: RecoverReturnSign,
    ) -> PResult<Box<Ty>> {
        self.descend()?;
        let lo = self.token.span;
        let mut impl_dyn_multi = false;
        let kind = if self.check(token::OpenParen) {
            self.parse_paren_start_ty(lo, allow_plus)?
        } else if self.eat(token::Bang) {
            TyKind::Never
        } else if self.eat(token::Star) {
            self.parse_ty_ptr()?
        } else if self.eat(token::OpenBracket) {
            self.parse_array_or_slice_ty()?
        } else if self.check(token::And) || self.check(token::AndAnd) {
            self.expect_and()?;
            self.parse_borrowed_pointee()?
        } else if self.is_builtin() {
            self.parse_builtin_ty()?
        } else if self.eat_keyword(kw::Underscore) {
            TyKind::Infer
        } else if self.check_fn_front_matter(false) {
            self.parse_ty_fn_ptr(ThinVec::new(), recover_return_sign)?
        } else if self.check_keyword(kw::For) {
            let (bound_vars, _) = self.parse_higher_ranked_binder()?;
            if self.check_fn_front_matter(false) {
                self.parse_ty_fn_ptr(bound_vars, recover_return_sign)?
            } else if self.can_begin_dyn_ty() {
                return self.expected("a trait after `for<...>`");
            } else {
                let path = self.parse_path(PathStyle::Type)?;
                let parse_plus = allow_plus == AllowPlus::Yes && self.check_plus();
                self.finish_parsing_bare_trait_object_ty(
                    bound_vars,
                    path,
                    lo,
                    parse_plus,
                    Parens::No,
                )?
            }
        } else if self.eat_keyword(kw::Impl) {
            self.parse_impl_ty(&mut impl_dyn_multi)?
        } else if self.can_begin_dyn_ty() {
            self.parse_dyn_ty(&mut impl_dyn_multi)?
        } else if self.eat_lt() {
            let (qself, path) = self.parse_qpath(PathStyle::Type)?;
            TyKind::Path(Some(qself), path)
        } else if self.token.is_path_start() {
            self.parse_path_start_ty(lo, allow_plus)?
        } else if self.can_begin_bound() {
            self.parse_bare_trait_object_ty(allow_plus)?
        } else if allow_c_variadic == AllowCVariadic::Yes && self.eat(token::DotDotDot) {
            TyKind::CVarArgs
        } else if self.check_keyword(kw::Unsafe)
            && self.look_ahead(1, |token| token.kind == token::Lt)
        {
            self.parse_unsafe_binder_ty()?
        } else {
            return self.expected("type");
        };

        let span = lo.to(self.prev_token.span);
        let is_ambiguous_plus = match allow_plus {
            AllowPlus::Yes => self.check_plus(),
            AllowPlus::No => impl_dyn_multi,
        };
        if is_ambiguous_plus {
            return Err(Diag::new(span, "ambiguous `+` in a type"));
        }
        if self.check(token::Question)
            || (recover_qpath == RecoverQPath::Yes && self.check(token::PathSep))
        {
            return self.unexpected();
        }
        Ok(Self::mk_ty(span, kind))
    }

    fn parse_unsafe_binder_ty(&mut self) -> PResult<TyKind> {
        self.expect_keyword(kw::Unsafe)?;
        self.expect_lt()?;
        let generic_params = self.parse_generic_params()?;
        self.expect_gt()?;
        let inner_ty = self.parse_ty()?;
        Ok(TyKind::UnsafeBinder(Box::new(UnsafeBinderTy {
            generic_params,
            inner_ty,
        })))
    }

    fn parse_paren_start_ty(&mut self, lo: Span, allow_plus: AllowPlus) -> PResult<TyKind> {
        let mut trailing_plus = false;
        let open = self.token.span;
        let (mut tys, trailing) = self.parse_paren_comma_seq(|this| {
            let ty = this.parse_ty()?;
            trailing_plus = this.prev_token.kind == token::Plus;
            Ok(ty)
        })?;

        if tys.len() != 1 || trailing == Trailing::Yes {
            self.mark_single(open, tys.len());
            return Ok(TyKind::Tup(tys));
        }
        let Some(ty) = tys.pop() else {
            return Ok(TyKind::Tup(tys));
        };

        let maybe_bounds = allow_plus == AllowPlus::Yes && self.check_plus();
        match ty.kind {
            TyKind::Path(None, path) if maybe_bounds => self.finish_parsing_bare_trait_object_ty(
                ThinVec::new(),
                path,
                lo,
                true,
                Parens::Yes,
            ),
            TyKind::TraitObject(mut bounds, TraitObjectSyntax::None)
                if maybe_bounds && bounds.len() == 1 && !trailing_plus =>
            {
                self.eat_plus();
                bounds.append(&mut self.parse_generic_bounds()?);
                Ok(TyKind::TraitObject(bounds, TraitObjectSyntax::None))
            }
            _ => Ok(TyKind::Paren(ty)),
        }
    }

    fn parse_bare_trait_object_ty(&mut self, allow_plus: AllowPlus) -> PResult<TyKind> {
        if self.token.is_lifetime() && !self.look_ahead(1, Token::is_like_plus) {
            return self.expected("type");
        }
        Ok(TyKind::TraitObject(
            self.parse_generic_bounds_common(allow_plus)?,
            TraitObjectSyntax::None,
        ))
    }

    fn finish_parsing_bare_trait_object_ty(
        &mut self,
        generic_params: ThinVec<GenericParam>,
        path: Path,
        lo: Span,
        parse_plus: bool,
        parens: Parens,
    ) -> PResult<TyKind> {
        let mut bounds = thin_vec![GenericBound::Trait(PolyTraitRef::new(
            generic_params,
            path,
            TraitBoundModifiers::NONE,
            lo.to(self.prev_token.span),
            parens,
        ))];
        if parse_plus {
            self.eat_plus();
            bounds.append(&mut self.parse_generic_bounds()?);
        }
        Ok(TyKind::TraitObject(bounds, TraitObjectSyntax::None))
    }

    fn parse_ty_ptr(&mut self) -> PResult<TyKind> {
        let Some(mutbl) = self.parse_mut_or_const() else {
            return self.expected("`mut` or `const`");
        };
        let ty = self.parse_ty_no_plus()?;
        Ok(TyKind::Ptr(MutTy { ty, mutbl }))
    }

    fn parse_array_or_slice_ty(&mut self) -> PResult<TyKind> {
        let elt_ty = self.parse_ty()?;
        if self.eat(token::Semi) {
            let length = self.parse_expr_anon_const()?;
            self.expect(token::CloseBracket)?;
            Ok(TyKind::Array(elt_ty, length))
        } else if self.eat(token::CloseBracket) {
            Ok(TyKind::Slice(elt_ty))
        } else {
            self.expected("`;` or `]`")
        }
    }

    fn parse_borrowed_pointee(&mut self) -> PResult<TyKind> {
        let lifetime = if self.check_lifetime() {
            Some(self.expect_lifetime()?)
        } else {
            None
        };
        let (pinned, mutbl) = self.parse_pin_and_mut();
        let ty = self.parse_ty_no_plus()?;
        Ok(match pinned {
            Pinnedness::Not => TyKind::Ref(lifetime, MutTy { ty, mutbl }),
            Pinnedness::Pinned => TyKind::PinnedRef(lifetime, MutTy { ty, mutbl }),
        })
    }

    pub(super) fn parse_pin_and_mut(&mut self) -> (Pinnedness, Mutability) {
        if self.token.is_keyword(kw::Pin) && self.look_ahead(1, Token::is_mutability) {
            self.bump();
            let mutbl = self.parse_mut_or_const().unwrap_or(Mutability::Not);
            (Pinnedness::Pinned, mutbl)
        } else {
            (Pinnedness::Not, self.parse_mutability())
        }
    }

    fn parse_builtin_ty(&mut self) -> PResult<TyKind> {
        self.parse_builtin(|this, _, ident| {
            if ident.name == sym::field_of {
                this.parse_ty_field_of().map(Some)
            } else {
                Ok(None)
            }
        })
    }

    fn parse_ty_field_of(&mut self) -> PResult<TyKind> {
        let container = self.parse_ty()?;
        self.expect(token::Comma)?;
        let fields = self.parse_floating_field_access()?;
        self.eat(token::Comma);
        match *fields {
            [field] => Ok(TyKind::FieldOf(container, None, field)),
            [variant, field] => Ok(TyKind::FieldOf(container, Some(variant), field)),
            _ => Err(Diag::new(
                self.token.span,
                "`field_of!` expects a field or a variant with a field",
            )),
        }
    }

    fn parse_ty_fn_ptr(
        &mut self,
        generic_params: ThinVec<GenericParam>,
        recover_return_sign: RecoverReturnSign,
    ) -> PResult<TyKind> {
        let span_start = self.token.span;
        let FnHeader { ext, safety, .. } =
            self.parse_fn_front_matter(FrontMatterParsingMode::FunctionPtrType)?;
        let mode = FnParseMode {
            req_name: |_, _| false,
            req_body: false,
        };
        let decl = self.parse_fn_decl(&mode, AllowPlus::No, recover_return_sign)?;
        let decl_span = span_start.to(self.prev_token.span);
        Ok(TyKind::FnPtr(Box::new(FnPtrTy {
            safety,
            ext,
            generic_params,
            decl,
            decl_span,
        })))
    }

    fn parse_impl_ty(&mut self, impl_dyn_multi: &mut bool) -> PResult<TyKind> {
        if self.token.is_lifetime() && self.look_ahead(1, Token::is_non_reserved_ident) {
            return Err(Diag::new(
                self.token.span,
                "expected `+` between lifetime and trait",
            ));
        }
        let bounds = self.parse_generic_bounds()?;
        *impl_dyn_multi = bounds.len() > 1 || self.prev_token.kind == token::Plus;
        Ok(TyKind::ImplTrait(bounds))
    }

    fn parse_use_bound(&mut self, lo: Span) -> PResult<GenericBound> {
        self.expect_lt()?;
        let (args, _) = self.parse_seq_to_before_tokens(
            &[token::Gt, token::Ge, token::Shr],
            SeqSep::trailing_allowed(token::Comma),
            |this| {
                if let Some((ident, _)) = this.token.ident()
                    && this.check_keyword(kw::SelfUpper)
                {
                    this.bump();
                    Ok(PreciseCapturingArg::Arg(Path::from_ident(ident)))
                } else if this.check_lifetime() {
                    Ok(PreciseCapturingArg::Lifetime(this.expect_lifetime()?))
                } else {
                    let ident = this.parse_ident()?;
                    Ok(PreciseCapturingArg::Arg(Path::from_ident(ident)))
                }
            },
        )?;
        self.expect_gt()?;
        Ok(GenericBound::Use(args, lo.to(self.prev_token.span)))
    }

    fn can_begin_dyn_ty(&self) -> bool {
        self.token.is_keyword(kw::Dyn)
            && (current_edition() >= Edition::Edition2018
                || self.look_ahead(1, can_begin_dyn_bound_in_rust_2015))
    }

    fn parse_dyn_ty(&mut self, impl_dyn_multi: &mut bool) -> PResult<TyKind> {
        self.bump();
        let bounds = self.parse_generic_bounds()?;
        *impl_dyn_multi = bounds.len() > 1 || self.prev_token.kind == token::Plus;
        Ok(TyKind::TraitObject(bounds, TraitObjectSyntax::Dyn))
    }

    fn parse_path_start_ty(&mut self, lo: Span, allow_plus: AllowPlus) -> PResult<TyKind> {
        let path = self.parse_path(PathStyle::Type)?;
        if self.eat(token::Bang) {
            let args = self.parse_delim_args()?;
            Ok(TyKind::MacCall(Box::new(MacCall { path, args })))
        } else if allow_plus == AllowPlus::Yes && self.check_plus() {
            self.finish_parsing_bare_trait_object_ty(ThinVec::new(), path, lo, true, Parens::No)
        } else {
            Ok(TyKind::Path(None, path))
        }
    }

    pub(super) fn parse_generic_bounds(&mut self) -> PResult<GenericBounds> {
        self.parse_generic_bounds_common(AllowPlus::Yes)
    }

    fn parse_generic_bounds_common(&mut self, allow_plus: AllowPlus) -> PResult<GenericBounds> {
        let mut bounds = ThinVec::new();
        while self.can_begin_bound()
            || self.token.can_begin_type()
            || (self.token.is_reserved_ident() && !self.token.is_keyword(kw::Where))
        {
            if self.can_begin_dyn_ty() {
                return Err(Diag::new(
                    self.token.span,
                    "`dyn` is not allowed in a list of bounds",
                ));
            }
            bounds.push(self.parse_generic_bound()?);
            if allow_plus == AllowPlus::No || !self.eat_plus() {
                break;
            }
        }
        self.mark_trailing_plus();
        Ok(bounds)
    }

    fn can_begin_bound(&self) -> bool {
        self.token.is_path_start()
            || self.check_lifetime()
            || matches!(
                self.token.kind,
                token::Bang | token::Question | token::Tilde | token::OpenParen
            )
            || self.is_keyword_ahead(0, &[kw::For, kw::Const, kw::Async, kw::Use])
            || self.can_begin_maybe_const_bound()
    }

    fn can_begin_maybe_const_bound(&self) -> bool {
        self.check(token::OpenBracket)
            && self.is_keyword_ahead(1, &[kw::Const])
            && self.look_ahead(2, |token| token.kind == token::CloseBracket)
    }

    fn parse_generic_bound(&mut self) -> PResult<GenericBound> {
        let lo = self.token.span;
        if self.eat(token::OpenParen) {
            return self.parse_trait_bound(lo, Parens::Yes);
        }
        if self.check_lifetime() {
            Ok(GenericBound::Outlives(self.expect_lifetime()?))
        } else if self.eat_keyword(kw::Use) {
            self.parse_use_bound(lo)
        } else {
            self.parse_trait_bound(lo, Parens::No)
        }
    }

    fn parse_trait_bound_modifiers(&mut self) -> PResult<TraitBoundModifiers> {
        let constness = self.parse_bound_constness()?;
        let asyncness = if current_edition() >= Edition::Edition2018 && self.eat_keyword(kw::Async)
        {
            BoundAsyncness::Async(self.prev_token.span)
        } else if self.is_kw_followed_by_ident(kw::Async) {
            return Err(Diag::new(
                self.token.span,
                "`async` trait bounds are not allowed in Rust 2015",
            ));
        } else {
            BoundAsyncness::Normal
        };
        let polarity = if self.eat(token::Question) {
            BoundPolarity::Maybe(self.prev_token.span)
        } else if self.eat(token::Bang) {
            BoundPolarity::Negative(self.prev_token.span)
        } else {
            BoundPolarity::Positive
        };
        if polarity != BoundPolarity::Positive
            && (constness != BoundConstness::Never || asyncness != BoundAsyncness::Normal)
        {
            return Err(Diag::new(
                self.prev_token.span,
                "a trait bound polarity cannot follow `const` or `async`",
            ));
        }
        Ok(TraitBoundModifiers {
            constness,
            asyncness,
            polarity,
        })
    }

    fn parse_bound_constness(&mut self) -> PResult<BoundConstness> {
        if self.eat(token::Tilde) {
            let tilde = self.prev_token.span;
            self.expect_keyword(kw::Const)?;
            Ok(BoundConstness::Maybe(tilde.to(self.prev_token.span)))
        } else if self.can_begin_maybe_const_bound() {
            let start = self.token.span;
            self.bump();
            self.bump();
            self.bump();
            Ok(BoundConstness::Maybe(start.to(self.prev_token.span)))
        } else if self.eat_keyword(kw::Const) {
            Ok(BoundConstness::Always(self.prev_token.span))
        } else {
            Ok(BoundConstness::Never)
        }
    }

    fn parse_trait_bound(&mut self, lo: Span, parens: Parens) -> PResult<GenericBound> {
        let (bound_vars, binder_span) = self.parse_higher_ranked_binder()?;
        let modifiers = self.parse_trait_bound_modifiers()?;
        if let Some(binder_span) = binder_span
            && modifiers.polarity != BoundPolarity::Positive
        {
            return Err(Diag::new(
                binder_span,
                "`for<...>` cannot be combined with a trait bound polarity",
            ));
        }
        let path = self.parse_path(PathStyle::Type)?;
        if matches!(parens, Parens::Yes) {
            self.expect(token::CloseParen)?;
        }
        Ok(GenericBound::Trait(PolyTraitRef::new(
            bound_vars,
            path,
            modifiers,
            lo.to(self.prev_token.span),
            parens,
        )))
    }

    pub(super) fn parse_higher_ranked_binder(
        &mut self,
    ) -> PResult<(ThinVec<GenericParam>, Option<Span>)> {
        if self.eat_keyword(kw::For) {
            let lo = self.token.span;
            self.expect_lt()?;
            let params = self.parse_generic_params()?;
            self.expect_gt()?;
            Ok((params, Some(lo.to(self.prev_token.span))))
        } else {
            Ok((ThinVec::new(), None))
        }
    }

    pub(super) fn check_lifetime(&self) -> bool {
        self.token.is_lifetime()
    }

    pub(super) fn expect_lifetime(&mut self) -> PResult<Lifetime> {
        let Some((ident, kind)) = self.token.lifetime() else {
            return self.expected("lifetime");
        };
        let is_keyword = kind == IdentKind::Normal
            && ident.as_str().strip_prefix('\'').is_some_and(|name| {
                let name = Symbol::intern(name);
                name.is_reserved() && ![kw::Underscore, kw::Static].contains(&name)
            });
        if is_keyword {
            return Err(Diag::new(ident.span, "lifetimes cannot use keyword names"));
        }
        self.bump();
        Ok(Lifetime { ident })
    }

    #[expect(
        clippy::unnecessary_box_returns,
        reason = "the syntax tree keeps its nodes in boxes"
    )]
    pub(super) fn mk_ty(span: Span, kind: TyKind) -> Box<Ty> {
        Box::new(Ty { kind, span })
    }
}
