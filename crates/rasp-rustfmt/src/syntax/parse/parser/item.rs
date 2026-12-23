/*! Ported from `compiler/rustc_parse/src/parser/item.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use crate::count::Count;
use std::mem;

use thin_vec::ThinVec;

use super::function::{FnParseMode, IsDotDotDot};
use super::{AllowConstBlockItems, FollowedByType, Parser, PathStyle};
use crate::syntax::ast::token::{self, Delimiter, Token, TokenKind};
use crate::syntax::ast::tokenstream::{DelimSpan, Spacing, TokenStream, TokenTree};
use crate::syntax::ast::{
    AnonConst, AssocItem, AssocItemKind, AttrVec, Block, Const, ConstBlockItem, ConstItem, Crate,
    Defaultness, Delegation, DelegationMac, DelegationSuffixes, DelimArgs, EnumDef, FieldDef,
    FieldDefExtras, ForeignItem, ForeignMod, Generics, Impl, ImplPolarity, IsAuto, Item, ItemKind,
    MacCall, MacroDef, ModKind, ModSpans, MutRestriction, Path, PathSegment, RestrictionKind,
    Safety, StaticItem, Trait, TraitAlias, TraitImplHeader, TraitRef, TyAlias, TyKind, UseTree,
    UseTreeAndId, UseTreeKind, Variant, VariantData, Visibility, VisibilityKind,
};
use crate::syntax::session::{Diag, Edition, PResult, current_edition};
use crate::syntax::span::{Ident, Span, Symbol, kw};

enum ReuseKind {
    Path,
    Impl,
}

impl Parser {
    pub(crate) fn parse_crate_mod(&mut self) -> PResult<Crate> {
        let (attrs, items, spans) = self.parse_mod(token::Eof)?;
        Ok(Crate {
            attrs,
            items,
            spans,
        })
    }

    fn parse_item_mod(&mut self, attrs: &mut AttrVec) -> PResult<ItemKind> {
        let safety = self.parse_safety();
        self.expect_keyword(kw::Mod)?;
        let ident = self.parse_ident()?;
        let mod_kind = if self.eat(token::Semi) {
            ModKind::Unloaded
        } else {
            self.expect(token::OpenBrace)?;
            let (inner_attrs, items, spans) = self.parse_mod(token::CloseBrace)?;
            attrs.extend(inner_attrs);
            ModKind::Loaded(items, spans)
        };
        Ok(ItemKind::Mod(safety, ident, mod_kind))
    }

    pub(crate) fn parse_mod(
        &mut self,
        terminator: TokenKind,
    ) -> PResult<(AttrVec, ThinVec<Box<Item>>, ModSpans)> {
        let lo = self.token.span;
        let attrs = self.parse_inner_attributes()?;
        let inject_use_span = self.token.span.shrink_to_lo();
        let mut items = ThinVec::new();
        while let Some(item) = self.parse_item(AllowConstBlockItems::Yes)? {
            items.push(item);
        }
        if !self.eat(terminator) {
            return self.expected("item");
        }
        let spans = ModSpans {
            inner_span: lo.to(self.prev_token.span),
            inject_use_span,
        };
        Ok((attrs, items, spans))
    }

    pub(crate) fn parse_item(
        &mut self,
        allow_const_block_items: AllowConstBlockItems,
    ) -> PResult<Option<Box<Item>>> {
        let fn_parse_mode = FnParseMode {
            req_name: |_, _| true,
            req_body: true,
        };
        let item = self.parse_item_(fn_parse_mode, allow_const_block_items)?;
        Ok(item.map(Box::new))
    }

    fn parse_item_(
        &mut self,
        fn_parse_mode: FnParseMode,
        allow_const_block_items: AllowConstBlockItems,
    ) -> PResult<Option<Item>> {
        let attrs = self.parse_outer_attributes()?;
        self.parse_item_common(attrs, true, false, fn_parse_mode, allow_const_block_items)
    }

    pub(super) fn parse_item_common(
        &mut self,
        mut attrs: AttrVec,
        mac_allowed: bool,
        attrs_allowed: bool,
        fn_parse_mode: FnParseMode,
        allow_const_block_items: AllowConstBlockItems,
    ) -> PResult<Option<Item>> {
        let lo = self.token.span;
        let vis = self.parse_visibility(FollowedByType::No)?;
        let mut defaultness = self.parse_defaultness();
        let kind = self.parse_item_kind(
            &mut attrs,
            mac_allowed,
            allow_const_block_items,
            &vis,
            &mut defaultness,
            fn_parse_mode,
        )?;
        if let Defaultness::Default(span) | Defaultness::Final(span) = defaultness {
            return Err(Diag::new(span, "this item cannot be `default` or `final`"));
        }
        let Some(kind) = kind else {
            if !matches!(vis.kind, VisibilityKind::Inherited) {
                return Err(Diag::new(vis.span, "visibility is not followed by an item"));
            }
            return match attrs.last() {
                Some(attr) if !attrs_allowed => {
                    Err(Diag::new(attr.span, "expected item after attributes"))
                }
                _ => Ok(None),
            };
        };
        Ok(Some(Item {
            attrs,
            span: lo.to(self.prev_token.span),
            vis,
            kind,
        }))
    }

    fn parse_item_kind(
        &mut self,
        attrs: &mut AttrVec,
        macros_allowed: bool,
        allow_const_block_items: AllowConstBlockItems,
        vis: &Visibility,
        defaultness: &mut Defaultness,
        fn_parse_mode: FnParseMode,
    ) -> PResult<Option<ItemKind>> {
        let check_pub = *defaultness == Defaultness::Implicit;
        let mut take_defaultness = || mem::replace(defaultness, Defaultness::Implicit);

        let kind = if !self.is_use_closure() && self.eat_keyword(kw::Use) {
            self.parse_use_item()?
        } else if self.check_fn_front_matter(check_pub)
            || !vis.kind.is_pub() && self.is_safe_coroutine_fn()
        {
            let item = self.parse_fn(attrs, fn_parse_mode, vis.span, take_defaultness())?;
            ItemKind::Fn(Box::new(item))
        } else if self.eat_keyword(kw::Extern) {
            if self.eat_keyword(kw::Crate) {
                self.parse_item_extern_crate()?
            } else {
                self.parse_item_foreign_mod(attrs, Safety::Default)?
            }
        } else if self.is_unsafe_foreign_mod() {
            let safety = self.parse_safety();
            self.expect_keyword(kw::Extern)?;
            self.parse_item_foreign_mod(attrs, safety)?
        } else if let Some(safety) = self.parse_global_static_front_matter() {
            self.parse_static_item(safety)?
        } else if self.check_trait_front_matter() {
            self.parse_item_trait(attrs)?
        } else if self.check_impl_frontmatter(0) {
            ItemKind::Impl(self.parse_item_impl(attrs, take_defaultness(), false)?)
        } else if allow_const_block_items != AllowConstBlockItems::No && self.check_inline_const(0)
        {
            self.parse_const_block_item()?
        } else if let Const::Yes(_) = self.parse_constness() {
            self.parse_const_item(take_defaultness())?
        } else if let Some(kind) = self.is_reuse_item() {
            self.parse_item_delegation(attrs, take_defaultness(), &kind)?
        } else if self.check_keyword(kw::Mod)
            || self.check_keyword(kw::Unsafe) && self.is_keyword_ahead(1, &[kw::Mod])
        {
            self.parse_item_mod(attrs)?
        } else if self.eat_keyword(kw::Type) {
            self.parse_type_alias(take_defaultness())?
        } else if self.eat_keyword(kw::Enum) {
            self.parse_item_enum()?
        } else if self.eat_keyword(kw::Struct) {
            self.parse_item_struct()?
        } else if self.is_kw_followed_by_ident(kw::Union) {
            self.bump();
            self.parse_item_union()?
        } else if self.eat_keyword(kw::Macro) {
            self.parse_item_decl_macro()?
        } else if self.is_macro_rules_item() {
            self.parse_item_macro_rules(vis)?
        } else if macros_allowed && self.token.is_path_start() {
            self.parse_item_macro(vis)?
        } else {
            return Ok(None);
        };
        Ok(Some(kind))
    }

    fn parse_use_item(&mut self) -> PResult<ItemKind> {
        let tree = self.parse_use_tree()?;
        self.expect(token::Semi)?;
        Ok(ItemKind::Use(tree))
    }

    pub(super) fn is_path_start_item(&self) -> bool {
        self.is_kw_followed_by_ident(kw::Union)
            || self.is_reuse_item().is_some()
            || self.check_trait_front_matter()
            || self.is_async_fn()
            || self.is_macro_rules_item()
    }

    fn is_reuse_item(&self) -> Option<ReuseKind> {
        if !self.token.is_keyword(kw::Reuse) {
            None
        } else if self.look_ahead(1, |token| {
            token.is_path_start() && token.kind != token::PathSep
        }) {
            Some(ReuseKind::Path)
        } else if self.check_impl_frontmatter(1) {
            Some(ReuseKind::Impl)
        } else {
            None
        }
    }

    fn parse_item_macro(&mut self, vis: &Visibility) -> PResult<ItemKind> {
        let path = self.parse_path(PathStyle::Mod)?;
        self.expect(token::Bang)?;
        let args = self.parse_item_macro_args(vis)?;
        Ok(ItemKind::MacCall(Box::new(MacCall { path, args })))
    }

    fn parse_item_macro_args(&mut self, vis: &Visibility) -> PResult<Box<DelimArgs>> {
        let args = self.parse_delim_args()?;
        if args.need_semicolon() {
            self.expect(token::Semi)?;
        }
        if !matches!(vis.kind, VisibilityKind::Inherited) {
            return Err(Diag::new(vis.span, "a macro cannot have a visibility"));
        }
        Ok(args)
    }

    fn is_async_fn(&self) -> bool {
        self.token.is_keyword(kw::Async) && self.is_keyword_ahead(1, &[kw::Fn])
    }

    fn is_safe_coroutine_fn(&self) -> bool {
        self.is_keyword_ahead(0, &[kw::Async, kw::Gen]) && self.is_keyword_ahead(1, &[kw::Safe])
    }

    fn parse_polarity(&mut self) -> ImplPolarity {
        if self.check(token::Bang) && self.look_ahead(1, Token::can_begin_type) {
            self.bump();
            ImplPolarity::Negative(self.prev_token.span)
        } else {
            ImplPolarity::Positive
        }
    }

    fn parse_item_impl(
        &mut self,
        attrs: &mut AttrVec,
        defaultness: Defaultness,
        is_reuse: bool,
    ) -> PResult<Impl> {
        let constness = self.parse_constness();
        let safety = self.parse_safety();
        self.expect_keyword(kw::Impl)?;
        let mut generics = if self.choose_generics_over_qpath(0) {
            self.parse_generics()?
        } else {
            Generics {
                span: self.prev_token.span.shrink_to_hi(),
                ..Generics::default()
            }
        };
        if current_edition() >= Edition::Edition2018 && self.token.is_keyword(kw::Async) {
            return Err(Diag::new(
                self.token.span,
                "`async` trait implementations are unsupported",
            ));
        }
        let polarity = self.parse_polarity();
        let ty_first = self.parse_ty()?;
        let has_for = self.eat_keyword(kw::For);
        let ty_second = if self.eat(token::DotDot) {
            Some(Self::mk_ty(self.prev_token.span, TyKind::Dummy))
        } else if has_for || self.token.can_begin_type() {
            Some(self.parse_ty()?)
        } else {
            None
        };
        generics.where_clause = self.parse_where_clause()?;
        let items = if is_reuse {
            ThinVec::new()
        } else {
            self.parse_item_list(attrs, Self::parse_impl_item)?
        };

        let (of_trait, self_ty) = if let Some(self_ty) = ty_second {
            if !has_for {
                return Err(Diag::new(
                    ty_first.span.between(self_ty.span),
                    "missing `for` in a trait impl",
                ));
            }
            let TyKind::Path(None, path) = ty_first.kind else {
                return Err(Diag::new(ty_first.span, "expected a trait, found type"));
            };
            let header = TraitImplHeader {
                defaultness,
                safety,
                polarity,
                trait_ref: TraitRef { path },
            };
            (Some(Box::new(header)), self_ty)
        } else {
            let modifier = match (safety, polarity, defaultness) {
                (Safety::Unsafe(span), _, _)
                | (_, ImplPolarity::Negative(span), _)
                | (_, _, Defaultness::Default(span)) => Some(span),
                _ => None,
            };
            if let Some(span) = modifier {
                return Err(Diag::new(
                    span,
                    "inherent impls cannot be unsafe, negative or default",
                ));
            }
            (None, ty_first)
        };
        Ok(Impl {
            generics,
            constness,
            of_trait,
            self_ty,
            items,
        })
    }

    fn parse_item_delegation(
        &mut self,
        attrs: &mut AttrVec,
        defaultness: Defaultness,
        kind: &ReuseKind,
    ) -> PResult<ItemKind> {
        let lo = self.token.span;
        self.expect_keyword(kw::Reuse)?;
        match kind {
            ReuseKind::Path => self.parse_path_like_delegation(),
            ReuseKind::Impl => self.parse_impl_delegation(lo, attrs, defaultness),
        }
    }

    fn parse_delegation_body(&mut self) -> PResult<Option<Box<Block>>> {
        if self.check(token::OpenBrace) {
            self.parse_block().map(Some)
        } else {
            self.expect(token::Semi)?;
            Ok(None)
        }
    }

    fn parse_impl_delegation(
        &mut self,
        lo: Span,
        attrs: &mut AttrVec,
        defaultness: Defaultness,
    ) -> PResult<ItemKind> {
        let mut item = self.parse_item_impl(attrs, defaultness, true)?;
        let Some(of_trait) = &item.of_trait else {
            return Err(Diag::new(
                lo.to(self.prev_token.span),
                "only trait impls can be reused",
            ));
        };
        let prefix = of_trait.trait_ref.path.clone();
        let body = self.parse_delegation_body()?;
        let span = lo.to(self.prev_token.span);
        item.items.push(Box::new(AssocItem {
            attrs: AttrVec::new(),
            span,
            vis: Visibility {
                kind: VisibilityKind::Inherited,
                span,
            },
            kind: AssocItemKind::DelegationMac(Box::new(DelegationMac {
                qself: None,
                prefix,
                suffixes: DelegationSuffixes::Glob(span),
                body,
            })),
        }));
        Ok(ItemKind::Impl(item))
    }

    fn parse_path_like_delegation(&mut self) -> PResult<ItemKind> {
        let (qself, path) = if self.eat_lt() {
            let (qself, path) = self.parse_qpath(PathStyle::Expr)?;
            (Some(qself), path)
        } else {
            (None, self.parse_path(PathStyle::Expr)?)
        };
        if !self.eat(token::PathSep) {
            let rename = self.parse_delegation_rename()?;
            let body = self.parse_delegation_body()?;
            return Ok(ItemKind::Delegation(Box::new(Delegation {
                qself,
                path,
                rename,
                body,
            })));
        }
        let suffixes = if self.eat(token::Star) {
            DelegationSuffixes::Glob(self.prev_token.span)
        } else {
            let (list, _) =
                self.parse_delim_comma_seq(token::OpenBrace, token::CloseBrace, |this| {
                    let ident = this.parse_path_segment_ident()?;
                    Ok((ident, this.parse_delegation_rename()?))
                })?;
            DelegationSuffixes::List(list)
        };
        let body = self.parse_delegation_body()?;
        Ok(ItemKind::DelegationMac(Box::new(DelegationMac {
            qself,
            prefix: path,
            suffixes,
            body,
        })))
    }

    fn parse_delegation_rename(&mut self) -> PResult<Option<Ident>> {
        if self.eat_keyword(kw::As) {
            self.parse_ident().map(Some)
        } else {
            Ok(None)
        }
    }

    fn parse_item_list<T>(
        &mut self,
        attrs: &mut AttrVec,
        parse_item: fn(&mut Self) -> PResult<Option<T>>,
    ) -> PResult<ThinVec<T>> {
        self.expect(token::OpenBrace)?;
        attrs.extend(self.parse_inner_attributes()?);
        let mut items = ThinVec::new();
        while !self.eat(token::CloseBrace) {
            match parse_item(self)? {
                Some(item) => items.push(item),
                None => return self.expected("item"),
            }
        }
        Ok(items)
    }

    fn parse_defaultness(&mut self) -> Defaultness {
        let is_default = self.check_keyword(kw::Default)
            && self.look_ahead(1, |token| {
                token
                    .non_raw_ident()
                    .is_some_and(|ident| ident.name != kw::As)
            });
        if is_default {
            self.bump();
            Defaultness::Default(self.prev_token.span)
        } else if self.eat_keyword(kw::Final) {
            Defaultness::Final(self.prev_token.span)
        } else {
            Defaultness::Implicit
        }
    }

    fn check_trait_front_matter(&self) -> bool {
        const SUFFIXES: &[&[Symbol]] = &[
            &[kw::Trait],
            &[kw::Auto, kw::Trait],
            &[kw::Unsafe, kw::Trait],
            &[kw::Unsafe, kw::Auto, kw::Trait],
            &[kw::Const, kw::Trait],
            &[kw::Const, kw::Auto, kw::Trait],
            &[kw::Const, kw::Unsafe, kw::Trait],
            &[kw::Const, kw::Unsafe, kw::Auto, kw::Trait],
        ];
        let is_suffix_at = |start: usize| {
            SUFFIXES.iter().any(|suffix| {
                (start..)
                    .zip(*suffix)
                    .all(|(dist, keyword)| self.is_keyword_ahead(dist, &[*keyword]))
            })
        };
        let is_suffix_after_restriction = || {
            SUFFIXES.iter().any(|suffix| {
                (2..).zip(*suffix).all(|(dist, keyword)| {
                    self.tree_look_ahead(
                        dist,
                        |tree| matches!(tree, TokenTree::Token(token, _) if token.is_keyword(*keyword)),
                    ) == Some(true)
                })
            })
        };
        if self.check_keyword(kw::Impl)
            && self.look_ahead(1, |token| token.kind == token::OpenParen)
        {
            self.is_keyword_ahead(2, &[kw::In])
                || self.is_keyword_ahead(2, &[kw::Crate, kw::SelfLower, kw::Super])
                    && self.look_ahead(3, |token| token.kind == token::CloseParen)
                    && is_suffix_at(4)
                || is_suffix_after_restriction()
        } else {
            is_suffix_at(0)
        }
    }

    fn parse_item_trait(&mut self, attrs: &mut AttrVec) -> PResult<ItemKind> {
        let lo = self.token.span;
        let impl_restriction = self.parse_impl_restriction()?;
        let constness = self.parse_constness();
        let safety = self.parse_safety();
        let is_auto = if self.eat_keyword(kw::Auto) {
            IsAuto::Yes
        } else {
            IsAuto::No
        };
        self.expect_keyword(kw::Trait)?;
        let ident = self.parse_ident()?;
        let mut generics = self.parse_generics()?;
        let had_colon = self.eat(token::Colon);
        let bounds = if had_colon {
            self.parse_generic_bounds()?
        } else {
            ThinVec::new()
        };

        if self.eat(token::Eq) {
            let is_plain = !had_colon
                && is_auto == IsAuto::No
                && !matches!(safety, Safety::Unsafe(_))
                && matches!(impl_restriction.kind, RestrictionKind::Unrestricted);
            if !is_plain {
                return Err(Diag::new(
                    lo.to(self.prev_token.span),
                    "trait aliases cannot have bounds, `auto`, `unsafe` or `impl` restrictions",
                ));
            }
            let bounds = self.parse_generic_bounds()?;
            generics.where_clause = self.parse_where_clause()?;
            self.expect(token::Semi)?;
            return Ok(ItemKind::TraitAlias(Box::new(TraitAlias {
                constness,
                ident,
                generics,
                bounds,
            })));
        }
        generics.where_clause = self.parse_where_clause()?;
        let items = self.parse_item_list(attrs, Self::parse_trait_item)?;
        Ok(ItemKind::Trait(Box::new(Trait {
            impl_restriction,
            constness,
            safety,
            is_auto,
            ident,
            generics,
            bounds,
            items,
        })))
    }

    fn parse_impl_item(&mut self) -> PResult<Option<Box<AssocItem>>> {
        self.parse_assoc_item(FnParseMode {
            req_name: |_, _| true,
            req_body: true,
        })
    }

    fn parse_trait_item(&mut self) -> PResult<Option<Box<AssocItem>>> {
        self.parse_assoc_item(FnParseMode {
            req_name: |edition, _| edition >= Edition::Edition2018,
            req_body: false,
        })
    }

    fn parse_assoc_item(&mut self, fn_parse_mode: FnParseMode) -> PResult<Option<Box<AssocItem>>> {
        self.parse_converted_item(
            fn_parse_mode,
            "item kind not supported in `trait`s or `impl`s",
        )
    }

    fn parse_converted_item<K: TryFrom<ItemKind>>(
        &mut self,
        fn_parse_mode: FnParseMode,
        message: &'static str,
    ) -> PResult<Option<Box<Item<K>>>> {
        let item = self.parse_item_(fn_parse_mode, AllowConstBlockItems::DoesNotMatter)?;
        let Some(Item {
            attrs,
            span,
            vis,
            kind,
        }) = item
        else {
            return Ok(None);
        };
        match K::try_from(kind) {
            Ok(kind) => Ok(Some(Box::new(Item {
                attrs,
                span,
                vis,
                kind,
            }))),
            Err(_) => Err(Diag::new(span, message)),
        }
    }

    fn parse_type_alias(&mut self, defaultness: Defaultness) -> PResult<ItemKind> {
        let ident = self.parse_ident()?;
        let mut generics = self.parse_generics()?;
        let bounds = if self.eat(token::Colon) {
            self.parse_generic_bounds()?
        } else {
            ThinVec::new()
        };
        generics.where_clause = self.parse_where_clause()?;
        let ty = if self.eat(token::Eq) {
            Some(self.parse_ty()?)
        } else {
            None
        };
        let after_where_clause = self.parse_where_clause()?;
        self.expect(token::Semi)?;
        Ok(ItemKind::TyAlias(Box::new(TyAlias {
            defaultness,
            ident,
            generics,
            after_where_clause,
            bounds,
            ty,
        })))
    }

    fn parse_use_tree(&mut self) -> PResult<UseTree> {
        let lo = self.token.span.shrink_to_lo();
        if self.check(token::OpenBrace) || self.check(token::Star) || self.is_import_coupler() {
            let mut prefix = Path {
                span: lo,
                segments: ThinVec::new(),
            };
            if self.eat(token::PathSep) {
                prefix.segments.push(PathSegment::path_root(lo));
            }
            let kind = self.parse_use_tree_glob_or_nested()?;
            return Ok(UseTree { prefix, kind });
        }
        let prefix = self.parse_path(PathStyle::Mod)?;
        let kind = if self.eat(token::PathSep) {
            self.parse_use_tree_glob_or_nested()?
        } else {
            UseTreeKind::Simple(self.parse_rename()?)
        };
        Ok(UseTree { prefix, kind })
    }

    fn parse_use_tree_glob_or_nested(&mut self) -> PResult<UseTreeKind> {
        if self.eat(token::Star) {
            return Ok(UseTreeKind::Glob(self.prev_token.span));
        }
        let lo = self.token.span;
        let items = self.parse_use_tree_list()?;
        Ok(UseTreeKind::Nested {
            items,
            span: lo.to(self.prev_token.span),
        })
    }

    fn parse_use_tree_list(&mut self) -> PResult<ThinVec<UseTreeAndId>> {
        let (items, _) =
            self.parse_delim_comma_seq(token::OpenBrace, token::CloseBrace, |this| {
                if let Some(attr) = this.parse_outer_attributes()?.first() {
                    return Err(Diag::new(
                        attr.span,
                        "attributes are not allowed inside `use` trees",
                    ));
                }
                Ok(UseTreeAndId {
                    inner: this.parse_use_tree()?,
                })
            })?;
        Ok(items)
    }

    fn parse_rename(&mut self) -> PResult<Option<Ident>> {
        if self.eat_keyword(kw::As) {
            self.parse_ident_or_underscore().map(Some)
        } else {
            Ok(None)
        }
    }

    fn parse_ident_or_underscore(&mut self) -> PResult<Ident> {
        match self.token.non_raw_ident() {
            Some(ident) if ident.name == kw::Underscore => {
                self.bump();
                Ok(ident)
            }
            _ => self.parse_ident(),
        }
    }

    fn parse_item_extern_crate(&mut self) -> PResult<ItemKind> {
        let orig_ident = if self.token.is_keyword(kw::SelfLower) {
            self.parse_path_segment_ident()?
        } else {
            self.parse_ident()?
        };
        let rename = self.parse_rename()?;
        self.expect(token::Semi)?;
        Ok(match rename {
            Some(rename) => ItemKind::ExternCrate(Some(orig_ident.name), rename),
            None => ItemKind::ExternCrate(None, orig_ident),
        })
    }

    fn parse_item_foreign_mod(&mut self, attrs: &mut AttrVec, safety: Safety) -> PResult<ItemKind> {
        let extern_span = self.prev_token.span;
        let abi = self.parse_abi()?;
        let items = self.parse_item_list(attrs, Self::parse_foreign_item)?;
        Ok(ItemKind::ForeignMod(ForeignMod {
            extern_span,
            safety,
            abi,
            items,
        }))
    }

    fn parse_foreign_item(&mut self) -> PResult<Option<Box<ForeignItem>>> {
        self.parse_converted_item(
            FnParseMode {
                req_name: |_, is_dot_dot_dot| is_dot_dot_dot == IsDotDotDot::No,
                req_body: false,
            },
            "item kind not supported in `extern` blocks",
        )
    }

    fn is_use_closure(&self) -> bool {
        self.token.is_keyword(kw::Use) && {
            let has_modifier = self.is_keyword_ahead(1, &[kw::Move, kw::Async]);
            self.look_ahead(usize::from(has_modifier).plus(1), |token| {
                matches!(token.kind, token::Or | token::OrOr)
            })
        }
    }

    pub(super) fn is_unsafe_foreign_mod(&self) -> bool {
        if !self.token.is_keyword(kw::Unsafe) || !self.is_keyword_ahead(1, &[kw::Extern]) {
            return false;
        }
        let has_abi = self.look_ahead(2, Token::can_begin_string_literal);
        self.tree_look_ahead(usize::from(has_abi).plus(2), |tree| {
            matches!(tree, TokenTree::Delimited(_, _, Delimiter::Brace, _))
        }) == Some(true)
    }

    fn parse_global_static_front_matter(&mut self) -> Option<Safety> {
        let is_global_static = if self.check_keyword(kw::Static) {
            !self.is_keyword_ahead(1, &[kw::Move, kw::Use])
                && !self.look_ahead(1, |token| matches!(token.kind, token::Or | token::OrOr))
        } else {
            self.is_keyword_ahead(0, &[kw::Unsafe, kw::Safe])
                && self.is_keyword_ahead(1, &[kw::Static])
        };
        if !is_global_static {
            return None;
        }
        let safety = self.parse_safety();
        self.bump();
        Some(safety)
    }

    fn parse_const_block_item(&mut self) -> PResult<ItemKind> {
        self.expect_keyword(kw::Const)?;
        let const_span = self.prev_token.span;
        let block = self.parse_block()?;
        Ok(ItemKind::ConstBlock(ConstBlockItem {
            span: const_span.to(block.span),
            block,
        }))
    }

    fn parse_static_item(&mut self, safety: Safety) -> PResult<ItemKind> {
        let mutability = self.parse_mutability();
        let ident = self.parse_ident()?;
        self.expect(token::Colon)?;
        let ty = self.parse_ty()?;
        let expr = if self.eat(token::Eq) {
            Some(self.parse_expr()?)
        } else {
            None
        };
        self.expect(token::Semi)?;
        Ok(ItemKind::Static(Box::new(StaticItem {
            ident,
            ty,
            safety,
            mutability,
            expr,
        })))
    }

    fn parse_const_item(&mut self, defaultness: Defaultness) -> PResult<ItemKind> {
        let ident = self.parse_ident_or_underscore()?;
        let mut generics = self.parse_generics()?;
        self.expect(token::Colon)?;
        let ty = self.parse_ty()?;
        let mut where_clause = self.parse_where_clause()?;
        let body = if self.eat(token::Eq) {
            if where_clause.has_where_token {
                return Err(Diag::new(
                    where_clause.span,
                    "where clauses are not allowed before const item bodies",
                ));
            }
            Some(self.parse_expr()?)
        } else {
            None
        };
        let after_where_clause = self.parse_where_clause()?;
        if after_where_clause.has_where_token {
            where_clause.has_where_token = true;
            where_clause.span = after_where_clause.span;
            where_clause
                .predicates
                .extend(after_where_clause.predicates);
        }
        generics.where_clause = where_clause;
        self.expect(token::Semi)?;
        Ok(ItemKind::Const(Box::new(ConstItem {
            defaultness,
            ident,
            generics,
            ty,
            body,
        })))
    }

    fn parse_item_enum(&mut self) -> PResult<ItemKind> {
        let ident = self.parse_ident()?;
        let mut generics = self.parse_generics()?;
        generics.where_clause = self.parse_where_clause()?;
        let (variants, _) = self.parse_delim_comma_seq(
            token::OpenBrace,
            token::CloseBrace,
            Self::parse_enum_variant,
        )?;
        Ok(ItemKind::Enum(ident, generics, EnumDef { variants }))
    }

    fn parse_enum_variant(&mut self) -> PResult<Variant> {
        let attrs = self.parse_outer_attributes()?;
        let lo = self.token.span;
        let vis = self.parse_visibility(FollowedByType::No)?;
        let ident = self.parse_ident_or_underscore()?;
        let data = if self.check(token::OpenBrace) {
            self.parse_record_struct_body()?
        } else if self.check(token::OpenParen) {
            self.parse_tuple_struct_body()?
        } else {
            VariantData::Unit
        };
        let disr_expr = if self.eat(token::Eq) {
            Some(self.parse_expr_anon_const()?)
        } else {
            None
        };
        Ok(Variant {
            attrs,
            span: lo.to(self.prev_token.span),
            vis,
            ident,
            data,
            disr_expr,
        })
    }

    fn parse_item_struct(&mut self) -> PResult<ItemKind> {
        let ident = self.parse_ident()?;
        let mut generics = self.parse_generics()?;
        let data = if self.token.is_keyword(kw::Where) {
            generics.where_clause = self.parse_where_clause()?;
            if self.eat(token::Semi) {
                VariantData::Unit
            } else {
                self.parse_record_struct_body()?
            }
        } else if self.eat(token::Semi) {
            VariantData::Unit
        } else if self.check(token::OpenBrace) {
            self.parse_record_struct_body()?
        } else if self.check(token::OpenParen) {
            let body = self.parse_tuple_struct_body()?;
            generics.where_clause = self.parse_where_clause()?;
            self.expect(token::Semi)?;
            body
        } else {
            return self.expected("`where`, `{`, `(`, or `;` after struct name");
        };
        Ok(ItemKind::Struct(ident, generics, data))
    }

    fn parse_item_union(&mut self) -> PResult<ItemKind> {
        let ident = self.parse_ident()?;
        let mut generics = self.parse_generics()?;
        if self.token.is_keyword(kw::Where) {
            generics.where_clause = self.parse_where_clause()?;
        }
        let data = self.parse_record_struct_body()?;
        Ok(ItemKind::Union(ident, generics, data))
    }

    fn parse_record_struct_body(&mut self) -> PResult<VariantData> {
        self.expect(token::OpenBrace)?;
        let mut fields = ThinVec::new();
        while !self.eat(token::CloseBrace) {
            fields.push(self.parse_field_def()?);
        }
        Ok(VariantData::Struct { fields })
    }

    fn parse_unsafe_field(&mut self) -> Safety {
        if self.eat_keyword(kw::Unsafe) {
            Safety::Unsafe(self.prev_token.span)
        } else {
            Safety::Default
        }
    }

    fn parse_tuple_struct_body(&mut self) -> PResult<VariantData> {
        let (fields, _) = self.parse_paren_comma_seq(|this| {
            let attrs = this.parse_outer_attributes()?;
            let lo = this.token.span;
            let vis = this.parse_visibility(FollowedByType::Yes)?;
            let mut_restriction = this.parse_mut_restriction()?;
            let ty = this.parse_ty()?;
            let default = this.parse_field_default()?;
            Ok(FieldDef {
                attrs,
                span: lo.to(ty.span),
                vis,
                extras: Self::field_def_extras(Safety::Default, mut_restriction, default),
                ident: None,
                ty,
            })
        })?;
        Ok(VariantData::Tuple(fields))
    }

    fn field_def_extras(
        safety: Safety,
        mut_restriction: MutRestriction,
        default: Option<AnonConst>,
    ) -> Option<Box<FieldDefExtras>> {
        let is_plain = safety == Safety::Default
            && matches!(mut_restriction.kind, RestrictionKind::Unrestricted)
            && default.is_none();
        (!is_plain).then(|| {
            Box::new(FieldDefExtras {
                safety,
                mut_restriction,
                default,
            })
        })
    }

    fn parse_field_def(&mut self) -> PResult<FieldDef> {
        let attrs = self.parse_outer_attributes()?;
        let lo = self.token.span;
        let vis = self.parse_visibility(FollowedByType::No)?;
        let mut_restriction = self.parse_mut_restriction()?;
        let safety = self.parse_unsafe_field();
        let ident = self.parse_ident()?;
        self.expect(token::Colon)?;
        let ty = self.parse_ty()?;
        let default = self.parse_field_default()?;
        let span = lo.to(self.prev_token.span);
        self.expect_one_of(&[token::Comma], &[token::CloseBrace])?;
        Ok(FieldDef {
            attrs,
            span,
            vis,
            extras: Self::field_def_extras(safety, mut_restriction, default),
            ident: Some(ident),
            ty,
        })
    }

    fn parse_field_default(&mut self) -> PResult<Option<AnonConst>> {
        if self.eat(token::Eq) {
            self.parse_expr_anon_const().map(Some)
        } else {
            Ok(None)
        }
    }

    fn parse_item_decl_macro(&mut self) -> PResult<ItemKind> {
        let ident = self.parse_ident()?;
        let body = if self.check(token::OpenBrace) {
            self.parse_delim_args()?
        } else if self.check(token::OpenParen) {
            let params = self.parse_token_tree()?;
            if !self.check(token::OpenBrace) {
                return self.expected("`{`");
            }
            let body = self.parse_token_tree()?;
            let params_span = params.span();
            let body_span = body.span();
            let arrow = TokenTree::Token(
                Token::new(token::FatArrow, params_span.between(body_span)),
                Spacing::Alone,
            );
            Box::new(DelimArgs {
                dspan: DelimSpan::from_pair(params_span.shrink_to_lo(), body_span.shrink_to_hi()),
                delim: Delimiter::Brace,
                tokens: TokenStream::new(vec![params, arrow, body]),
            })
        } else {
            return self.expected("`{` or `(`");
        };
        Ok(ItemKind::MacroDef(
            ident,
            MacroDef {
                body,
                macro_rules: false,
            },
        ))
    }

    fn is_macro_rules_item(&self) -> bool {
        self.check_keyword(kw::MacroRules) && {
            let has_bang = self.look_ahead(1, |token| token.kind == token::Bang);
            self.look_ahead(usize::from(has_bang).plus(1), Token::is_ident)
        }
    }

    fn parse_item_macro_rules(&mut self, vis: &Visibility) -> PResult<ItemKind> {
        self.expect_keyword(kw::MacroRules)?;
        self.expect(token::Bang)?;
        let ident = self.parse_ident()?;
        let body = self.parse_item_macro_args(vis)?;
        Ok(ItemKind::MacroDef(
            ident,
            MacroDef {
                body,
                macro_rules: true,
            },
        ))
    }

    fn check_impl_frontmatter(&self, look_ahead: usize) -> bool {
        const QUALIFIERS: &[Symbol] = &[kw::Const, kw::Unsafe];
        if self.check_keyword(kw::Impl) {
            return true;
        }
        for dist in 0..QUALIFIERS.len() {
            if self.is_keyword_ahead(dist.plus(look_ahead), &[kw::Impl]) {
                return true;
            }
            if !self.is_keyword_ahead(dist.plus(look_ahead), QUALIFIERS) {
                return false;
            }
        }
        self.is_keyword_ahead(QUALIFIERS.len(), &[kw::Impl])
    }
}
