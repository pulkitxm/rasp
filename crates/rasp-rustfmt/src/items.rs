/*! Ported from `src/tools/rustfmt/src/items.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use crate::count::Count;
use std::borrow::Cow;
use std::cmp::{Ordering, max, min};

use crate::bug::{self, Cut};
use crate::syntax::ast;
use crate::syntax::span::{BytePos, DUMMY_SP, Ident, Span};

use crate::attr::filter_inline_attrs;
use crate::comment::{
    FindUncommented, combine_strs_with_missing_comments, contains_comment, is_last_comment_block,
    recover_comment_removed, recover_missing_comment_in_span, rewrite_missing_comment,
};
use crate::config::options::{DefinitiveListTactic, ListTactic, SeparatorTactic};
use crate::config::{BraceStyle, Config, IndentStyle, StyleEdition};
use crate::expr::{
    RhsAssignKind, RhsTactics, is_empty_block, is_simple_block_stmt, rewrite_assign_rhs,
    rewrite_assign_rhs_with, rewrite_assign_rhs_with_comments, rewrite_else_kw_with_comments,
    rewrite_let_else_block,
};
use crate::lists::{ListFormatting, Separator, definitive_tactic, itemize_list, write_list};
use crate::macros::{MacroPosition, rewrite_macro};
use crate::overflow;
use crate::rewrite::{
    ExceedsMaxWidthError, Rewrite, RewriteContext, RewriteError, RewriteErrorExt, RewriteResult,
};
use crate::shape::{Indent, Shape};
use crate::spanned::Spanned;
use crate::stmt::Stmt;
use crate::types::opaque_ty;
use crate::utils::{
    colon_spaces, contains_skip, first_line_contains_single_line_comment, first_line_width,
    format_auto, format_constness, format_coro, format_defaultness, format_extern,
    format_impl_restriction, format_mut_restriction, format_mutability, format_pinned_mutability,
    format_safety, format_visibility, inner_attributes, is_attributes_extendable, is_single_line,
    last_line_contains_single_line_comment, last_line_used_width, last_line_width, mk_sp,
    rewrite_ident, starts_with_newline, trimmed_last_line_width,
};
use crate::vertical::rewrite_with_alignment;
use crate::visitor::FmtVisitor;

const DEFAULT_VISIBILITY: ast::Visibility = ast::Visibility {
    kind: ast::VisibilityKind::Inherited,
    span: DUMMY_SP,
};

fn type_annotation_separator(config: &Config) -> &str {
    colon_spaces(config)
}

impl Rewrite for ast::Local {
    fn rewrite(&self, context: &RewriteContext<'_>, shape: Shape) -> Option<String> {
        self.rewrite_result(context, shape).ok()
    }

    fn rewrite_result(&self, context: &RewriteContext<'_>, shape: Shape) -> RewriteResult {
        if contains_skip(&self.attrs) {
            return Err(RewriteError::SkipFormatting);
        }

        let super_ = self.super_.is_some();
        let let_ = if super_ { "super let " } else { "let " };
        let attrs_str = self.attrs.rewrite_result(context, shape)?;
        let mut result = if attrs_str.is_empty() {
            let_.to_owned()
        } else {
            combine_strs_with_missing_comments(
                context,
                &attrs_str,
                let_,
                mk_sp(
                    self.attrs
                        .last()
                        .map_or(self.span.lo(), |attr| attr.span.hi()),
                    self.span.lo(),
                ),
                shape,
                false,
            )?
        };
        let let_kw_offset = result.len().minus(let_.len());

        let pat_shape = shape.offset_left(let_.len(), self.span())?;
        let pat_shape = pat_shape.sub_width(1, self.span())?;
        let pat_str = self.pat.rewrite_result(context, pat_shape)?;

        result.push_str(&pat_str);

        let infix = {
            let mut infix = String::with_capacity(32);

            if let Some(ref ty) = self.ty {
                let separator = type_annotation_separator(context.config);
                let ty_shape = if pat_str.contains('\n') {
                    shape.with_max_width(context.config)
                } else {
                    shape
                }
                .offset_left(
                    last_line_width(&result, context.config.tab_spaces()).plus(separator.len()),
                    self.span(),
                )?
                .sub_width(2, self.span())?;

                let rewrite = ty.rewrite_result(context, ty_shape)?;

                infix.push_str(separator);
                infix.push_str(&rewrite);
            }

            if self.kind.init().is_some() {
                infix.push_str(" =");
            }

            infix
        };

        result.push_str(&infix);

        if let Some((init, else_block)) = self.kind.init_else_opt() {
            let nested_shape = shape.sub_width(1, self.span())?;

            result = rewrite_assign_rhs(context, result, init, &RhsAssignKind::Expr, nested_shape)?;

            if let Some(block) = else_block {
                let else_kw_span = init.span.between(block.span);
                let style_edition = context.config.style_edition();
                let init_str = if style_edition >= StyleEdition::Edition2024 {
                    result.cut(let_kw_offset..)
                } else {
                    result.as_str()
                };
                let force_newline_else = pat_str.contains('\n')
                    || !same_line_else_kw_and_brace(init_str, context, else_kw_span, nested_shape);
                let else_kw = rewrite_else_kw_with_comments(
                    force_newline_else,
                    true,
                    context,
                    else_kw_span,
                    shape,
                );
                result.push_str(&else_kw);

                let max_width =
                    std::cmp::min(shape.width, context.config.single_line_let_else_max_width());

                let style_edition = context.config.style_edition();
                let assign_str_with_else_kw = if style_edition >= StyleEdition::Edition2024 {
                    result.cut(let_kw_offset..)
                } else {
                    result.as_str()
                };
                let available_space = max_width.saturating_sub(assign_str_with_else_kw.len());

                let allow_single_line = !force_newline_else
                    && available_space > 0
                    && allow_single_line_let_else_block(assign_str_with_else_kw, block);

                let mut rw_else_block =
                    rewrite_let_else_block(block, allow_single_line, context, shape)?;

                let single_line_else = !rw_else_block.contains('\n');
                let else_block_exceeds_width = rw_else_block.len().plus(1) > available_space;

                if allow_single_line && single_line_else && else_block_exceeds_width {
                    rw_else_block = rewrite_let_else_block(block, false, context, shape)?;
                }

                result.push_str(&rw_else_block);
            }
        }

        result.push(';');
        Ok(result)
    }
}

fn same_line_else_kw_and_brace(
    init_str: &str,
    context: &RewriteContext<'_>,
    else_kw_span: Span,
    init_shape: Shape,
) -> bool {
    if !init_str.contains('\n') {
        return init_shape.width.saturating_sub(init_str.len()) >= 7;
    }

    if !init_str.ends_with([')', ']', '}']) {
        return false;
    }

    let else_kw_snippet = context.snippet(else_kw_span).trim();
    if else_kw_snippet != "else" {
        return false;
    }

    let indent = init_shape.indent.to_string(context.config);
    init_str
        .lines()
        .last()
        .and_then(|line| line.strip_prefix(indent.as_ref()))
        .is_some_and(|l| !l.starts_with(char::is_whitespace))
}

fn allow_single_line_let_else_block(result: &str, block: &ast::Block) -> bool {
    if result.contains('\n') {
        return false;
    }

    if block.stmts.len() <= 1 {
        return true;
    }

    false
}

#[derive(Debug)]
struct Item<'a> {
    safety: ast::Safety,
    abi: Cow<'static, str>,
    body: Vec<BodyElement<'a>>,
    span: Span,
}

impl<'a> Item<'a> {
    fn from_foreign_mod(fm: &'a ast::ForeignMod, span: Span, config: &Config) -> Item<'a> {
        Item {
            safety: fm.safety,
            abi: format_extern(
                ast::Extern::from_abi(fm.abi, DUMMY_SP),
                config.force_explicit_abi(),
            ),
            body: fm
                .items
                .iter()
                .map(|i| BodyElement::ForeignItem(i))
                .collect(),
            span,
        }
    }
}

#[derive(Debug)]
enum BodyElement<'a> {
    ForeignItem(&'a ast::ForeignItem),
}

pub(crate) struct FnSig<'a> {
    decl: &'a ast::FnDecl,
    generics: &'a ast::Generics,
    ext: ast::Extern,
    coroutine_marker: &'a Option<ast::CoroutineMarker>,
    constness: ast::Const,
    defaultness: ast::Defaultness,
    safety: ast::Safety,
    visibility: &'a ast::Visibility,
}

impl<'a> FnSig<'a> {
    pub(crate) fn from_method_sig(
        method_sig: &'a ast::FnSig,
        generics: &'a ast::Generics,
        visibility: &'a ast::Visibility,
        defaultness: ast::Defaultness,
    ) -> FnSig<'a> {
        FnSig {
            safety: method_sig.header.safety,
            coroutine_marker: &method_sig.header.coroutine_marker,
            constness: method_sig.header.constness,
            defaultness,
            ext: method_sig.header.ext,
            decl: &method_sig.decl,
            generics,
            visibility,
        }
    }

    pub(crate) fn from_fn(fn_kind: &'a ast::Fn, visibility: &'a ast::Visibility) -> FnSig<'a> {
        FnSig::from_method_sig(
            &fn_kind.sig,
            &fn_kind.generics,
            visibility,
            fn_kind.defaultness,
        )
    }

    fn to_str(&self, context: &RewriteContext<'_>) -> String {
        let mut result = String::with_capacity(128);
        result.push_str(&format_visibility(context, self.visibility));
        result.push_str(format_defaultness(self.defaultness));
        result.push_str(format_constness(self.constness));
        self.coroutine_marker
            .map(|coroutine_marker| result.push_str(format_coro(coroutine_marker)));
        result.push_str(format_safety(self.safety));
        result.push_str(&format_extern(
            self.ext,
            context.config.force_explicit_abi(),
        ));
        result
    }
}

impl FmtVisitor<'_> {
    fn format_item(&mut self, item: &Item<'_>) {
        self.buffer.push_str(format_safety(item.safety));
        self.buffer.push_str(&item.abi);

        let snippet = self.snippet(item.span);
        let brace_pos = snippet.find_uncommented("{").unwrap_or_else(|| {
            bug::report();
            0
        });

        self.push_str("{");
        if !item.body.is_empty() || contains_comment(snippet.cut(brace_pos..)) {
            self.last_pos = item.span.lo() + BytePos::from_usize(brace_pos) + BytePos(1);
            self.block_indent = self.block_indent.block_indent(self.config);

            if !item.body.is_empty() {
                for item in &item.body {
                    self.format_body_element(item);
                }
            }

            self.format_missing_no_indent(item.span.hi() - BytePos(1));
            self.block_indent = self.block_indent.block_unindent(self.config);
            let indent_str = self.block_indent.to_string(self.config);
            self.push_str(&indent_str);
        }

        self.push_str("}");
        self.last_pos = item.span.hi();
    }

    fn format_body_element(&mut self, element: &BodyElement<'_>) {
        match *element {
            BodyElement::ForeignItem(item) => self.format_foreign_item(item),
        }
    }

    pub(crate) fn format_foreign_mod(&mut self, fm: &ast::ForeignMod, span: Span) {
        let item = Item::from_foreign_mod(fm, span, self.config);
        self.format_item(&item);
    }

    fn format_foreign_item(&mut self, item: &ast::ForeignItem) {
        let rewrite = item.rewrite(&self.get_context(), self.shape());
        let hi = item.span.hi();
        let span = item
            .attrs
            .first()
            .map_or(item.span, |attr| mk_sp(attr.span.lo(), hi));
        self.push_rewrite(span, rewrite);
        self.last_pos = hi;
    }

    pub(crate) fn rewrite_fn_before_block(
        &mut self,
        indent: Indent,
        name: Ident,
        fn_sig: &FnSig<'_>,
        span: Span,
    ) -> Option<(String, FnBraceStyle)> {
        let context = self.get_context();

        let mut fn_brace_style = newline_for_brace(self.config, &fn_sig.generics.where_clause);
        let (result, _, force_newline_brace) =
            rewrite_fn_base(&context, indent, name, fn_sig, span, fn_brace_style).ok()?;

        if self.config.brace_style() == BraceStyle::AlwaysNextLine
            || force_newline_brace
            || last_line_width(&result, context.config.tab_spaces()).plus(2) > self.shape().width
        {
            fn_brace_style = FnBraceStyle::NextLine;
        }

        Some((result, fn_brace_style))
    }

    pub(crate) fn rewrite_required_fn(
        &mut self,
        indent: Indent,
        name: Ident,
        sig: &ast::FnSig,
        vis: &ast::Visibility,
        generics: &ast::Generics,
        defaultness: ast::Defaultness,
        span: Span,
    ) -> RewriteResult {
        let span = mk_sp(span.lo(), span.hi() - BytePos(1));
        let context = self.get_context();

        let (mut result, ends_with_comment, _) = rewrite_fn_base(
            &context,
            indent,
            name,
            &FnSig::from_method_sig(sig, generics, vis, defaultness),
            span,
            FnBraceStyle::None,
        )?;

        if ends_with_comment {
            result.push_str(&indent.to_string_with_newline(context.config));
        }

        result.push(';');

        Ok(result)
    }

    pub(crate) fn single_line_fn(
        &self,
        fn_str: &str,
        block: &ast::Block,
        inner_attrs: Option<&[ast::Attribute]>,
    ) -> Option<String> {
        if fn_str.contains('\n') || inner_attrs.is_some_and(|a| !inner_attributes(a).is_empty()) {
            return None;
        }

        let context = self.get_context();

        if self.config.empty_item_single_line()
            && is_empty_block(&context, block, None)
            && self.block_indent.width().plus(fn_str.len()).plus(3) <= self.config.max_width()
            && !last_line_contains_single_line_comment(fn_str)
        {
            return Some(format!("{fn_str} {{}}"));
        }

        if !self.config.fn_single_line() || !is_simple_block_stmt(&context, block, None) {
            return None;
        }

        let res = Stmt::from_ast_node(block.stmts.first()?, true)
            .rewrite(&self.get_context(), self.shape())?;

        let width = self
            .block_indent
            .width()
            .plus(fn_str.len())
            .plus(res.len())
            .plus(5);
        if !res.contains('\n') && width <= self.config.max_width() {
            Some(format!("{fn_str} {{ {res} }}"))
        } else {
            None
        }
    }

    pub(crate) fn visit_static(&mut self, static_parts: &StaticParts<'_>) {
        let rewrite = rewrite_static(&self.get_context(), static_parts, self.block_indent);
        self.push_rewrite(static_parts.span, rewrite);
    }

    pub(crate) fn visit_struct(&mut self, struct_parts: &StructParts<'_>) {
        let is_tuple = matches!(struct_parts.def, ast::VariantData::Tuple(..));
        let rewrite = format_struct(&self.get_context(), struct_parts, self.block_indent, None)
            .map(|s| if is_tuple { s + ";" } else { s });
        self.push_rewrite(struct_parts.span, rewrite);
    }

    pub(crate) fn visit_enum(
        &mut self,
        ident: Ident,
        vis: &ast::Visibility,
        enum_def: &ast::EnumDef,
        generics: &ast::Generics,
        span: Span,
    ) {
        let enum_header =
            format_header(&self.get_context(), "enum ", ident, vis, self.block_indent);
        self.push_str(&enum_header);

        let enum_snippet = self.snippet(span);
        let brace_pos = enum_snippet.find_uncommented("{").unwrap_or_else(|| {
            bug::report();
            0
        });
        let body_start = span.lo() + BytePos::from_usize(brace_pos) + BytePos(1);
        let generics_str = format_generics(
            &self.get_context(),
            generics,
            self.config.brace_style(),
            if enum_def.variants.is_empty() {
                BracePos::ForceSameLine
            } else {
                BracePos::Auto
            },
            self.block_indent,
            mk_sp(ident.span.hi(), body_start),
            last_line_width(&enum_header, self.get_context().config.tab_spaces()),
        )
        .unwrap_or_else(|| {
            bug::refuse("the maximum width is too small for the generics of an enum");
            String::new()
        });
        self.push_str(&generics_str);

        self.last_pos = body_start;

        match self.format_variant_list(enum_def, body_start, span.hi()) {
            Some(ref s) if enum_def.variants.is_empty() => self.push_str(s),
            rw => {
                self.push_rewrite(mk_sp(body_start, span.hi()), rw);
                self.block_indent = self.block_indent.block_unindent(self.config);
            }
        }
    }

    fn format_variant_list(
        &mut self,
        enum_def: &ast::EnumDef,
        body_lo: BytePos,
        body_hi: BytePos,
    ) -> Option<String> {
        if enum_def.variants.is_empty() {
            let mut buffer = String::with_capacity(128);
            let span = mk_sp(body_lo, body_hi - BytePos(1));
            format_empty_struct_or_tuple(
                &self.get_context(),
                span,
                self.block_indent,
                &mut buffer,
                "",
                "}",
            );
            return Some(buffer);
        }
        let mut result = String::with_capacity(1024);
        let original_offset = self.block_indent;
        self.block_indent = self.block_indent.block_indent(self.config);

        let align_threshold: usize = self.config.enum_discrim_align_threshold();
        let discr_ident_lens: Vec<usize> = enum_def
            .variants
            .iter()
            .filter(|var| var.disr_expr.is_some())
            .map(|var| rewrite_ident(&self.get_context(), var.ident).len())
            .collect();
        let pad_discrim_ident_to = *discr_ident_lens
            .iter()
            .filter(|&l| *l <= align_threshold)
            .max()
            .unwrap_or(&0);

        let itemize_list_with = |one_line_width: usize| {
            itemize_list(
                self.snippet_provider,
                enum_def.variants.iter(),
                "}",
                ",",
                |f| f.attrs.first().map_or(f.span.lo(), |attr| attr.span.lo()),
                |f| f.span.hi(),
                |f| {
                    self.format_variant(f, one_line_width, pad_discrim_ident_to)
                        .unknown_error()
                },
                body_lo,
                body_hi,
                false,
            )
            .collect()
        };
        let mut items: Vec<_> = itemize_list_with(self.config.struct_variant_width());

        let has_multiline_variant = items.iter().any(|item| item.inner_as_ref().contains('\n'));
        let has_single_line_variant = items.iter().any(|item| !item.inner_as_ref().contains('\n'));
        if has_multiline_variant && has_single_line_variant {
            items = itemize_list_with(0);
        }

        let shape = self.shape().sub_width_opt(2)?;
        let fmt = ListFormatting::new(shape, self.config)
            .trailing_separator(self.config.trailing_comma())
            .preserve_newline(true);

        let list = write_list(&items, &fmt).ok()?;
        result.push_str(&list);
        result.push_str(&original_offset.to_string_with_newline(self.config));
        result.push('}');
        Some(result)
    }

    fn format_variant(
        &self,
        field: &ast::Variant,
        one_line_width: usize,
        pad_discrim_ident_to: usize,
    ) -> Option<String> {
        if contains_skip(&field.attrs)
            && let Some(attr) = field.attrs.first()
        {
            let lo = attr.span.lo();
            let span = mk_sp(lo, field.span.hi());
            return Some(self.snippet(span).to_owned());
        }

        let context = self.get_context();
        let shape = self.shape();
        let attrs_str = if context.config.style_edition() >= StyleEdition::Edition2024 {
            field.attrs.rewrite(&context, shape)?
        } else {
            field.attrs.rewrite(&context, shape.sub_width_opt(1)?)?
        };
        let shape = shape.sub_width_opt(1)?;

        let lo = field
            .attrs
            .last()
            .map_or(field.span.lo(), |attr| attr.span.hi());
        let span = mk_sp(lo, field.span.lo());

        let variant_body = match field.data {
            ast::VariantData::Tuple(..) | ast::VariantData::Struct { .. } => format_struct(
                &context,
                &StructParts::from_variant(field, &context),
                self.block_indent,
                Some(one_line_width),
            )?,
            ast::VariantData::Unit => rewrite_ident(&context, field.ident).to_owned(),
        };

        let variant_body = if let Some(ref expr) = field.disr_expr {
            let padding = pad_discrim_ident_to.saturating_sub(variant_body.chars().count());
            let lhs = format!("{variant_body}{} =", bug::blank(' ', padding));
            let ex = &*expr.value;
            rewrite_assign_rhs_with(
                &context,
                lhs,
                ex,
                shape,
                &RhsAssignKind::Expr,
                RhsTactics::AllowOverflow,
            )
            .ok()?
        } else {
            variant_body
        };

        combine_strs_with_missing_comments(&context, &attrs_str, &variant_body, span, shape, false)
            .ok()
    }

    fn visit_impl_items(&mut self, items: &[Box<ast::AssocItem>]) {
        if self.get_context().config.reorder_impl_items() {
            type TyOpt = Option<Box<ast::Ty>>;
            use crate::syntax::ast::AssocItemKind::{
                Const, Delegation, DelegationMac, Fn, MacCall, Type,
            };
            let is_type = |ty: &TyOpt| opaque_ty(ty.as_deref()).is_none();
            let is_opaque = |ty: &TyOpt| opaque_ty(ty.as_deref()).is_some();
            let both_type = |l: &TyOpt, r: &TyOpt| is_type(l) && is_type(r);
            let both_opaque = |l: &TyOpt, r: &TyOpt| is_opaque(l) && is_opaque(r);
            let need_empty_line = |a: &ast::AssocItemKind, b: &ast::AssocItemKind| match (a, b) {
                (Type(lty), Type(rty))
                    if both_type(&lty.ty, &rty.ty) || both_opaque(&lty.ty, &rty.ty) =>
                {
                    false
                }
                (Const(..), Const(..)) => false,
                _ => true,
            };

            let mut buffer = vec![];
            for item in items {
                self.visit_impl_item(item);
                buffer.push((self.buffer.clone(), item.clone()));
                self.buffer.clear();
            }

            let delegations = buffer
                .iter()
                .filter(|(_, item)| matches!(item.kind, Delegation(..) | DelegationMac(..)))
                .count();
            if delegations > 1 && buffer.len() > 20 {
                bug::report();
                return;
            }

            buffer.sort_by(|(_, a), (_, b)| match (&a.kind, &b.kind) {
                (Type(lty), Type(rty))
                    if both_type(&lty.ty, &rty.ty) || both_opaque(&lty.ty, &rty.ty) =>
                {
                    lty.ident.as_str().cmp(&rty.ident.as_str())
                }
                (Const(ca), Const(cb)) => ca.ident.as_str().cmp(&cb.ident.as_str()),
                (MacCall(..), MacCall(..)) => Ordering::Equal,
                (Fn(..), Fn(..)) => a.span.lo().cmp(&b.span.lo()),
                (Type(ty), _) if is_type(&ty.ty) => Ordering::Less,
                (_, Type(ty)) if is_type(&ty.ty) => Ordering::Greater,
                (Type(..), _) => Ordering::Less,
                (_, Type(..)) => Ordering::Greater,
                (Const(..), _) => Ordering::Less,
                (_, Const(..)) => Ordering::Greater,
                (MacCall(..), _) => Ordering::Less,
                (_, MacCall(..)) => Ordering::Greater,
                (Delegation(..) | DelegationMac(..), _) => Ordering::Less,
                (_, Delegation(..) | DelegationMac(..)) => Ordering::Greater,
            });
            let mut prev_kind = None;
            for (buf, item) in buffer {
                if prev_kind
                    .as_ref()
                    .is_some_and(|prev_kind| need_empty_line(prev_kind, &item.kind))
                {
                    self.push_str("\n");
                }
                let indent_str = self.block_indent.to_string_with_newline(self.config);
                self.push_str(&indent_str);
                self.push_str(buf.trim());
                prev_kind = Some(item.kind.clone());
            }
        } else {
            for item in items {
                self.visit_impl_item(item);
            }
        }
    }
}

pub(crate) fn format_impl(
    context: &RewriteContext<'_>,
    item: &ast::Item,
    iimpl: &ast::Impl,
    offset: Indent,
) -> RewriteResult {
    let ast::Impl {
        generics,
        self_ty,
        items,
        ..
    } = iimpl;
    let mut result = String::with_capacity(128);
    let ref_and_type = format_impl_ref_and_type(context, item, iimpl, offset)?;
    let sep = offset.to_string_with_newline(context.config);
    result.push_str(&ref_and_type);

    let where_budget = if result.contains('\n') {
        context.config.max_width()
    } else {
        context.budget(last_line_width(&result, context.config.tab_spaces()))
    };

    let mut option = WhereClauseOption::snuggled(&ref_and_type, context.config.tab_spaces());
    let snippet = context.snippet(item.span);
    let open_pos = snippet.find_uncommented("{").unknown_error()?.plus(1);
    if !contains_comment(snippet.cut(open_pos..))
        && items.is_empty()
        && generics.where_clause.predicates.len() == 1
        && !result.contains('\n')
    {
        option.suppress_comma();
        option.snuggle();
        option.allow_single_line();
    }

    let missing_span = mk_sp(self_ty.span.hi(), item.span.hi());
    let where_span_end = context.snippet_provider.opt_span_before(missing_span, "{");
    let where_clause_str = rewrite_where_clause(
        context,
        &generics.where_clause,
        context.config.brace_style(),
        Shape::legacy(where_budget, offset.block_only()),
        false,
        "{",
        where_span_end,
        self_ty.span.hi(),
        option,
    )?;

    if generics.where_clause.predicates.is_empty()
        && let Some(hi) = where_span_end
    {
        match recover_missing_comment_in_span(
            mk_sp(self_ty.span.hi(), hi),
            Shape::indented(offset, context.config),
            context,
            last_line_width(&result, context.config.tab_spaces()),
        ) {
            Ok(ref missing_comment) if !missing_comment.is_empty() => {
                result.push_str(missing_comment);
            }
            _ => (),
        }
    }

    if is_impl_single_line(context, items.as_slice(), &result, &where_clause_str, item)? {
        result.push_str(&where_clause_str);
        if where_clause_str.contains('\n') && generics.where_clause.predicates.len() == 1 {
            result.push(',');
        }
        if where_clause_str.contains('\n') || last_line_contains_single_line_comment(&result) {
            result.extend([&sep, "{", &sep, "}"]);
        } else {
            result.push_str(" {}");
        }
        return Ok(result);
    }

    result.push_str(&where_clause_str);

    let need_newline = last_line_contains_single_line_comment(&result) || result.contains('\n');
    match context.config.brace_style() {
        _ if need_newline => result.push_str(&sep),
        BraceStyle::AlwaysNextLine => result.push_str(&sep),
        BraceStyle::PreferSameLine => result.push(' '),
        BraceStyle::SameLineWhere => {
            if where_clause_str.is_empty() {
                result.push(' ');
            } else {
                result.push_str(&sep);
            }
        }
    }

    result.push('{');
    let lo = max(self_ty.span.hi(), generics.where_clause.span.hi());
    let snippet = context.snippet(mk_sp(lo, item.span.hi()));
    let open_pos = snippet.find_uncommented("{").unknown_error()?.plus(1);

    if !items.is_empty() || contains_comment(snippet.cut(open_pos..)) {
        let mut visitor = FmtVisitor::from_context(context);
        let item_indent = offset.block_only().block_indent(context.config);
        visitor.block_indent = item_indent;
        visitor.last_pos = lo + BytePos::from_usize(open_pos);

        visitor.visit_attrs(&item.attrs, ast::AttrStyle::Inner);
        visitor.visit_impl_items(items);

        visitor.format_missing(item.span.hi() - BytePos(1));

        let inner_indent_str = visitor.block_indent.to_string_with_newline(context.config);
        let outer_indent_str = offset.block_only().to_string_with_newline(context.config);

        result.push_str(&inner_indent_str);
        result.push_str(visitor.buffer.trim());
        result.push_str(&outer_indent_str);
    } else if need_newline || !context.config.empty_item_single_line() {
        result.push_str(&sep);
    }

    result.push('}');

    Ok(result)
}

fn is_impl_single_line(
    context: &RewriteContext<'_>,
    items: &[Box<ast::AssocItem>],
    result: &str,
    where_clause_str: &str,
    item: &ast::Item,
) -> Result<bool, RewriteError> {
    let snippet = context.snippet(item.span);
    let open_pos = snippet.find_uncommented("{").unknown_error()?.plus(1);

    Ok(context.config.empty_item_single_line()
        && items.is_empty()
        && !result.contains('\n')
        && result.len().plus(where_clause_str.len()) <= context.config.max_width()
        && !contains_comment(snippet.cut(open_pos..)))
}

fn format_impl_ref_and_type(
    context: &RewriteContext<'_>,
    item: &ast::Item,
    iimpl: &ast::Impl,
    offset: Indent,
) -> RewriteResult {
    let ast::Impl {
        generics,
        of_trait,
        self_ty,
        items: _,
        constness,
    } = iimpl;
    let mut result = String::with_capacity(128);

    result.push_str(&format_visibility(context, &item.vis));

    if let Some(of_trait) = of_trait.as_deref() {
        result.push_str(format_defaultness(of_trait.defaultness));
        result.push_str(format_constness(*constness));
        result.push_str(format_safety(of_trait.safety));
    } else {
        result.push_str(format_constness(*constness));
    }

    let shape = if context.config.style_edition() >= StyleEdition::Edition2024 {
        Shape::indented(
            offset + last_line_width(&result, context.config.tab_spaces()),
            context.config,
        )
    } else {
        generics_shape_from_config(
            context.config,
            Shape::indented(
                offset + last_line_width(&result, context.config.tab_spaces()),
                context.config,
            ),
            0,
            item.span,
        )?
    };
    let generics_str = rewrite_generics(context, "impl", generics, shape)?;
    result.push_str(&generics_str);

    let trait_ref_overhead;
    if let Some(of_trait) = of_trait.as_deref() {
        let polarity_str = match of_trait.polarity {
            ast::ImplPolarity::Negative(_) => "!",
            ast::ImplPolarity::Positive => "",
        };
        let result_len = last_line_width(&result, context.config.tab_spaces());
        result.push_str(&rewrite_trait_ref(
            context,
            &of_trait.trait_ref,
            offset,
            polarity_str,
            result_len,
        )?);
        trait_ref_overhead = " for".len();
    } else {
        trait_ref_overhead = 0;
    }

    let curly_brace_overhead = if generics.where_clause.predicates.is_empty() {
        match context.config.brace_style() {
            BraceStyle::AlwaysNextLine => 0,
            _ => 2,
        }
    } else {
        0
    };
    let used_space = last_line_width(&result, context.config.tab_spaces())
        .plus(trait_ref_overhead)
        .plus(curly_brace_overhead);
    let budget = context.budget(used_space.plus(1));
    if let Some(self_ty_str) = self_ty.rewrite(context, Shape::legacy(budget, offset))
        && !self_ty_str.contains('\n')
    {
        if of_trait.is_some() {
            result.push_str(" for ");
        } else {
            result.push(' ');
        }
        result.push_str(&self_ty_str);
        return Ok(result);
    }

    result.push('\n');
    let new_line_offset = offset.block_indent(context.config);
    result.push_str(&new_line_offset.to_string(context.config));
    if of_trait.is_some() {
        result.push_str("for ");
    }
    let budget = context.budget(last_line_width(&result, context.config.tab_spaces()));
    let type_offset = match context.config.indent_style() {
        IndentStyle::Visual => new_line_offset + trait_ref_overhead,
        IndentStyle::Block => new_line_offset,
    };
    result.push_str(&self_ty.rewrite_result(context, Shape::legacy(budget, type_offset))?);
    Ok(result)
}

fn rewrite_trait_ref(
    context: &RewriteContext<'_>,
    trait_ref: &ast::TraitRef,
    offset: Indent,
    polarity_str: &str,
    result_len: usize,
) -> RewriteResult {
    let used_space = polarity_str.len().plus(1).plus(result_len);
    let shape = Shape::indented(offset + used_space, context.config);
    if let Ok(trait_ref_str) = trait_ref.rewrite_result(context, shape)
        && !trait_ref_str.contains('\n')
    {
        return Ok(format!(" {polarity_str}{trait_ref_str}"));
    }
    let offset = offset.block_indent(context.config);
    let shape = Shape::indented(offset, context.config);
    let trait_ref_str = trait_ref.rewrite_result(context, shape)?;
    Ok(format!(
        "{}{}{}",
        offset.to_string_with_newline(context.config),
        polarity_str,
        trait_ref_str
    ))
}

pub(crate) struct StructParts<'a> {
    prefix: &'a str,
    ident: Ident,
    vis: &'a ast::Visibility,
    def: &'a ast::VariantData,
    generics: Option<&'a ast::Generics>,
    span: Span,
}

impl<'a> StructParts<'a> {
    fn format_header(&self, context: &RewriteContext<'_>, offset: Indent) -> String {
        format_header(context, self.prefix, self.ident, self.vis, offset)
    }

    fn from_variant(variant: &'a ast::Variant, context: &RewriteContext<'_>) -> Self {
        StructParts {
            prefix: "",
            ident: variant.ident,
            vis: &DEFAULT_VISIBILITY,
            def: &variant.data,
            generics: None,
            span: enum_variant_span(variant, context),
        }
    }

    pub(crate) fn from_item(
        item: &'a ast::Item,
        prefix: &'a str,
        ident: Ident,
        generics: &'a ast::Generics,
        def: &'a ast::VariantData,
    ) -> Self {
        StructParts {
            prefix,
            ident,
            vis: &item.vis,
            def,
            generics: Some(generics),
            span: item.span,
        }
    }
}

fn enum_variant_span(variant: &ast::Variant, context: &RewriteContext<'_>) -> Span {
    use ast::VariantData::{Struct, Tuple, Unit};
    if let Some(ref anon_const) = variant.disr_expr {
        let span_before_consts = variant.span.until(anon_const.value.span);
        let hi = match &variant.data {
            Struct { .. } => context
                .snippet_provider
                .span_after_last(span_before_consts, "}"),
            Tuple(..) => context
                .snippet_provider
                .span_after_last(span_before_consts, ")"),
            Unit => variant.ident.span.hi(),
        };
        mk_sp(span_before_consts.lo(), hi)
    } else {
        variant.span
    }
}

fn format_struct(
    context: &RewriteContext<'_>,
    struct_parts: &StructParts<'_>,
    offset: Indent,
    one_line_width: Option<usize>,
) -> Option<String> {
    match struct_parts.def {
        ast::VariantData::Unit => format_unit_struct(context, struct_parts, offset),
        ast::VariantData::Tuple(fields) => {
            format_tuple_struct(context, struct_parts, fields, offset)
        }
        ast::VariantData::Struct { fields, .. } => {
            format_struct_struct(context, struct_parts, fields, offset, one_line_width)
        }
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "the port keeps the functions of the original"
)]
pub(crate) fn format_trait(
    context: &RewriteContext<'_>,
    item: &ast::Item,
    trait_: &ast::Trait,
    offset: Indent,
) -> RewriteResult {
    let ast::Trait {
        ref impl_restriction,
        constness,
        is_auto,
        safety,
        ident,
        ref generics,
        ref bounds,
        ref items,
    } = *trait_;

    let mut result = String::with_capacity(128);
    let header = format!(
        "{}{}{}{}{}trait ",
        format_visibility(context, &item.vis),
        format_impl_restriction(context, impl_restriction),
        format_constness(constness),
        format_safety(safety),
        format_auto(is_auto),
    );
    result.push_str(&header);

    let body_lo = context.snippet_provider.span_after(item.span, "{");

    let shape = Shape::indented(offset, context.config).offset_left(result.len(), item.span)?;
    let generics_str = rewrite_generics(context, rewrite_ident(context, ident), generics, shape)?;
    result.push_str(&generics_str);

    if let Some(last_bound) = bounds.last() {
        let source_ident = context.snippet(ident.span);
        let ident_hi = context.snippet_provider.span_after(item.span, source_ident);
        let bound_hi = last_bound.span().hi();
        let snippet = context.snippet(mk_sp(ident_hi, bound_hi));
        if contains_comment(snippet) {
            return Err(RewriteError::Unknown);
        }

        result = rewrite_assign_rhs_with(
            context,
            result + ":",
            bounds,
            shape,
            &RhsAssignKind::Bounds,
            RhsTactics::ForceNextLineWithoutIndent,
        )?;
    }

    if generics.where_clause.predicates.is_empty() {
        let item_snippet = context.snippet(item.span);
        if let Some(lo) = item_snippet.find('/') {
            let comment_hi = if generics.params.is_empty() {
                body_lo - BytePos(1)
            } else {
                generics.span.lo() - BytePos(1)
            };
            let comment_lo = item.span.lo() + BytePos::from_usize(lo);
            if comment_lo < comment_hi {
                match recover_missing_comment_in_span(
                    mk_sp(comment_lo, comment_hi),
                    Shape::indented(offset, context.config),
                    context,
                    last_line_width(&result, context.config.tab_spaces()),
                ) {
                    Ok(ref missing_comment) if !missing_comment.is_empty() => {
                        result.push_str(missing_comment);
                    }
                    _ => (),
                }
            }
        }
    } else {
        let where_on_new_line = context.config.indent_style() != IndentStyle::Block;

        let where_budget = context.budget(last_line_width(&result, context.config.tab_spaces()));
        let pos_before_where = bounds
            .last()
            .map_or(generics.where_clause.span.lo(), |bound| bound.span().hi());
        let option = WhereClauseOption::snuggled(&generics_str, context.config.tab_spaces());
        let where_clause_str = rewrite_where_clause(
            context,
            &generics.where_clause,
            context.config.brace_style(),
            Shape::legacy(where_budget, offset.block_only()),
            where_on_new_line,
            "{",
            None,
            pos_before_where,
            option,
        )?;

        if !where_clause_str.contains('\n')
            && last_line_width(&result, context.config.tab_spaces())
                .plus(where_clause_str.len())
                .plus(offset.width())
                > context.config.comment_width()
        {
            let width = offset
                .block_indent
                .plus(context.config.tab_spaces())
                .checked_sub(1)
                .unwrap_or_else(|| {
                    bug::report();
                    0
                });
            let where_indent = Indent::new(0, width);
            result.push_str(&where_indent.to_string_with_newline(context.config));
        }
        result.push_str(&where_clause_str);
    }

    let block_span = mk_sp(generics.where_clause.span.hi(), item.span.hi());
    let snippet = context.snippet(block_span);
    let open_pos = snippet.find_uncommented("{").unknown_error()?.plus(1);

    match context.config.brace_style() {
        _ if last_line_contains_single_line_comment(&result)
            || last_line_width(&result, context.config.tab_spaces()).plus(2)
                > context.budget(offset.width()) =>
        {
            result.push_str(&offset.to_string_with_newline(context.config));
        }
        _ if context.config.empty_item_single_line()
            && items.is_empty()
            && !result.contains('\n')
            && !contains_comment(snippet.cut(open_pos..)) =>
        {
            result.push_str(" {}");
            return Ok(result);
        }
        BraceStyle::AlwaysNextLine => {
            result.push_str(&offset.to_string_with_newline(context.config));
        }
        BraceStyle::PreferSameLine => result.push(' '),
        BraceStyle::SameLineWhere => {
            if result.contains('\n')
                || (!generics.where_clause.predicates.is_empty() && !items.is_empty())
            {
                result.push_str(&offset.to_string_with_newline(context.config));
            } else {
                result.push(' ');
            }
        }
    }
    result.push('{');

    let outer_indent_str = offset.block_only().to_string_with_newline(context.config);

    if !items.is_empty() || contains_comment(snippet.cut(open_pos..)) {
        let mut visitor = FmtVisitor::from_context(context);
        visitor.block_indent = offset.block_only().block_indent(context.config);
        visitor.last_pos = block_span.lo() + BytePos::from_usize(open_pos);

        for item in items {
            visitor.visit_trait_item(item);
        }

        visitor.format_missing(item.span.hi() - BytePos(1));

        let inner_indent_str = visitor.block_indent.to_string_with_newline(context.config);

        result.push_str(&inner_indent_str);
        result.push_str(visitor.buffer.trim());
        result.push_str(&outer_indent_str);
    } else if result.contains('\n') {
        result.push_str(&outer_indent_str);
    }

    result.push('}');
    Ok(result)
}

pub(crate) struct TraitAliasBounds<'a> {
    generic_bounds: &'a ast::GenericBounds,
    generics: &'a ast::Generics,
}

impl Rewrite for TraitAliasBounds<'_> {
    fn rewrite(&self, context: &RewriteContext<'_>, shape: Shape) -> Option<String> {
        self.rewrite_result(context, shape).ok()
    }

    fn rewrite_result(&self, context: &RewriteContext<'_>, shape: Shape) -> RewriteResult {
        let generic_bounds_str = self.generic_bounds.rewrite_result(context, shape)?;

        let mut option = WhereClauseOption::new(true, WhereClauseSpace::None);
        option.allow_single_line();

        let where_str = rewrite_where_clause(
            context,
            &self.generics.where_clause,
            context.config.brace_style(),
            shape,
            false,
            ";",
            None,
            self.generics.where_clause.span.lo(),
            option,
        )?;

        let fits_single_line = !generic_bounds_str.contains('\n')
            && !where_str.contains('\n')
            && generic_bounds_str.len().plus(where_str.len()) < shape.width;
        let space = if generic_bounds_str.is_empty() || where_str.is_empty() {
            Cow::from("")
        } else if fits_single_line {
            Cow::from(" ")
        } else {
            shape.indent.to_string_with_newline(context.config)
        };

        Ok(format!("{generic_bounds_str}{space}{where_str}"))
    }
}

pub(crate) fn format_trait_alias(
    context: &RewriteContext<'_>,
    ta: &ast::TraitAlias,
    vis: &ast::Visibility,
    span: Span,
    shape: Shape,
) -> RewriteResult {
    let alias = rewrite_ident(context, ta.ident);
    let g_shape = shape.offset_left(6, span)?.sub_width(2, span)?;
    let generics_str = rewrite_generics(context, alias, &ta.generics, g_shape)?;
    let vis_str = format_visibility(context, vis);
    let constness = format_constness(ta.constness);
    let lhs = format!("{vis_str}{constness}trait {generics_str} =");
    let trait_alias_bounds = TraitAliasBounds {
        generic_bounds: &ta.bounds,
        generics: &ta.generics,
    };
    let result = rewrite_assign_rhs(
        context,
        lhs,
        &trait_alias_bounds,
        &RhsAssignKind::Bounds,
        shape.sub_width(1, ta.generics.span)?,
    )?;
    Ok(result + ";")
}

fn format_unit_struct(
    context: &RewriteContext<'_>,
    p: &StructParts<'_>,
    offset: Indent,
) -> Option<String> {
    let header_str = format_header(context, p.prefix, p.ident, p.vis, offset);
    let generics_str = if let Some(generics) = p.generics {
        let hi = context.snippet_provider.span_before_last(p.span, ";");
        format_generics(
            context,
            generics,
            context.config.brace_style(),
            BracePos::None,
            offset,
            mk_sp(p.ident.span.hi(), hi),
            last_line_width(&header_str, context.config.tab_spaces()),
        )?
    } else {
        String::new()
    };
    Some(format!("{header_str}{generics_str};"))
}

pub(crate) fn format_struct_struct(
    context: &RewriteContext<'_>,
    struct_parts: &StructParts<'_>,
    fields: &[ast::FieldDef],
    offset: Indent,
    one_line_width: Option<usize>,
) -> Option<String> {
    let mut result = String::with_capacity(1024);
    let span = struct_parts.span;

    let header_str = struct_parts.format_header(context, offset);
    result.push_str(&header_str);

    let header_hi = struct_parts.ident.span.hi();
    let body_lo = if let Some(generics) = struct_parts.generics {
        let span = span.with_lo(generics.where_clause.span.hi());
        context.snippet_provider.span_after(span, "{")
    } else {
        context.snippet_provider.span_after(span, "{")
    };

    let generics_str = if let Some(g) = struct_parts.generics {
        format_generics(
            context,
            g,
            context.config.brace_style(),
            if fields.is_empty() {
                BracePos::ForceSameLine
            } else {
                BracePos::Auto
            },
            offset,
            mk_sp(header_hi, body_lo),
            last_line_width(&result, context.config.tab_spaces()),
        )?
    } else {
        let overhead = if fields.is_empty() { 3 } else { 2 };
        if (context.config.brace_style() == BraceStyle::AlwaysNextLine && !fields.is_empty())
            || context.config.max_width() < overhead.plus(result.len())
        {
            format!("\n{}{{", offset.block_only().to_string(context.config))
        } else {
            " {".to_owned()
        }
    };
    let overhead = usize::from(fields.is_empty());
    let total_width = result.len().plus(generics_str.len()).plus(overhead);
    if !generics_str.is_empty()
        && !generics_str.contains('\n')
        && total_width > context.config.max_width()
    {
        result.push('\n');
        result.push_str(&offset.to_string(context.config));
        result.push_str(generics_str.trim_start());
    } else {
        result.push_str(&generics_str);
    }

    if fields.is_empty() {
        let inner_span = mk_sp(body_lo, span.hi() - BytePos(1));
        format_empty_struct_or_tuple(context, inner_span, offset, &mut result, "", "}");
        return Some(result);
    }

    let one_line_budget = context.budget(result.len().plus(3).plus(offset.width()));
    let one_line_budget =
        one_line_width.map_or(0, |one_line_width| min(one_line_width, one_line_budget));

    let items_str = rewrite_with_alignment(
        fields,
        context,
        Shape::indented(offset.block_indent(context.config), context.config).sub_width_opt(1)?,
        mk_sp(body_lo, span.hi()),
        one_line_budget,
    )?;

    if !items_str.contains('\n')
        && !result.contains('\n')
        && items_str.len() <= one_line_budget
        && !last_line_contains_single_line_comment(&items_str)
    {
        Some(format!("{result} {items_str} }}"))
    } else {
        Some(format!(
            "{}\n{}{}\n{}}}",
            result,
            offset
                .block_indent(context.config)
                .to_string(context.config),
            items_str,
            offset.to_string(context.config)
        ))
    }
}

fn get_bytepos_after_visibility(vis: &ast::Visibility, default_span: Span) -> BytePos {
    match vis.kind {
        ast::VisibilityKind::Restricted { .. } => vis.span.hi(),
        _ => default_span.lo(),
    }
}

pub(crate) fn format_empty_struct_or_tuple(
    context: &RewriteContext<'_>,
    span: Span,
    offset: Indent,
    result: &mut String,
    opener: &str,
    closer: &str,
) {
    let used_width =
        last_line_used_width(result, offset.width(), context.config.tab_spaces()).plus(3);
    if used_width > context.config.max_width() {
        result.push_str(&offset.to_string_with_newline(context.config));
    }
    result.push_str(opener);

    let shape = Shape::indented(offset.block_indent(context.config), context.config);
    match rewrite_missing_comment(span, shape, context) {
        Ok(ref s) if s.is_empty() => (),
        Ok(ref s) => {
            let is_multi_line = !is_single_line(s);
            if is_multi_line || first_line_contains_single_line_comment(s) {
                let nested_indent_str = offset
                    .block_indent(context.config)
                    .to_string_with_newline(context.config);
                result.push_str(&nested_indent_str);
            }
            result.push_str(s);
            if is_multi_line || last_line_contains_single_line_comment(s) {
                result.push_str(&offset.to_string_with_newline(context.config));
            }
        }
        Err(_) => result.push_str(context.snippet(span)),
    }
    result.push_str(closer);
}

fn format_tuple_struct(
    context: &RewriteContext<'_>,
    struct_parts: &StructParts<'_>,
    fields: &[ast::FieldDef],
    offset: Indent,
) -> Option<String> {
    let mut result = String::with_capacity(1024);
    let span = struct_parts.span;

    let header_str = struct_parts.format_header(context, offset);
    result.push_str(&header_str);

    let body_lo = if let Some(first_field) = fields.first() {
        first_field.span.lo()
    } else {
        let lo = get_bytepos_after_visibility(struct_parts.vis, span);
        context
            .snippet_provider
            .span_after(mk_sp(lo, span.hi()), "(")
    };
    let body_hi = if let Some(last_field) = fields.last() {
        let last_arg_span = last_field.span;
        context
            .snippet_provider
            .opt_span_after(mk_sp(last_arg_span.hi(), span.hi()), ")")
            .unwrap_or_else(|| last_arg_span.hi())
    } else {
        context
            .snippet_provider
            .span_after(mk_sp(body_lo, span.hi()), ")")
    };

    let where_clause_str = match struct_parts.generics {
        Some(generics) => {
            let budget = context.budget(last_line_width(&header_str, context.config.tab_spaces()));
            let shape = Shape::legacy(budget, offset);
            let generics_str = rewrite_generics(context, "", generics, shape).ok()?;
            result.push_str(&generics_str);

            let where_budget =
                context.budget(last_line_width(&result, context.config.tab_spaces()));
            let option = WhereClauseOption::new(true, WhereClauseSpace::Newline);
            rewrite_where_clause(
                context,
                &generics.where_clause,
                context.config.brace_style(),
                Shape::legacy(where_budget, offset.block_only()),
                false,
                ";",
                None,
                body_hi,
                option,
            )
            .ok()?
        }
        None => String::new(),
    };

    if fields.is_empty() {
        let body_hi = context
            .snippet_provider
            .span_before(mk_sp(body_lo, span.hi()), ")");
        let inner_span = mk_sp(body_lo, body_hi);
        format_empty_struct_or_tuple(context, inner_span, offset, &mut result, "(", ")");
    } else {
        let lo = if let Some(generics) = struct_parts.generics {
            generics.span.hi()
        } else {
            struct_parts.ident.span.hi()
        };
        let shape = Shape::indented(offset, context.config).sub_width_opt(1)?;
        result = overflow::rewrite_with_parens(
            context,
            &result,
            fields.iter(),
            shape,
            mk_sp(lo, span.hi()),
            context.config.fn_call_width(),
            None,
        )
        .ok()?;
    }

    if !where_clause_str.is_empty()
        && !where_clause_str.contains('\n')
        && (result.contains('\n')
            || offset
                .block_indent
                .plus(result.len())
                .plus(where_clause_str.len())
                .plus(1)
                > context.config.max_width())
    {
        let alignment = context
            .config
            .tab_spaces()
            .checked_sub(1)
            .unwrap_or_else(|| {
                bug::refuse("`tab_spaces` is 0");
                0
            });
        result.push('\n');
        result.push_str(&(offset.block_only() + alignment).to_string(context.config));
    }
    result.push_str(&where_clause_str);

    Some(result)
}

#[derive(Clone, Copy)]
pub(crate) enum ItemVisitorKind {
    Item,
    AssocTraitItem,
    AssocImplItem,
    ForeignItem,
}

struct TyAliasRewriteInfo<'c, 'g>(
    &'c RewriteContext<'c>,
    Indent,
    &'g ast::Generics,
    &'g ast::WhereClause,
    Ident,
    Span,
);

pub(crate) fn rewrite_type_alias(
    ty_alias_kind: &ast::TyAlias,
    vis: &ast::Visibility,
    context: &RewriteContext<'_>,
    indent: Indent,
    visitor_kind: ItemVisitorKind,
    span: Span,
) -> RewriteResult {
    use ItemVisitorKind::{AssocImplItem, AssocTraitItem, ForeignItem, Item};

    let ast::TyAlias {
        defaultness,
        ident,
        ref generics,
        ref bounds,
        ref ty,
        ref after_where_clause,
    } = *ty_alias_kind;
    let ty_opt = ty.as_ref();
    let rhs_hi = ty
        .as_ref()
        .map_or(generics.where_clause.span.hi(), |ty| ty.span.hi());
    let rw_info = &TyAliasRewriteInfo(context, indent, generics, after_where_clause, ident, span);
    let op_ty = opaque_ty(ty.as_deref());
    match (visitor_kind, &op_ty) {
        (Item | AssocTraitItem | ForeignItem, Some(op_bounds)) => {
            let op = OpaqueType { bounds: op_bounds };
            rewrite_ty(rw_info, Some(bounds), Some(&op), rhs_hi, vis, defaultness)
        }
        (Item | AssocTraitItem | ForeignItem, None) => {
            rewrite_ty(rw_info, Some(bounds), ty_opt, rhs_hi, vis, defaultness)
        }
        (AssocImplItem, _) => {
            if let Some(op_bounds) = op_ty {
                let op = OpaqueType { bounds: op_bounds };
                rewrite_ty(
                    rw_info,
                    Some(bounds),
                    Some(&op),
                    rhs_hi,
                    &DEFAULT_VISIBILITY,
                    defaultness,
                )
            } else {
                rewrite_ty(rw_info, Some(bounds), ty_opt, rhs_hi, vis, defaultness)
            }
        }
    }
}

fn rewrite_ty<R: Rewrite>(
    rw_info: &TyAliasRewriteInfo<'_, '_>,
    generic_bounds_opt: Option<&ast::GenericBounds>,
    rhs: Option<&R>,
    rhs_hi: BytePos,
    vis: &ast::Visibility,
    defaultness: ast::Defaultness,
) -> RewriteResult {
    let mut result = String::with_capacity(128);
    let TyAliasRewriteInfo(context, indent, generics, after_where_clause, name, span) = *rw_info;
    result.push_str(&format_visibility(context, vis));
    result.push_str(format_defaultness(defaultness));
    result.push_str("type ");
    let ident_str = rewrite_ident(context, name);

    if generics.params.is_empty() {
        result.push_str(ident_str);
    } else {
        let g_shape = Shape::indented(indent, context.config);
        let g_shape = g_shape
            .offset_left(result.len(), span)?
            .sub_width(2, span)?;
        let generics_str = rewrite_generics(context, ident_str, generics, g_shape)?;
        result.push_str(&generics_str);
    }

    if let Some(bounds) = generic_bounds_opt
        && !bounds.is_empty()
    {
        let shape = Shape::indented(indent, context.config);
        let shape = shape.offset_left(result.len().plus(2), span)?;
        let type_bounds = bounds
            .rewrite_result(context, shape)
            .map(|s| format!(": {s}"))?;
        result.push_str(&type_bounds);
    }

    let where_budget = context.budget(last_line_width(&result, context.config.tab_spaces()));
    let mut option = WhereClauseOption::snuggled(&result, context.config.tab_spaces());
    if rhs.is_none() {
        option.suppress_comma();
    }
    let before_where_clause_str = rewrite_where_clause(
        context,
        &generics.where_clause,
        context.config.brace_style(),
        Shape::legacy(where_budget, indent),
        false,
        "=",
        None,
        generics.span.hi(),
        option,
    )?;
    result.push_str(&before_where_clause_str);

    let mut result = if let Some(ty) = rhs {
        if !generics.where_clause.predicates.is_empty() {
            result.push_str(&indent.to_string_with_newline(context.config));
        } else if !after_where_clause.predicates.is_empty() {
            result.push_str(
                &indent
                    .block_indent(context.config)
                    .to_string_with_newline(context.config),
            );
        } else {
            result.push(' ');
        }

        let comment_span = context
            .snippet_provider
            .opt_span_before(span, "=")
            .map(|op_lo| mk_sp(generics.where_clause.span.hi(), op_lo));

        let lhs = match comment_span {
            Some(comment_span) if contains_comment(context.snippet(comment_span)) => {
                let comment_shape = if generics.where_clause.predicates.is_empty() {
                    let shape = Shape::indented(indent, context.config);
                    shape.block_left(context.config.tab_spaces(), span)?
                } else {
                    Shape::indented(indent, context.config)
                };

                combine_strs_with_missing_comments(
                    context,
                    result.trim_end(),
                    "=",
                    comment_span,
                    comment_shape,
                    true,
                )?
            }
            _ => format!("{result}="),
        };

        let shape = Shape::indented(indent, context.config);
        let shape = if after_where_clause.predicates.is_empty() {
            Shape::indented(indent, context.config).sub_width(1, span)?
        } else {
            shape
        };
        rewrite_assign_rhs(context, lhs, ty, &RhsAssignKind::Ty, shape)?
    } else {
        result
    };

    if !after_where_clause.predicates.is_empty() {
        let option = WhereClauseOption::new(true, WhereClauseSpace::Newline);
        let after_where_clause_str = rewrite_where_clause(
            context,
            after_where_clause,
            context.config.brace_style(),
            Shape::indented(indent, context.config),
            false,
            ";",
            None,
            rhs_hi,
            option,
        )?;
        result.push_str(&after_where_clause_str);
    }

    result += ";";
    Ok(result)
}

fn type_annotation_spacing(config: &Config) -> (&str, &str) {
    (
        if config.space_before_colon() { " " } else { "" },
        if config.space_after_colon() { " " } else { "" },
    )
}

pub(crate) fn rewrite_struct_field_prefix(
    context: &RewriteContext<'_>,
    field: &ast::FieldDef,
) -> String {
    let vis = format_visibility(context, &field.vis);
    let mut_restriction = field
        .mut_restriction()
        .map_or_else(String::new, |restriction| {
            format_mut_restriction(context, restriction)
        });
    let safety = format_safety(field.safety());
    let type_annotation_spacing = type_annotation_spacing(context.config);
    match field.ident {
        Some(name) => format!(
            "{vis}{mut_restriction}{safety}{}{}:",
            rewrite_ident(context, name),
            type_annotation_spacing.0
        ),
        None => format!("{vis}{mut_restriction}{safety}"),
    }
}

impl Rewrite for ast::FieldDef {
    fn rewrite(&self, context: &RewriteContext<'_>, shape: Shape) -> Option<String> {
        self.rewrite_result(context, shape).ok()
    }

    fn rewrite_result(&self, context: &RewriteContext<'_>, shape: Shape) -> RewriteResult {
        rewrite_struct_field(context, self, shape, 0)
    }
}

pub(crate) fn rewrite_struct_field(
    context: &RewriteContext<'_>,
    field: &ast::FieldDef,
    shape: Shape,
    lhs_max_width: usize,
) -> RewriteResult {
    if field.default_value().is_some() {
        return Err(RewriteError::Unknown);
    }

    if contains_skip(&field.attrs) {
        return Ok(context.snippet(field.span()).to_owned());
    }

    let type_annotation_spacing = type_annotation_spacing(context.config);
    let prefix = rewrite_struct_field_prefix(context, field);

    let attrs_str = field.attrs.rewrite_result(context, shape)?;
    let attrs_extendable = field.ident.is_none() && is_attributes_extendable(&attrs_str);
    let missing_lo = field
        .attrs
        .last()
        .map_or(field.span.lo(), |attr| attr.span.hi());
    let missing_span = mk_sp(missing_lo, field.span.lo());
    let mut spacing = String::from(if field.ident.is_some() {
        type_annotation_spacing.1
    } else {
        ""
    });
    let attr_prefix = combine_strs_with_missing_comments(
        context,
        &attrs_str,
        &prefix,
        missing_span,
        shape,
        attrs_extendable,
    )?;
    let overhead = trimmed_last_line_width(&attr_prefix);
    let lhs_offset = lhs_max_width.saturating_sub(overhead);
    for _ in 0..lhs_offset {
        spacing.push(' ');
    }
    if prefix.is_empty() && !attrs_str.is_empty() && attrs_extendable && spacing.is_empty() {
        spacing.push(' ');
    }

    let orig_ty = shape
        .offset_left_opt(overhead.plus(spacing.len()))
        .and_then(|ty_shape| field.ty.rewrite_result(context, ty_shape).ok());

    if let Some(ref ty) = orig_ty
        && !ty.contains('\n')
        && !contains_comment(context.snippet(missing_span))
    {
        return Ok(attr_prefix + &spacing + ty);
    }

    let is_prefix_empty = prefix.is_empty();
    let field_str = rewrite_assign_rhs(context, prefix, &*field.ty, &RhsAssignKind::Ty, shape)?;
    let field_str = if is_prefix_empty {
        field_str.trim_start()
    } else {
        &field_str
    };
    combine_strs_with_missing_comments(context, &attrs_str, field_str, missing_span, shape, false)
}

pub(crate) struct StaticParts<'a> {
    prefix: &'a str,
    safety: ast::Safety,
    vis: &'a ast::Visibility,
    ident: Ident,
    generics: Option<&'a ast::Generics>,
    ty: &'a ast::Ty,
    mutability: ast::Mutability,
    expr_opt: Option<&'a ast::Expr>,
    defaultness: Option<ast::Defaultness>,
    span: Span,
}

impl<'a> StaticParts<'a> {
    pub(crate) fn from_static(item: &'a ast::Item, s: &'a ast::StaticItem) -> Self {
        StaticParts {
            prefix: "static",
            safety: s.safety,
            vis: &item.vis,
            ident: s.ident,
            generics: None,
            ty: &s.ty,
            mutability: s.mutability,
            expr_opt: s.expr.as_deref(),
            defaultness: None,
            span: item.span,
        }
    }

    pub(crate) fn from_const(c: &'a ast::ConstItem, vis: &'a ast::Visibility, span: Span) -> Self {
        StaticParts {
            prefix: "const",
            safety: ast::Safety::Default,
            vis,
            ident: c.ident,
            generics: Some(&c.generics),
            ty: &c.ty,
            mutability: ast::Mutability::Not,
            expr_opt: c.body.as_deref(),
            defaultness: Some(c.defaultness),
            span,
        }
    }
}

fn rewrite_static(
    context: &RewriteContext<'_>,
    static_parts: &StaticParts<'_>,
    offset: Indent,
) -> Option<String> {
    if static_parts
        .generics
        .is_some_and(|g| !g.where_clause.is_empty())
    {
        return None;
    }
    let generics = static_parts
        .generics
        .and_then(|g| {
            format_generics(
                context,
                g,
                context.config.brace_style(),
                BracePos::None,
                offset,
                mk_sp(static_parts.ident.span.hi(), static_parts.ty.span.lo()),
                offset.block_indent,
            )
        })
        .map_or(String::new(), |x| x.clone());
    let colon = colon_spaces(context.config);
    let mut prefix = format!(
        "{}{}{}{} {}{}{}{}",
        format_visibility(context, static_parts.vis),
        static_parts.defaultness.map_or("", format_defaultness),
        format_safety(static_parts.safety),
        static_parts.prefix,
        format_mutability(static_parts.mutability),
        rewrite_ident(context, static_parts.ident),
        generics,
        colon
    );

    let ty_shape = Shape::indented(offset.block_only(), context.config)
        .offset_left_opt(last_line_width(&prefix, context.config.tab_spaces()).plus(2))?;
    let ty_str = if let Some(ty_str) = static_parts.ty.rewrite(context, ty_shape) {
        ty_str
    } else {
        if prefix.ends_with(' ') {
            prefix.pop();
        }
        let nested_indent = offset.block_indent(context.config);
        let nested_shape = Shape::indented(nested_indent, context.config);
        let ty_str = static_parts.ty.rewrite(context, nested_shape)?;
        format!(
            "{}{}",
            nested_indent.to_string_with_newline(context.config),
            ty_str
        )
    };

    if let Some(expr) = static_parts.expr_opt {
        let comments_lo = context.snippet_provider.span_after(static_parts.span, "=");
        let expr_lo = expr.span.lo();
        let comments_span = mk_sp(comments_lo, expr_lo);

        let lhs = format!("{prefix}{ty_str} =");

        let remaining_width = context.budget(offset.block_indent.plus(1));
        rewrite_assign_rhs_with_comments(
            context,
            &lhs,
            expr,
            Shape::legacy(remaining_width, offset.block_only()),
            &RhsAssignKind::Expr,
            RhsTactics::Default,
            comments_span,
            true,
        )
        .ok()
        .map(|res| recover_comment_removed(res, static_parts.span, context))
        .map(|s| if s.ends_with(';') { s } else { s + ";" })
    } else {
        Some(format!("{prefix}{ty_str};"))
    }
}

struct OpaqueType<'a> {
    bounds: &'a ast::GenericBounds,
}

impl Rewrite for OpaqueType<'_> {
    fn rewrite(&self, context: &RewriteContext<'_>, shape: Shape) -> Option<String> {
        let shape = shape.offset_left_opt(5)?;
        self.bounds
            .rewrite(context, shape)
            .map(|s| format!("impl {s}"))
    }
}

impl Rewrite for ast::FnRetTy {
    fn rewrite(&self, context: &RewriteContext<'_>, shape: Shape) -> Option<String> {
        self.rewrite_result(context, shape).ok()
    }

    fn rewrite_result(&self, context: &RewriteContext<'_>, shape: Shape) -> RewriteResult {
        match *self {
            ast::FnRetTy::Default(_) => Ok(String::new()),
            ast::FnRetTy::Ty(ref ty) => {
                let arrow_width = "-> ".len();
                if context.config.style_edition() <= StyleEdition::Edition2021
                    || context.config.indent_style() == IndentStyle::Visual
                {
                    let inner_width = shape
                        .width
                        .checked_sub(arrow_width)
                        .max_width_error(shape.width, self.span())?;
                    return ty
                        .rewrite_result(
                            context,
                            Shape::legacy(inner_width, shape.indent + arrow_width),
                        )
                        .map(|r| format!("-> {r}"));
                }

                let shape = shape.offset_left(arrow_width, self.span())?;

                ty.rewrite_result(context, shape).map(|s| format!("-> {s}"))
            }
        }
    }
}

fn is_empty_infer(ty: &ast::Ty, pat_span: Span) -> bool {
    match ty.kind {
        ast::TyKind::Infer => ty.span.hi() == pat_span.hi(),
        _ => false,
    }
}

fn get_missing_param_comments(
    context: &RewriteContext<'_>,
    pat_span: Span,
    ty_span: Span,
    shape: Shape,
) -> (String, String) {
    let missing_comment_span = mk_sp(pat_span.hi(), ty_span.lo());

    let span_before_colon = {
        let missing_comment_span_hi = context
            .snippet_provider
            .span_before(missing_comment_span, ":");
        mk_sp(pat_span.hi(), missing_comment_span_hi)
    };
    let span_after_colon = {
        let missing_comment_span_lo = context
            .snippet_provider
            .span_after(missing_comment_span, ":");
        mk_sp(missing_comment_span_lo, ty_span.lo())
    };

    let comment_before_colon = rewrite_missing_comment(span_before_colon, shape, context)
        .ok()
        .filter(|comment| !comment.is_empty())
        .map_or(String::new(), |comment| format!(" {comment}"));
    let comment_after_colon = rewrite_missing_comment(span_after_colon, shape, context)
        .ok()
        .filter(|comment| !comment.is_empty())
        .map_or(String::new(), |comment| format!("{comment} "));
    (comment_before_colon, comment_after_colon)
}

impl Rewrite for ast::Param {
    fn rewrite(&self, context: &RewriteContext<'_>, shape: Shape) -> Option<String> {
        self.rewrite_result(context, shape).ok()
    }

    fn rewrite_result(&self, context: &RewriteContext<'_>, shape: Shape) -> RewriteResult {
        let param_attrs_result = self
            .attrs
            .rewrite_result(context, Shape::legacy(shape.width, shape.indent))?;
        let (span, has_multiple_attr_lines, has_doc_comments) =
            if let Some(attr) = self.attrs.last() {
                (
                    mk_sp(attr.span.hi(), self.pat.span.lo()),
                    param_attrs_result.contains('\n'),
                    self.attrs.iter().any(ast::Attribute::is_doc_comment),
                )
            } else {
                (mk_sp(self.span.lo(), self.span.lo()), false, false)
            };

        if let Some(ref explicit_self) = self.to_self() {
            rewrite_explicit_self(
                context,
                explicit_self,
                &param_attrs_result,
                span,
                shape,
                has_multiple_attr_lines,
            )
        } else if is_named_param(self) {
            let param_name = &self
                .pat
                .rewrite_result(context, Shape::legacy(shape.width, shape.indent))?;
            let mut result = combine_strs_with_missing_comments(
                context,
                &param_attrs_result,
                param_name,
                span,
                shape,
                !has_multiple_attr_lines && !has_doc_comments,
            )?;

            if !is_empty_infer(&self.ty, self.pat.span) {
                let (before_comment, after_comment) =
                    get_missing_param_comments(context, self.pat.span, self.ty.span, shape);
                result.push_str(&before_comment);
                result.push_str(colon_spaces(context.config));
                result.push_str(&after_comment);
                let overhead = last_line_width(&result, context.config.tab_spaces());
                let max_width = shape
                    .width
                    .checked_sub(overhead)
                    .max_width_error(shape.width, self.span())?;
                if let Ok(ty_str) = self
                    .ty
                    .rewrite_result(context, Shape::legacy(max_width, shape.indent))
                {
                    result.push_str(&ty_str);
                } else {
                    let prev_str = if param_attrs_result.is_empty() {
                        param_attrs_result
                    } else {
                        format!(
                            "{param_attrs_result}{}",
                            shape.to_string_with_newline(context.config)
                        )
                    };

                    result = combine_strs_with_missing_comments(
                        context,
                        &prev_str,
                        param_name,
                        span,
                        shape,
                        !has_multiple_attr_lines,
                    )?;
                    result.push_str(&before_comment);
                    result.push_str(colon_spaces(context.config));
                    result.push_str(&after_comment);
                    let overhead = last_line_width(&result, context.config.tab_spaces());
                    let max_width = shape
                        .width
                        .checked_sub(overhead)
                        .max_width_error(shape.width, self.span())?;
                    let ty_str = self
                        .ty
                        .rewrite_result(context, Shape::legacy(max_width, shape.indent))?;
                    result.push_str(&ty_str);
                }
            }

            Ok(result)
        } else {
            combine_strs_with_missing_comments(
                context,
                &param_attrs_result,
                &self.ty.rewrite_result(context, shape)?,
                span,
                shape,
                !has_multiple_attr_lines && !has_doc_comments,
            )
        }
    }
}

fn rewrite_opt_lifetime(
    context: &RewriteContext<'_>,
    lifetime: Option<ast::Lifetime>,
) -> RewriteResult {
    let Some(l) = lifetime else {
        return Ok(String::new());
    };
    let mut result = l.rewrite_result(
        context,
        Shape::legacy(context.config.max_width(), Indent::empty()),
    )?;
    result.push(' ');
    Ok(result)
}

fn rewrite_explicit_self(
    context: &RewriteContext<'_>,
    explicit_self: &ast::ExplicitSelf,
    param_attrs: &str,
    span: Span,
    shape: Shape,
    has_multiple_attr_lines: bool,
) -> RewriteResult {
    let self_str = match explicit_self.node {
        ast::SelfKind::Region(lt, m) => {
            let mut_str = format_mutability(m);
            let lifetime_str = rewrite_opt_lifetime(context, lt)?;
            format!("&{lifetime_str}{mut_str}self")
        }
        ast::SelfKind::Pinned(lt, m) => {
            let mut_str = format_pinned_mutability(m);
            let lifetime_str = rewrite_opt_lifetime(context, lt)?;
            format!("&{lifetime_str}pin {mut_str} self")
        }
        ast::SelfKind::Explicit(ref ty, mutability) => {
            let type_str = ty.rewrite_result(
                context,
                Shape::legacy(context.config.max_width(), Indent::empty()),
            )?;
            format!("{}self: {}", format_mutability(mutability), type_str)
        }
        ast::SelfKind::Value(mutability) => format!("{}self", format_mutability(mutability)),
    };
    combine_strs_with_missing_comments(
        context,
        param_attrs,
        &self_str,
        span,
        shape,
        !has_multiple_attr_lines,
    )
}

pub(crate) fn span_lo_for_param(param: &ast::Param) -> BytePos {
    if let Some(attr) = param.attrs.first() {
        attr.span.lo()
    } else if is_named_param(param) {
        param.pat.span.lo()
    } else {
        param.ty.span.lo()
    }
}

pub(crate) fn span_hi_for_param(context: &RewriteContext<'_>, param: &ast::Param) -> BytePos {
    match param.ty.kind {
        ast::TyKind::Infer if context.snippet(param.ty.span) == "_" => param.ty.span.hi(),
        ast::TyKind::Infer if is_named_param(param) => param.pat.span.hi(),
        _ => param.ty.span.hi(),
    }
}

pub(crate) fn is_named_param(param: &ast::Param) -> bool {
    !matches!(param.pat.kind, ast::PatKind::Missing)
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum FnBraceStyle {
    SameLine,
    NextLine,
    None,
}

#[expect(
    clippy::too_many_lines,
    reason = "the port keeps the functions of the original"
)]
fn rewrite_fn_base(
    context: &RewriteContext<'_>,
    indent: Indent,
    name: Ident,
    fn_sig: &FnSig<'_>,
    span: Span,
    fn_brace_style: FnBraceStyle,
) -> Result<(String, bool, bool), RewriteError> {
    let mut force_new_line_for_brace = false;

    let where_clause = &fn_sig.generics.where_clause;

    let mut result = String::with_capacity(1024);
    result.push_str(&fn_sig.to_str(context));

    result.push_str("fn ");

    let overhead = if let FnBraceStyle::SameLine = fn_brace_style {
        4
    } else {
        2
    };
    let used_width = last_line_used_width(&result, indent.width(), context.config.tab_spaces());
    let one_line_budget = context.budget(used_width.plus(overhead));
    let shape = Shape {
        width: one_line_budget,
        indent,
        offset: used_width,
    };
    let fd = fn_sig.decl;
    let generics_str = rewrite_generics(
        context,
        rewrite_ident(context, name),
        fn_sig.generics,
        shape,
    )?;
    result.push_str(&generics_str);

    let snuggle_angle_bracket = generics_str
        .lines()
        .last()
        .is_some_and(|l| l.trim_start().len() == 1);

    let ret_str = fd
        .output
        .rewrite_result(context, Shape::indented(indent, context.config))?;

    let multi_line_ret_str = ret_str.contains('\n');
    let ret_str_len = if multi_line_ret_str { 0 } else { ret_str.len() };

    let (one_line_budget, multi_line_budget, mut param_indent) = compute_budgets_for_params(
        context,
        &result,
        indent,
        ret_str_len,
        fn_brace_style,
        multi_line_ret_str,
    );

    result.push('(');
    if one_line_budget == 0
        && !snuggle_angle_bracket
        && context.config.indent_style() == IndentStyle::Visual
    {
        result.push_str(&param_indent.to_string_with_newline(context.config));
    }

    let params_end = if let Some(last_param) = fd.inputs.last() {
        let last_span = mk_sp(last_param.span().hi(), span.hi());
        context.snippet_provider.span_after(last_span, ")")
    } else {
        context
            .snippet_provider
            .span_after(mk_sp(fn_sig.generics.span.hi(), span.hi()), ")")
    };
    let params_span = mk_sp(
        context
            .snippet_provider
            .span_after(mk_sp(fn_sig.generics.span.hi(), span.hi()), "("),
        params_end,
    );
    let param_str = rewrite_params(
        context,
        &fd.inputs,
        one_line_budget,
        multi_line_budget,
        indent,
        param_indent,
        params_span,
        fd.c_variadic(),
    )?;

    let put_params_in_block = match context.config.indent_style() {
        IndentStyle::Block => param_str.contains('\n') || param_str.len() > one_line_budget,
        IndentStyle::Visual => false,
    } && !fd.inputs.is_empty();

    let mut params_last_line_contains_comment = false;
    let mut no_params_and_over_max_width = false;

    if put_params_in_block {
        param_indent = indent.block_indent(context.config);
        result.push_str(&param_indent.to_string_with_newline(context.config));
        result.push_str(&param_str);
        result.push_str(&indent.to_string_with_newline(context.config));
        result.push(')');
    } else {
        result.push_str(&param_str);
        let used_width = last_line_used_width(&result, indent.width(), context.config.tab_spaces())
            .plus(first_line_width(&ret_str));
        let closing_paren_overflow_max_width =
            fd.inputs.is_empty() && used_width.plus(1) > context.config.max_width();
        params_last_line_contains_comment = param_str
            .lines()
            .last()
            .is_some_and(|last_line| last_line.contains("//"));

        if context.config.style_edition() >= StyleEdition::Edition2024 {
            if params_last_line_contains_comment {
                result.push_str(&indent.to_string_with_newline(context.config));
                result.push(')');
                no_params_and_over_max_width = true;
            } else if closing_paren_overflow_max_width {
                result.push(')');
                result.push_str(&indent.to_string_with_newline(context.config));
                no_params_and_over_max_width = true;
            } else {
                result.push(')');
            }
        } else {
            if closing_paren_overflow_max_width || params_last_line_contains_comment {
                result.push_str(&indent.to_string_with_newline(context.config));
            }
            result.push(')');
        }
    }

    if let ast::FnRetTy::Ty(..) = fd.output {
        let ret_should_indent = match context.config.indent_style() {
            IndentStyle::Block if put_params_in_block || fd.inputs.is_empty() => false,
            _ if params_last_line_contains_comment => false,
            _ if result.contains('\n') || multi_line_ret_str => true,
            _ => {
                let mut sig_length = result.len().plus(indent.width()).plus(ret_str_len).plus(1);

                if where_clause.predicates.is_empty() {
                    sig_length = sig_length.plus(2);
                }

                sig_length > context.config.max_width()
            }
        };
        let ret_shape = if ret_should_indent {
            if context.config.style_edition() <= StyleEdition::Edition2021
                || context.config.indent_style() == IndentStyle::Visual
            {
                let indent = if param_str.is_empty() {
                    force_new_line_for_brace = true;
                    indent + 4
                } else {
                    param_indent
                };

                result.push_str(&indent.to_string_with_newline(context.config));
                Shape::indented(indent, context.config)
            } else {
                let mut ret_shape = Shape::indented(indent, context.config);
                if param_str.is_empty() {
                    force_new_line_for_brace = true;
                    ret_shape = if context.use_block_indent() {
                        ret_shape.offset_left_opt(4).unwrap_or(ret_shape)
                    } else {
                        ret_shape.indent = ret_shape.indent + 4;
                        ret_shape
                    };
                }

                result.push_str(&ret_shape.indent.to_string_with_newline(context.config));
                ret_shape
            }
        } else {
            if context.config.style_edition() >= StyleEdition::Edition2024 {
                if !param_str.is_empty() || !no_params_and_over_max_width {
                    result.push(' ');
                }
            } else {
                result.push(' ');
            }

            let ret_shape = Shape::indented(indent, context.config);
            ret_shape
                .offset_left_opt(last_line_width(&result, context.config.tab_spaces()))
                .unwrap_or(ret_shape)
        };

        let exceeds_max_width = last_line_width(&result, context.config.tab_spaces())
            .plus(ret_str_len)
            > context.config.max_width();

        if multi_line_ret_str
            || ret_should_indent
            || (context.config.style_edition() >= StyleEdition::Edition2027 && exceeds_max_width)
        {
            let ret_str = fd.output.rewrite_result(context, ret_shape)?;
            result.push_str(&ret_str);
        } else {
            result.push_str(&ret_str);
        }

        let snippet_lo = fd.output.span().hi();
        if where_clause.predicates.is_empty() {
            let snippet_hi = span.hi();
            let snippet = context.snippet(mk_sp(snippet_lo, snippet_hi));
            let original_starts_with_newline = snippet
                .find(|c| c != ' ')
                .is_some_and(|i| starts_with_newline(snippet.cut(i..)));
            let original_ends_with_newline = snippet
                .rfind(|c| c != ' ')
                .is_some_and(|i| snippet.cut(i..).ends_with('\n'));
            let snippet = snippet.trim();
            if !snippet.is_empty() {
                result.push(if original_starts_with_newline {
                    '\n'
                } else {
                    ' '
                });
                result.push_str(snippet);
                if original_ends_with_newline {
                    force_new_line_for_brace = true;
                }
            }
        }
    }

    let pos_before_where = match fd.output {
        ast::FnRetTy::Default(..) => params_span.hi(),
        ast::FnRetTy::Ty(ref ty) => ty.span.hi(),
    };

    let is_params_multi_lined = param_str.contains('\n');

    let space = if put_params_in_block && ret_str.is_empty() {
        WhereClauseSpace::Space
    } else {
        WhereClauseSpace::Newline
    };
    let mut option = WhereClauseOption::new(fn_brace_style == FnBraceStyle::None, space);
    if is_params_multi_lined {
        option.veto_single_line();
    }
    let where_clause_str = rewrite_where_clause(
        context,
        where_clause,
        context.config.brace_style(),
        Shape::indented(indent, context.config),
        true,
        "{",
        Some(span.hi()),
        pos_before_where,
        option,
    )?;
    if where_clause_str.is_empty()
        && let ast::FnRetTy::Default(ret_span) = fd.output
    {
        match recover_missing_comment_in_span(
            mk_sp(ret_span.lo(), span.hi()),
            shape,
            context,
            last_line_width(&result, context.config.tab_spaces()),
        ) {
            Ok(ref missing_comment) if !missing_comment.is_empty() => {
                result.push_str(missing_comment);
                force_new_line_for_brace = true;
            }
            _ => (),
        }
    }

    result.push_str(&where_clause_str);

    let ends_with_comment = last_line_contains_single_line_comment(&result);
    force_new_line_for_brace |= ends_with_comment;
    force_new_line_for_brace |=
        is_params_multi_lined && context.config.where_single_line() && !where_clause_str.is_empty();
    Ok((result, ends_with_comment, force_new_line_for_brace))
}

#[derive(Copy, Clone)]
enum WhereClauseSpace {
    Space,
    Newline,
    None,
}

#[derive(Copy, Clone)]
struct WhereClauseOption {
    suppress_comma: bool,
    snuggle: WhereClauseSpace,
    allow_single_line: bool,
    veto_single_line: bool,
}

impl WhereClauseOption {
    fn new(suppress_comma: bool, snuggle: WhereClauseSpace) -> WhereClauseOption {
        WhereClauseOption {
            suppress_comma,
            snuggle,
            allow_single_line: false,
            veto_single_line: false,
        }
    }

    fn snuggled(current: &str, tab_spaces: usize) -> WhereClauseOption {
        WhereClauseOption {
            suppress_comma: false,
            snuggle: if last_line_width(current, tab_spaces) == 1 {
                WhereClauseSpace::Space
            } else {
                WhereClauseSpace::Newline
            },
            allow_single_line: false,
            veto_single_line: false,
        }
    }

    fn suppress_comma(&mut self) {
        self.suppress_comma = true;
    }

    fn allow_single_line(&mut self) {
        self.allow_single_line = true;
    }

    fn snuggle(&mut self) {
        self.snuggle = WhereClauseSpace::Space;
    }

    fn veto_single_line(&mut self) {
        self.veto_single_line = true;
    }
}

fn rewrite_params(
    context: &RewriteContext<'_>,
    params: &[ast::Param],
    one_line_budget: usize,
    multi_line_budget: usize,
    indent: Indent,
    param_indent: Indent,
    span: Span,
    variadic: bool,
) -> RewriteResult {
    if params.is_empty() {
        let comment = context
            .snippet(mk_sp(span.lo(), span.hi() - BytePos(1)))
            .trim();
        return Ok(comment.to_owned());
    }
    let param_items: Vec<_> = itemize_list(
        context.snippet_provider,
        params.iter(),
        ")",
        ",",
        |param| span_lo_for_param(param),
        |param| param.ty.span.hi(),
        |param| {
            param
                .rewrite_result(context, Shape::legacy(multi_line_budget, param_indent))
                .or_else(|_| Ok(context.snippet(param.span()).to_owned()))
        },
        span.lo(),
        span.hi(),
        false,
    )
    .collect();

    let tactic = definitive_tactic(
        &param_items,
        context
            .config
            .fn_params_layout()
            .to_list_tactic(context.config.style_edition(), param_items.len()),
        Separator::Comma,
        one_line_budget,
    );
    let budget = match tactic {
        DefinitiveListTactic::Horizontal => one_line_budget,
        _ => multi_line_budget,
    };
    let indent = match context.config.indent_style() {
        IndentStyle::Block => indent.block_indent(context.config),
        IndentStyle::Visual => param_indent,
    };
    let trailing_separator = if variadic {
        SeparatorTactic::Never
    } else {
        match context.config.indent_style() {
            IndentStyle::Block => context.config.trailing_comma(),
            IndentStyle::Visual => SeparatorTactic::Never,
        }
    };
    let fmt = ListFormatting::new(Shape::legacy(budget, indent), context.config)
        .tactic(tactic)
        .trailing_separator(trailing_separator)
        .ends_with_newline(tactic.ends_with_newline(context.config.indent_style()))
        .preserve_newline(true);
    write_list(&param_items, &fmt)
}

fn compute_budgets_for_params(
    context: &RewriteContext<'_>,
    result: &str,
    indent: Indent,
    ret_str_len: usize,
    fn_brace_style: FnBraceStyle,
    force_vertical_layout: bool,
) -> (usize, usize, Indent) {
    if !result.contains('\n') && !force_vertical_layout {
        let overhead = if ret_str_len == 0 { 2 } else { 3 };
        let mut used_space = indent
            .width()
            .plus(result.len())
            .plus(ret_str_len)
            .plus(overhead);
        match fn_brace_style {
            FnBraceStyle::None => used_space = used_space.plus(1),
            FnBraceStyle::SameLine => used_space = used_space.plus(2),
            FnBraceStyle::NextLine => (),
        }
        let one_line_budget = context.budget(used_space);

        if one_line_budget > 0 {
            let (indent, multi_line_budget) = match context.config.indent_style() {
                IndentStyle::Block => {
                    let indent = indent.block_indent(context.config);
                    (indent, context.budget(indent.width().plus(1)))
                }
                IndentStyle::Visual => {
                    let indent = indent + result.len() + 1;
                    let multi_line_overhead = (match fn_brace_style {
                        FnBraceStyle::SameLine => 4,
                        _ => 2,
                    })
                    .plus(indent.width());
                    (indent, context.budget(multi_line_overhead))
                }
            };

            return (one_line_budget, multi_line_budget, indent);
        }
    }

    let new_indent = indent.block_indent(context.config);
    let used_space = match context.config.indent_style() {
        IndentStyle::Block => new_indent.width().plus(1),
        IndentStyle::Visual => new_indent
            .width()
            .plus(if ret_str_len == 0 { 1 } else { 3 }),
    };
    (0, context.budget(used_space), new_indent)
}

fn newline_for_brace(config: &Config, where_clause: &ast::WhereClause) -> FnBraceStyle {
    let predicate_count = where_clause.predicates.len();

    if config.where_single_line() && predicate_count == 1 {
        return FnBraceStyle::SameLine;
    }
    let brace_style = config.brace_style();

    let use_next_line = brace_style == BraceStyle::AlwaysNextLine
        || (brace_style == BraceStyle::SameLineWhere && predicate_count > 0);
    if use_next_line {
        FnBraceStyle::NextLine
    } else {
        FnBraceStyle::SameLine
    }
}

fn rewrite_generics(
    context: &RewriteContext<'_>,
    ident: &str,
    generics: &ast::Generics,
    shape: Shape,
) -> RewriteResult {
    if generics.params.is_empty() {
        return Ok(ident.to_owned());
    }

    let params = generics.params.iter();
    overflow::rewrite_with_angle_brackets(context, ident, params, shape, generics.span)
}

fn generics_shape_from_config(
    config: &Config,
    shape: Shape,
    offset: usize,
    span: Span,
) -> Result<Shape, ExceedsMaxWidthError> {
    match config.indent_style() {
        IndentStyle::Visual => shape
            .visual_indent(offset.plus(1))
            .sub_width(offset.plus(2), span),
        IndentStyle::Block => shape
            .block()
            .block_indent(config.tab_spaces())
            .with_max_width(config)
            .sub_width(1, span),
    }
}

fn rewrite_where_clause_rfc_style(
    context: &RewriteContext<'_>,
    predicates: &[ast::WherePredicate],
    where_span: Span,
    shape: Shape,
    terminator: &str,
    span_end: Option<BytePos>,
    span_end_before_where: BytePos,
    where_clause_option: WhereClauseOption,
) -> RewriteResult {
    let (where_keyword, allow_single_line) = rewrite_where_keyword(
        context,
        predicates,
        where_span,
        shape,
        span_end_before_where,
        where_clause_option,
    )?;

    let clause_shape = shape
        .block()
        .with_max_width(context.config)
        .block_left(context.config.tab_spaces(), where_span)?
        .sub_width(1, where_span)?;
    let force_single_line = context.config.where_single_line()
        && predicates.len() == 1
        && !where_clause_option.veto_single_line;

    let preds_str = rewrite_bounds_on_where_clause(
        context,
        predicates,
        clause_shape,
        terminator,
        span_end,
        where_clause_option,
        force_single_line,
    )?;

    let clause_sep =
        if allow_single_line && !preds_str.contains('\n') && preds_str.len().plus(6) <= shape.width
            || force_single_line
        {
            Cow::from(" ")
        } else {
            clause_shape.indent.to_string_with_newline(context.config)
        };

    Ok(format!("{where_keyword}{clause_sep}{preds_str}"))
}

fn rewrite_where_keyword(
    context: &RewriteContext<'_>,
    predicates: &[ast::WherePredicate],
    where_span: Span,
    shape: Shape,
    span_end_before_where: BytePos,
    where_clause_option: WhereClauseOption,
) -> Result<(String, bool), RewriteError> {
    let block_shape = shape.block().with_max_width(context.config);
    let clause_shape = block_shape
        .block_left(context.config.tab_spaces(), where_span)?
        .sub_width(1, where_span)?;

    let comment_separator = |comment: &str, shape: Shape| {
        if comment.is_empty() {
            Cow::from("")
        } else {
            shape.indent.to_string_with_newline(context.config)
        }
    };

    let (span_before, span_after) =
        missing_span_before_after_where(span_end_before_where, predicates, where_span);
    let (comment_before, comment_after) =
        rewrite_comments_before_after_where(context, span_before, span_after, shape)?;

    let starting_newline = match where_clause_option.snuggle {
        WhereClauseSpace::Space if comment_before.is_empty() => Cow::from(" "),
        WhereClauseSpace::None => Cow::from(""),
        _ => block_shape.indent.to_string_with_newline(context.config),
    };

    let newline_before_where = comment_separator(&comment_before, shape);
    let newline_after_where = comment_separator(&comment_after, clause_shape);
    let result = format!(
        "{starting_newline}{comment_before}{newline_before_where}where\
{newline_after_where}{comment_after}"
    );
    let allow_single_line = where_clause_option.allow_single_line
        && comment_before.is_empty()
        && comment_after.is_empty();

    Ok((result, allow_single_line))
}

fn rewrite_bounds_on_where_clause(
    context: &RewriteContext<'_>,
    predicates: &[ast::WherePredicate],
    shape: Shape,
    terminator: &str,
    span_end: Option<BytePos>,
    where_clause_option: WhereClauseOption,
    force_single_line: bool,
) -> RewriteResult {
    let ([first, .., last] | [first @ last]) = predicates else {
        return Ok(String::new());
    };
    let span_start = first.span().lo();
    let end_of_preds = last.span().hi();
    let span_end = span_end.unwrap_or(end_of_preds);
    let items = itemize_list(
        context.snippet_provider,
        predicates.iter(),
        terminator,
        ",",
        |pred| pred.span().lo(),
        |pred| pred.span().hi(),
        |pred| pred.rewrite_result(context, shape),
        span_start,
        span_end,
        false,
    );
    let comma_tactic = if where_clause_option.suppress_comma || force_single_line {
        SeparatorTactic::Never
    } else {
        context.config.trailing_comma()
    };

    let shape_tactic = if force_single_line {
        DefinitiveListTactic::Horizontal
    } else {
        DefinitiveListTactic::Vertical
    };

    let preserve_newline = context.config.style_edition() <= StyleEdition::Edition2021;

    let fmt = ListFormatting::new(shape, context.config)
        .tactic(shape_tactic)
        .trailing_separator(comma_tactic)
        .preserve_newline(preserve_newline);
    write_list(&items.collect::<Vec<_>>(), &fmt)
}

fn rewrite_where_clause(
    context: &RewriteContext<'_>,
    where_clause: &ast::WhereClause,
    brace_style: BraceStyle,
    shape: Shape,
    on_new_line: bool,
    terminator: &str,
    span_end: Option<BytePos>,
    span_end_before_where: BytePos,
    where_clause_option: WhereClauseOption,
) -> RewriteResult {
    let ast::WhereClause {
        ref predicates,
        span: where_span,
        has_where_token: _,
    } = *where_clause;

    let ([first, .., last] | [first @ last]) = predicates.as_slice() else {
        return Ok(String::new());
    };

    if context.config.indent_style() == IndentStyle::Block {
        return rewrite_where_clause_rfc_style(
            context,
            predicates,
            where_span,
            shape,
            terminator,
            span_end,
            span_end_before_where,
            where_clause_option,
        );
    }

    let extra_indent = Indent::new(context.config.tab_spaces(), 0);

    let offset = match context.config.indent_style() {
        IndentStyle::Block => shape.indent + extra_indent.block_indent(context.config),
        IndentStyle::Visual => shape.indent + extra_indent + 6,
    };

    let budget = context.config.max_width().wrapping_sub(offset.width());
    let span_start = first.span().lo();
    let end_of_preds = last.span().hi();
    let span_end = span_end.unwrap_or(end_of_preds);
    let items = itemize_list(
        context.snippet_provider,
        predicates.iter(),
        terminator,
        ",",
        |pred| pred.span().lo(),
        |pred| pred.span().hi(),
        |pred| pred.rewrite_result(context, Shape::legacy(budget, offset)),
        span_start,
        span_end,
        false,
    );
    let item_vec = items.collect::<Vec<_>>();
    let tactic = definitive_tactic(&item_vec, ListTactic::Vertical, Separator::Comma, budget);

    let mut comma_tactic = context.config.trailing_comma();
    if comma_tactic == SeparatorTactic::Vertical || where_clause_option.suppress_comma {
        comma_tactic = SeparatorTactic::Never;
    }

    let fmt = ListFormatting::new(Shape::legacy(budget, offset), context.config)
        .tactic(tactic)
        .trailing_separator(comma_tactic)
        .ends_with_newline(tactic.ends_with_newline(context.config.indent_style()))
        .preserve_newline(true);
    let preds_str = write_list(&item_vec, &fmt)?;

    let end_length = if terminator == "{" {
        match brace_style {
            BraceStyle::AlwaysNextLine | BraceStyle::SameLineWhere => 0,
            BraceStyle::PreferSameLine => 2,
        }
    } else if terminator == "=" {
        2
    } else {
        terminator.len()
    };
    if on_new_line
        || preds_str.contains('\n')
        || shape
            .indent
            .width()
            .plus(" where ".len())
            .plus(preds_str.len())
            .plus(end_length)
            > shape.width
    {
        Ok(format!(
            "\n{}where {}",
            (shape.indent + extra_indent).to_string(context.config),
            preds_str
        ))
    } else {
        Ok(format!(" where {preds_str}"))
    }
}

fn missing_span_before_after_where(
    before_item_span_end: BytePos,
    predicates: &[ast::WherePredicate],
    where_span: Span,
) -> (Span, Span) {
    let missing_span_before = mk_sp(before_item_span_end, where_span.lo());
    let pos_after_where = where_span.lo() + BytePos(5);
    let first_pred_lo = predicates
        .first()
        .map_or(pos_after_where, |pred| pred.span().lo());
    let missing_span_after = mk_sp(pos_after_where, first_pred_lo);
    (missing_span_before, missing_span_after)
}

fn rewrite_comments_before_after_where(
    context: &RewriteContext<'_>,
    span_before_where: Span,
    span_after_where: Span,
    shape: Shape,
) -> Result<(String, String), RewriteError> {
    let before_comment = rewrite_missing_comment(span_before_where, shape, context)?;
    let after_comment = rewrite_missing_comment(
        span_after_where,
        shape.block_indent(context.config.tab_spaces()),
        context,
    )?;
    Ok((before_comment, after_comment))
}

fn format_header(
    context: &RewriteContext<'_>,
    item_name: &str,
    ident: Ident,
    vis: &ast::Visibility,
    offset: Indent,
) -> String {
    let mut result = String::with_capacity(128);
    let shape = Shape::indented(offset, context.config);

    result.push_str(format_visibility(context, vis).trim());

    let after_vis = vis.span.hi();
    if let Some(before_item_name) = context
        .snippet_provider
        .opt_span_before(mk_sp(vis.span.lo(), ident.span.hi()), item_name.trim())
    {
        let missing_span = mk_sp(after_vis, before_item_name);
        if let Ok(result_with_comment) = combine_strs_with_missing_comments(
            context,
            &result,
            item_name,
            missing_span,
            shape,
            true,
        ) {
            result = result_with_comment;
        }
    }

    result.push_str(rewrite_ident(context, ident));

    result
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum BracePos {
    None,
    Auto,
    ForceSameLine,
}

fn format_generics(
    context: &RewriteContext<'_>,
    generics: &ast::Generics,
    brace_style: BraceStyle,
    brace_pos: BracePos,
    offset: Indent,
    span: Span,
    used_width: usize,
) -> Option<String> {
    let shape = Shape::legacy(
        context.budget(used_width.saturating_add(offset.width())),
        offset,
    );
    let mut result = rewrite_generics(context, "", generics, shape).ok()?;

    let span_end_before_where = if generics.params.is_empty() {
        span.lo()
    } else {
        generics.span.hi()
    };
    let (same_line_brace, missed_comments) = if generics.where_clause.predicates.is_empty() {
        (
            brace_pos == BracePos::ForceSameLine
                || (result.contains('\n') && brace_style == BraceStyle::PreferSameLine
                    || brace_style != BraceStyle::AlwaysNextLine)
                || trimmed_last_line_width(&result) == 1,
            rewrite_missing_comment(
                mk_sp(
                    span_end_before_where,
                    if brace_pos == BracePos::None {
                        span.hi()
                    } else {
                        context.snippet_provider.span_before_last(span, "{")
                    },
                ),
                shape,
                context,
            )
            .ok(),
        )
    } else {
        let budget = context.budget(last_line_used_width(
            &result,
            offset.width(),
            context.config.tab_spaces(),
        ));
        let mut option = WhereClauseOption::snuggled(&result, context.config.tab_spaces());
        if brace_pos == BracePos::None {
            option.suppress_comma = true;
        }
        let where_clause_str = rewrite_where_clause(
            context,
            &generics.where_clause,
            brace_style,
            Shape::legacy(budget, offset.block_only()),
            true,
            "{",
            Some(span.hi()),
            span_end_before_where,
            option,
        )
        .ok()?;
        result.push_str(&where_clause_str);
        (
            brace_pos == BracePos::ForceSameLine || brace_style == BraceStyle::PreferSameLine,
            None,
        )
    };
    let missed_line_comments = missed_comments
        .filter(|missed_comments| !missed_comments.is_empty())
        .is_some_and(|missed_comments| {
            let is_block = is_last_comment_block(&missed_comments);
            let sep = if is_block { " " } else { "\n" };
            result.push_str(sep);
            result.push_str(&missed_comments);
            !is_block
        });
    if brace_pos == BracePos::None {
        return Some(result);
    }
    let total_used_width = last_line_used_width(&result, used_width, context.config.tab_spaces());
    let remaining_budget = context.budget(total_used_width);
    let overhead = if brace_pos == BracePos::ForceSameLine {
        3
    } else {
        2
    };
    let forbid_same_line_brace = missed_line_comments || overhead > remaining_budget;
    if !forbid_same_line_brace && same_line_brace {
        result.push(' ');
    } else {
        result.push('\n');
        result.push_str(&offset.block_only().to_string(context.config));
    }
    result.push('{');

    Some(result)
}

impl Rewrite for ast::ForeignItem {
    fn rewrite(&self, context: &RewriteContext<'_>, shape: Shape) -> Option<String> {
        self.rewrite_result(context, shape).ok()
    }

    fn rewrite_result(&self, context: &RewriteContext<'_>, shape: Shape) -> RewriteResult {
        let attrs_str = self.attrs.rewrite_result(context, shape)?;
        let span = mk_sp(self.span.lo(), self.span.hi() - BytePos(1));

        let item_str = match self.kind {
            ast::ForeignItemKind::Fn(ref fn_kind) => {
                let ast::Fn {
                    defaultness,
                    ref sig,
                    ident,
                    ref generics,
                    ref body,
                    ..
                } = **fn_kind;
                if let Some(body) = body {
                    let mut visitor = FmtVisitor::from_context(context);
                    visitor.block_indent = shape.indent;
                    visitor.last_pos = self.span.lo();
                    let inner_attrs = inner_attributes(&self.attrs);
                    visitor.visit_fn(&self.vis, fn_kind, body, self.span, Some(&inner_attrs));
                    Ok(visitor.buffer.clone())
                } else {
                    rewrite_fn_base(
                        context,
                        shape.indent,
                        ident,
                        &FnSig::from_method_sig(sig, generics, &self.vis, defaultness),
                        span,
                        FnBraceStyle::None,
                    )
                    .map(|(s, _, _)| format!("{s};"))
                }
            }
            ast::ForeignItemKind::Static(ref static_foreign_item) => {
                let vis = format_visibility(context, &self.vis);
                let safety = format_safety(static_foreign_item.safety);
                let mut_str = format_mutability(static_foreign_item.mutability);
                let prefix = format!(
                    "{}{}static {}{}:",
                    vis,
                    safety,
                    mut_str,
                    rewrite_ident(context, static_foreign_item.ident)
                );
                rewrite_assign_rhs(
                    context,
                    prefix,
                    &static_foreign_item.ty,
                    &RhsAssignKind::Ty,
                    shape.sub_width(1, static_foreign_item.ty.span)?,
                )
                .map(|s| s + ";")
            }
            ast::ForeignItemKind::TyAlias(ref ty_alias) => {
                let kind = ItemVisitorKind::ForeignItem;
                rewrite_type_alias(ty_alias, &self.vis, context, shape.indent, kind, self.span)
            }
            ast::ForeignItemKind::MacCall(ref mac) => {
                rewrite_macro(mac, context, shape, MacroPosition::Item)
            }
        }?;

        let missing_lo = self
            .attrs
            .last()
            .map_or(self.span.lo(), |attr| attr.span.hi());
        let missing_span = mk_sp(missing_lo, self.span.lo());
        combine_strs_with_missing_comments(
            context,
            &attrs_str,
            &item_str,
            missing_span,
            shape,
            false,
        )
    }
}

fn rewrite_attrs(
    context: &RewriteContext<'_>,
    item: &ast::Item,
    item_str: &str,
    shape: Shape,
) -> RewriteResult {
    let attrs = filter_inline_attrs(&item.attrs, item.span());
    let attrs_str = attrs.rewrite_result(context, shape)?;

    let missed_lo = attrs.last().map_or(item.span.lo(), |attr| attr.span.hi());
    let missed_span = mk_sp(missed_lo, item.span.lo());

    let allow_extend = if let [attr] = attrs.as_slice() {
        let line_len = attrs_str.len().plus(1).plus(item_str.len());
        !attr.is_doc_comment() && context.config.inline_attribute_width() >= line_len
    } else {
        false
    };

    combine_strs_with_missing_comments(
        context,
        &attrs_str,
        item_str,
        missed_span,
        shape,
        allow_extend,
    )
}

pub(crate) fn rewrite_mod(
    context: &RewriteContext<'_>,
    item: &ast::Item,
    ident: Ident,
    attrs_shape: Shape,
) -> RewriteResult {
    let mut result = String::with_capacity(32);
    result.push_str(&format_visibility(context, &item.vis));
    result.push_str("mod ");
    result.push_str(rewrite_ident(context, ident));
    result.push(';');
    rewrite_attrs(context, item, &result, attrs_shape)
}

pub(crate) fn rewrite_extern_crate(
    context: &RewriteContext<'_>,
    item: &ast::Item,
    attrs_shape: Shape,
) -> RewriteResult {
    if !is_extern_crate(item) {
        bug::report();
    }
    let new_str = context.snippet(item.span);
    let item_str = if contains_comment(new_str) {
        new_str.to_owned()
    } else {
        let no_whitespace = &new_str.split_whitespace().collect::<Vec<&str>>().join(" ");
        String::from(&*static_regex!(r"\s;").replace(no_whitespace, ";"))
    };
    rewrite_attrs(context, item, &item_str, attrs_shape)
}

pub(crate) fn is_mod_decl(item: &ast::Item) -> bool {
    !matches!(
        item.kind,
        ast::ItemKind::Mod(_, _, ast::ModKind::Loaded(..))
    )
}

pub(crate) fn is_use_item(item: &ast::Item) -> bool {
    matches!(item.kind, ast::ItemKind::Use(_))
}

pub(crate) fn is_extern_crate(item: &ast::Item) -> bool {
    matches!(item.kind, ast::ItemKind::ExternCrate(..))
}
