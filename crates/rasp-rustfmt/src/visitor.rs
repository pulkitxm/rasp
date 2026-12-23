/*! Ported from `src/tools/rustfmt/src/visitor.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use crate::count::Count;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::attr::{
    filter_inline_attrs, get_attrs_from_stmt, get_span_without_attrs, rewrite_attributes,
};
use crate::bug::{self, Cut};
use crate::comment::{
    CodeCharKind, CommentCodeSlices, contains_comment, recover_comment_removed, rewrite_comment,
};
use crate::config::{BraceStyle, Config, Edition, StyleEdition};
use crate::formatting::FormatReport;
use crate::items::{
    FnBraceStyle, FnSig, ItemVisitorKind, StaticParts, StructParts, format_impl, format_trait,
    format_trait_alias, is_mod_decl, is_use_item, rewrite_extern_crate, rewrite_type_alias,
};
use crate::macros::{MacroPosition, macro_style, rewrite_macro, rewrite_macro_def};
use crate::memo::Memo;
use crate::rewrite::{Rewrite, RewriteContext};
use crate::shape::{Indent, Shape};
use crate::skip::SkipContext;
use crate::source_map::SnippetProvider;
use crate::spanned::Spanned;
use crate::stmt::Stmt;
use crate::syntax::ast::{self, token::Delimiter};
use crate::syntax::span::{BytePos, Ident, Span};
use crate::utils::{
    self, contains_skip, count_newlines, format_safety, inner_attributes, last_line_width, mk_sp,
    ptr_vec_to_ref_vec, rewrite_ident, starts_with_newline,
};
use crate::verify::changed_token;

#[expect(
    clippy::struct_excessive_bools,
    reason = "the port keeps the fields of the original"
)]
pub(crate) struct FmtVisitor<'a> {
    parent_context: Option<&'a RewriteContext<'a>>,
    pub(crate) buffer: String,
    pub(crate) last_pos: BytePos,
    pub(crate) block_indent: Indent,
    pub(crate) config: &'a Config,
    pub(crate) is_if_else_block: bool,
    pub(crate) is_loop_block: bool,
    pub(crate) snippet_provider: &'a SnippetProvider,
    pub(crate) line_number: usize,
    pub(crate) skipped_range: Rc<RefCell<Vec<(usize, usize)>>>,
    memo: Rc<Memo>,
    pub(crate) macro_rewrite_failure: bool,
    pub(crate) report: FormatReport,
    pub(crate) skip_context: SkipContext,
    pub(crate) is_macro_def: bool,
}

impl Drop for FmtVisitor<'_> {
    fn drop(&mut self) {
        if let Some(ctx) = self.parent_context
            && self.macro_rewrite_failure
        {
            ctx.macro_rewrite_failure.replace(true);
        }
    }
}

impl<'b, 'a: 'b> FmtVisitor<'a> {
    fn set_parent_context(&mut self, context: &'a RewriteContext<'_>) {
        self.parent_context = Some(context);
    }

    pub(crate) fn shape(&self) -> Shape {
        Shape::indented(self.block_indent, self.config)
    }

    fn next_span(&self, hi: BytePos) -> Span {
        mk_sp(self.last_pos, hi)
    }

    fn visit_stmt(&mut self, stmt: &Stmt<'_>, include_empty_semi: bool) {
        if !bug::enter() {
            return;
        }
        if stmt.is_empty() {
            let snippet = self.snippet(mk_sp(self.last_pos, stmt.span().lo()));
            let original_starts_with_newline = snippet
                .find(|c| c != ' ')
                .is_some_and(|i| starts_with_newline(snippet.cut(i..)));
            let snippet = snippet.trim();
            if !snippet.is_empty() {
                if include_empty_semi {
                    self.format_missing(stmt.span().hi());
                } else {
                    if original_starts_with_newline {
                        self.push_str("\n");
                    }

                    self.push_str(&self.block_indent.to_string(self.config));
                    self.push_str(snippet);
                }
            } else if include_empty_semi {
                self.push_str(";");
            }
            self.last_pos = stmt.span().hi();
            return;
        }

        match stmt.as_ast_node().kind {
            ast::StmtKind::Item(ref item) => {
                self.visit_item(item);
                self.last_pos = stmt.span().hi();
            }
            ast::StmtKind::Let(..) | ast::StmtKind::Expr(..) | ast::StmtKind::Semi(..) => {
                let attrs = get_attrs_from_stmt(stmt.as_ast_node());
                if contains_skip(attrs) {
                    self.push_skipped_with_span(
                        attrs,
                        stmt.span(),
                        get_span_without_attrs(stmt.as_ast_node()),
                    );
                } else {
                    let shape = self.shape();
                    let rewrite = self.with_context(|ctx| stmt.rewrite(ctx, shape));
                    self.push_rewrite(stmt.span(), rewrite);
                }
            }
            ast::StmtKind::MacCall(ref mac_stmt) => {
                if self.visit_attrs(&mac_stmt.attrs, ast::AttrStyle::Outer) {
                    self.push_skipped_with_span(
                        &mac_stmt.attrs,
                        stmt.span(),
                        get_span_without_attrs(stmt.as_ast_node()),
                    );
                } else {
                    self.visit_mac(&mac_stmt.mac, MacroPosition::Statement);
                }
                self.format_missing(stmt.span().hi());
            }
            ast::StmtKind::Empty => (),
        }
    }

    fn trim_spaces_after_opening_brace(
        &mut self,
        b: &ast::Block,
        inner_attrs: Option<&[ast::Attribute]>,
    ) {
        if let Some(first_stmt) = b.stmts.first() {
            let hi = inner_attrs
                .and_then(|attrs| inner_attributes(attrs).first().map(|attr| attr.span.lo()))
                .unwrap_or_else(|| first_stmt.span().lo());
            let missing_span = self.next_span(hi);
            let snippet = self.snippet(missing_span);
            let len = CommentCodeSlices::new(snippet)
                .next()
                .and_then(|(kind, _, s)| {
                    if kind == CodeCharKind::Normal {
                        s.rfind('\n')
                    } else {
                        None
                    }
                });
            if let Some(len) = len {
                self.last_pos = self.last_pos + BytePos::from_usize(len);
            }
        }
    }

    pub(crate) fn visit_block(
        &mut self,
        b: &ast::Block,
        inner_attrs: Option<&[ast::Attribute]>,
        has_braces: bool,
    ) {
        if !bug::enter() {
            return;
        }
        let brace_compensation = BytePos(u32::from(has_braces));

        self.last_pos = self.last_pos + brace_compensation;
        self.block_indent = self.block_indent.block_indent(self.config);
        self.push_str("{");
        self.trim_spaces_after_opening_brace(b, inner_attrs);

        if let Some(attrs) = inner_attrs {
            self.visit_attrs(attrs, ast::AttrStyle::Inner);
        }

        self.walk_block_stmts(b);

        if let Some(stmt) = b.stmts.last()
            && self.add_semi_on_last_block_stmt(stmt)
        {
            self.push_str(";");
        }

        let missing_span = self.next_span(b.span.hi() - brace_compensation);
        self.close_block(missing_span, self.unindent_comment_on_closing_brace(b));
        self.last_pos = b.span.hi();
    }

    fn close_block(&mut self, span: Span, unindent_comment: bool) {
        let config = self.config;

        let mut last_hi = span.lo();
        let mut unindented = false;
        let mut prev_ends_with_newline = false;
        let mut extra_newline = false;

        let skip_normal = |s: &str| {
            let trimmed = s.trim();
            trimmed.is_empty() || trimmed.chars().all(|c| c == ';')
        };

        let comment_snippet = self.snippet(span);

        let align_to_right = if unindent_comment && contains_comment(comment_snippet) {
            let first_lines = comment_snippet.split('/').next().unwrap_or("");
            last_line_width(first_lines, config.tab_spaces())
                > last_line_width(comment_snippet, config.tab_spaces())
        } else {
            false
        };

        for (kind, offset, sub_slice) in CommentCodeSlices::new(comment_snippet) {
            match kind {
                CodeCharKind::Comment => {
                    if !unindented && unindent_comment && !align_to_right {
                        unindented = true;
                        self.block_indent = self.block_indent.block_unindent(config);
                    }
                    let span_in_between = mk_sp(last_hi, span.lo() + BytePos::from_usize(offset));
                    let snippet_in_between = self.snippet(span_in_between);
                    let mut comment_on_same_line = !snippet_in_between.contains('\n');

                    let mut comment_shape =
                        Shape::indented(self.block_indent, config).comment(config);
                    if self.config.style_edition() >= StyleEdition::Edition2024
                        && comment_on_same_line
                    {
                        self.push_str(" ");
                        match sub_slice.find('\n') {
                            None => {
                                self.push_str(sub_slice);
                            }
                            Some(offset) if offset.plus(1) == sub_slice.len() => {
                                self.push_str(sub_slice.cut(..offset));
                            }
                            Some(offset) => {
                                let first_line = sub_slice.cut(..offset);
                                self.push_str(first_line);
                                self.push_str(&self.block_indent.to_string_with_newline(config));

                                let other_lines = sub_slice.cut(offset.plus(1)..);
                                let comment_str =
                                    rewrite_comment(other_lines, false, comment_shape, config);
                                match comment_str {
                                    Ok(ref s) => self.push_str(s),
                                    Err(_) => self.push_str(other_lines),
                                }
                            }
                        }
                    } else {
                        if comment_on_same_line {
                            let offset_len = last_line_width(&self.buffer, config.tab_spaces())
                                .saturating_sub(self.block_indent.width())
                                .plus(1);
                            match comment_shape
                                .visual_indent(offset_len)
                                .sub_width_opt(offset_len)
                            {
                                Some(shp) => comment_shape = shp,
                                None => comment_on_same_line = false,
                            }
                        }

                        if comment_on_same_line {
                            self.push_str(" ");
                        } else {
                            if count_newlines(snippet_in_between) >= 2 || extra_newline {
                                self.push_str("\n");
                            }
                            self.push_str(&self.block_indent.to_string_with_newline(config));
                        }

                        let comment_str = rewrite_comment(sub_slice, false, comment_shape, config);
                        match comment_str {
                            Ok(ref s) => self.push_str(s),
                            Err(_) => self.push_str(sub_slice),
                        }
                    }
                }
                CodeCharKind::Normal if skip_normal(sub_slice) => {
                    extra_newline = prev_ends_with_newline && sub_slice.contains('\n');
                    continue;
                }
                CodeCharKind::Normal => {
                    self.push_str(&self.block_indent.to_string_with_newline(config));
                    self.push_str(sub_slice.trim());
                }
            }
            prev_ends_with_newline = sub_slice.ends_with('\n');
            extra_newline = false;
            last_hi = span.lo() + BytePos::from_usize(offset.plus(sub_slice.len()));
        }
        if unindented {
            self.block_indent = self.block_indent.block_indent(self.config);
        }
        self.block_indent = self.block_indent.block_unindent(self.config);
        self.push_str(&self.block_indent.to_string_with_newline(config));
        self.push_str("}");
    }

    fn unindent_comment_on_closing_brace(&self, b: &ast::Block) -> bool {
        self.is_if_else_block && !b.stmts.is_empty()
    }

    pub(crate) fn visit_fn(
        &mut self,
        vis: &ast::Visibility,
        fn_kind: &ast::Fn,
        body: &ast::Block,
        s: Span,
        inner_attrs: Option<&[ast::Attribute]>,
    ) {
        let indent = self.block_indent;
        let rewrite = self.rewrite_fn_before_block(
            indent,
            fn_kind.ident,
            &FnSig::from_fn(fn_kind, vis),
            mk_sp(s.lo(), body.span.lo()),
        );

        if let Some((fn_str, fn_brace_style)) = rewrite {
            self.format_missing_with_indent(s.lo());

            if let Some(rw) = self.single_line_fn(&fn_str, body, inner_attrs) {
                self.push_str(&rw);
                self.last_pos = s.hi();
                return;
            }

            self.push_str(&fn_str);
            match fn_brace_style {
                FnBraceStyle::SameLine => self.push_str(" "),
                FnBraceStyle::NextLine => {
                    self.push_str(&self.block_indent.to_string_with_newline(self.config));
                }
                FnBraceStyle::None => bug::report(),
            }
            self.last_pos = body.span.lo();
        } else {
            self.format_missing(body.span.lo());
        }

        self.visit_block(body, inner_attrs, true);
    }

    #[expect(
        clippy::too_many_lines,
        reason = "the port keeps the functions of the original"
    )]
    pub(crate) fn visit_item(&mut self, item: &ast::Item) {
        if !bug::enter() {
            return;
        }
        let filtered_attrs;
        let mut attrs = &item.attrs;
        let skip_context_saved = self.skip_context.clone();
        self.skip_context.update_with_attrs(attrs);

        let should_visit_node_again = match item.kind {
            ast::ItemKind::Use(..) | ast::ItemKind::ExternCrate(..) => {
                if contains_skip(attrs) {
                    self.push_skipped_with_span(attrs.as_slice(), item.span(), item.span());
                    false
                } else {
                    true
                }
            }
            _ if !is_mod_decl(item) => {
                if self.visit_attrs(&item.attrs, ast::AttrStyle::Outer) {
                    self.push_skipped_with_span(item.attrs.as_slice(), item.span(), item.span());
                    false
                } else {
                    true
                }
            }
            ast::ItemKind::Mod(..) if contains_skip(&item.attrs) => false,
            ast::ItemKind::Mod(..) => {
                filtered_attrs = filter_inline_attrs(&item.attrs, item.span());
                self.visit_attrs(&filtered_attrs, ast::AttrStyle::Outer);
                attrs = &filtered_attrs;
                true
            }
            _ => {
                if self.visit_attrs(&item.attrs, ast::AttrStyle::Outer) {
                    self.push_skipped_with_span(item.attrs.as_slice(), item.span(), item.span());
                    false
                } else {
                    true
                }
            }
        };

        if should_visit_node_again {
            match item.kind {
                ast::ItemKind::Use(ref tree) => self.format_import(item, tree),
                ast::ItemKind::Impl(ref iimpl) => {
                    let block_indent = self.block_indent;
                    let rw = self.with_context(|ctx| format_impl(ctx, item, iimpl, block_indent));
                    self.push_rewrite(item.span, rw.ok());
                }
                ast::ItemKind::Trait(ref trait_kind) => {
                    let block_indent = self.block_indent;
                    let rw =
                        self.with_context(|ctx| format_trait(ctx, item, trait_kind, block_indent));
                    self.push_rewrite(item.span, rw.ok());
                }
                ast::ItemKind::TraitAlias(ref ta) => {
                    let shape = Shape::indented(self.block_indent, self.config);
                    let rw =
                        format_trait_alias(&self.get_context(), ta, &item.vis, item.span, shape);
                    self.push_rewrite(item.span, rw.ok());
                }
                ast::ItemKind::ExternCrate(..) => {
                    let rw = rewrite_extern_crate(&self.get_context(), item, self.shape());
                    let span = attrs
                        .first()
                        .map_or(item.span, |attr| mk_sp(attr.span.lo(), item.span.hi()));
                    self.push_rewrite(span, rw.ok());
                }
                ast::ItemKind::Struct(ident, ref generics, ref def) => {
                    let parts = StructParts::from_item(item, "struct ", ident, generics, def);
                    self.visit_struct(&parts);
                }
                ast::ItemKind::Union(ident, ref generics, ref def) => {
                    let parts = StructParts::from_item(item, "union ", ident, generics, def);
                    self.visit_struct(&parts);
                }
                ast::ItemKind::Enum(ident, ref generics, ref def) => {
                    self.format_missing_with_indent(item.span.lo());
                    self.visit_enum(ident, &item.vis, def, generics, item.span);
                    self.last_pos = item.span.hi();
                }
                ast::ItemKind::Mod(safety, ident, ref mod_kind) => {
                    self.format_missing_with_indent(item.span.lo());
                    self.format_mod(mod_kind, safety, &item.vis, item.span, ident, attrs);
                }
                ast::ItemKind::MacCall(ref mac) => {
                    self.visit_mac(mac, MacroPosition::Item);
                }
                ast::ItemKind::ForeignMod(ref foreign_mod) => {
                    self.format_missing_with_indent(item.span.lo());
                    self.format_foreign_mod(foreign_mod, item.span);
                }
                ast::ItemKind::Static(ref s) => {
                    self.visit_static(&StaticParts::from_static(item, s));
                }
                ast::ItemKind::Const(ref c) => {
                    self.visit_static(&StaticParts::from_const(c, &item.vis, item.span));
                }
                ast::ItemKind::ConstBlock(ast::ConstBlockItem { span, ref block }) => {
                    let context = &self.get_context();
                    let offset = self.block_indent;
                    self.push_rewrite(
                        item.span,
                        block
                            .rewrite(
                                context,
                                Shape::legacy(
                                    context.budget(offset.block_indent),
                                    offset.block_only(),
                                ),
                            )
                            .map(|rhs| {
                                recover_comment_removed(format!("const {rhs}"), span, context)
                            }),
                    );
                }
                ast::ItemKind::Fn(ref fn_kind) => {
                    let ast::Fn {
                        defaultness,
                        ref sig,
                        ident,
                        ref generics,
                        ref body,
                        ..
                    } = **fn_kind;
                    if let Some(body) = body {
                        let inner_attrs = inner_attributes(&item.attrs);
                        self.visit_fn(&item.vis, fn_kind, body, item.span, Some(&inner_attrs));
                    } else {
                        let indent = self.block_indent;
                        let rewrite = self
                            .rewrite_required_fn(
                                indent,
                                ident,
                                sig,
                                &item.vis,
                                generics,
                                defaultness,
                                item.span,
                            )
                            .ok();
                        self.push_rewrite(item.span, rewrite);
                    }
                }
                ast::ItemKind::TyAlias(ref ty_alias) => {
                    use ItemVisitorKind::Item;
                    self.visit_ty_alias_kind(ty_alias, &item.vis, Item, item.span);
                }
                ast::ItemKind::MacroDef(ident, ref def) => {
                    let rewrite = rewrite_macro_def(
                        &self.get_context(),
                        self.shape(),
                        self.block_indent,
                        def,
                        ident,
                        &item.vis,
                        item.span,
                    )
                    .ok()
                    .filter(|rewritten| {
                        let written = self.snippet(item.span);
                        !(written.contains("/**") || written.contains("/*!"))
                            || changed_token(written, rewritten, self.config).is_none()
                    });
                    self.push_rewrite(item.span, rewrite);
                }
                ast::ItemKind::Delegation(..) | ast::ItemKind::DelegationMac(..) => {
                    self.push_rewrite(item.span, None);
                }
            }
        }
        self.skip_context = skip_context_saved;
    }

    fn visit_ty_alias_kind(
        &mut self,
        ty_kind: &ast::TyAlias,
        vis: &ast::Visibility,
        visitor_kind: ItemVisitorKind,
        span: Span,
    ) {
        let rewrite = rewrite_type_alias(
            ty_kind,
            vis,
            &self.get_context(),
            self.block_indent,
            visitor_kind,
            span,
        )
        .ok();
        self.push_rewrite(span, rewrite);
    }

    fn visit_assoc_item(&mut self, ai: &ast::AssocItem, visitor_kind: ItemVisitorKind) {
        if !bug::enter() {
            return;
        }
        let skip_span = ai.span;

        if self.visit_attrs(&ai.attrs, ast::AttrStyle::Outer) {
            self.push_skipped_with_span(ai.attrs.as_slice(), skip_span, skip_span);
            return;
        }

        match (&ai.kind, visitor_kind) {
            (ast::AssocItemKind::Const(c), _) => {
                self.visit_static(&StaticParts::from_const(c, &ai.vis, ai.span));
            }
            (ast::AssocItemKind::Fn(fn_kind), _) => {
                let ast::Fn {
                    defaultness,
                    ref sig,
                    ident: _,
                    ref generics,
                    ref body,
                    ..
                } = **fn_kind;
                if let Some(body) = body {
                    let inner_attrs = inner_attributes(&ai.attrs);
                    self.visit_fn(&ai.vis, fn_kind, body, ai.span, Some(&inner_attrs));
                } else {
                    let indent = self.block_indent;
                    let rewrite = self
                        .rewrite_required_fn(
                            indent,
                            fn_kind.ident,
                            sig,
                            &ai.vis,
                            generics,
                            defaultness,
                            ai.span,
                        )
                        .ok();
                    self.push_rewrite(ai.span, rewrite);
                }
            }
            (ast::AssocItemKind::Type(ty_alias), _) => {
                self.visit_ty_alias_kind(ty_alias, &ai.vis, visitor_kind, ai.span);
            }
            (ast::AssocItemKind::MacCall(mac), _) => {
                self.visit_mac(mac, MacroPosition::Item);
            }
            (ast::AssocItemKind::Delegation(_) | ast::AssocItemKind::DelegationMac(_), _) => {
                self.push_rewrite(ai.span, None);
            }
        }
    }

    pub(crate) fn visit_trait_item(&mut self, ti: &ast::AssocItem) {
        self.visit_assoc_item(ti, ItemVisitorKind::AssocTraitItem);
    }

    pub(crate) fn visit_impl_item(&mut self, ii: &ast::AssocItem) {
        self.visit_assoc_item(ii, ItemVisitorKind::AssocImplItem);
    }

    fn visit_mac(&mut self, mac: &ast::MacCall, pos: MacroPosition) {
        let shape = self.shape().saturating_sub_width(1);
        let rewrite = self.with_context(|ctx| rewrite_macro(mac, ctx, shape, pos).ok());
        let (span, rewrite) = match macro_style(mac, &self.get_context()) {
            Delimiter::Bracket | Delimiter::Parenthesis if MacroPosition::Item == pos => {
                let search_span = mk_sp(mac.span().hi(), self.snippet_provider.end_pos());
                let hi = self.snippet_provider.span_before(search_span, ";");
                let target_span = mk_sp(mac.span().lo(), hi + BytePos(1));
                let rewrite = rewrite.map(|rw| {
                    if rw.ends_with(';') {
                        rw
                    } else {
                        format!("{rw};")
                    }
                });
                (target_span, rewrite)
            }
            _ => (mac.span(), rewrite),
        };

        self.push_rewrite(span, rewrite);
    }

    pub(crate) fn push_str(&mut self, s: &str) {
        if !bug::enter_text(s.len()) {
            return;
        }
        self.line_number = self.line_number.plus(count_newlines(s));
        self.buffer.push_str(s);
    }

    fn push_rewrite_inner(&mut self, span: Span, rewrite: Option<String>) {
        let text = rewrite.unwrap_or_else(|| self.snippet(span).trim().to_owned());
        self.push_str(&text);
        self.last_pos = span.hi();
    }

    pub(crate) fn push_rewrite(&mut self, span: Span, rewrite: Option<String>) {
        self.format_missing_with_indent(span.lo());
        self.push_rewrite_inner(span, rewrite);
    }

    pub(crate) fn push_skipped_with_span(
        &mut self,
        attrs: &[ast::Attribute],
        item_span: Span,
        main_span: Span,
    ) {
        self.format_missing_with_indent(item_span.lo());
        let attrs_end = attrs
            .iter()
            .map(|attr| self.snippet_provider.line_of_byte_pos(attr.span.hi()))
            .max()
            .unwrap_or(1);
        let first_line = self.snippet_provider.line_of_byte_pos(main_span.lo());
        let lo = std::cmp::min(attrs_end.plus(1), first_line);
        self.push_rewrite_inner(item_span, None);
        let hi = self.line_number.plus(1);
        self.skipped_range.borrow_mut().push((lo, hi));
    }

    pub(crate) fn from_context(ctx: &'a RewriteContext<'_>) -> FmtVisitor<'a> {
        let mut visitor = FmtVisitor::new(ctx.config, ctx.snippet_provider, ctx.report.clone());
        visitor.skip_context.update(ctx.skip_context.clone());
        visitor.set_parent_context(ctx);
        visitor.memo = ctx.memo.clone();
        visitor
    }

    pub(crate) fn new(
        config: &'a Config,
        snippet_provider: &'a SnippetProvider,
        report: FormatReport,
    ) -> FmtVisitor<'a> {
        let mut skip_context = SkipContext::default();
        for name in config.skip_macro_invocations() {
            if name == "*" {
                skip_context.macros.skip_all();
            } else {
                skip_context.macros.extend([name]);
            }
        }
        FmtVisitor {
            parent_context: None,
            buffer: String::new(),
            last_pos: BytePos(0),
            block_indent: Indent::empty(),
            config,
            is_if_else_block: false,
            is_loop_block: false,
            snippet_provider,
            line_number: 0,
            skipped_range: Rc::new(RefCell::new(vec![])),
            is_macro_def: false,
            macro_rewrite_failure: false,
            report,
            skip_context,
            memo: Rc::default(),
        }
    }

    #[track_caller]
    pub(crate) fn snippet(&'b self, span: Span) -> &'a str {
        self.snippet_provider.span_to_snippet(span)
    }

    pub(crate) fn visit_attrs(
        &mut self,
        all_attrs: &[ast::Attribute],
        style: ast::AttrStyle,
    ) -> bool {
        if contains_skip(all_attrs) {
            return true;
        }

        let attrs: Vec<_> = all_attrs
            .iter()
            .filter(|a| a.style == style)
            .cloned()
            .collect();
        let ([first, .., last] | [first @ last]) = attrs.as_slice() else {
            return false;
        };
        let span = mk_sp(first.span.lo(), last.span.hi());
        let context = self.get_context();
        let is_inner = style == ast::AttrStyle::Inner;
        let neighbours = [is_inner, !is_inner].map(|is_wanted| {
            let mut docs = all_attrs
                .iter()
                .filter(|attr| is_wanted && attr.style != style && attr.is_documentation());
            let doc = if is_inner {
                docs.next_back()
            } else {
                docs.next()
            };
            doc.map(|attr| context.snippet(attr.span))
        });
        let rewrite = rewrite_attributes(&attrs, neighbours, &context, self.shape()).ok();
        self.push_rewrite(span, rewrite);

        false
    }

    fn walk_mod_items(&mut self, items: &[Box<ast::Item>]) {
        self.visit_items_with_reordering(&ptr_vec_to_ref_vec(items));
    }

    fn walk_block_stmts(&mut self, b: &ast::Block) {
        let stmts = Stmt::from_ast_nodes(b.stmts.iter());
        let mut stmts = stmts.as_slice();
        let mut include_current_empty_semi = false;
        while let [first, rest @ ..] = stmts {
            let items: Vec<_> = stmts
                .iter()
                .map_while(|stmt| stmt.to_item().filter(|item| is_use_item(item)))
                .collect();

            if items.is_empty() {
                self.visit_stmt(first, include_current_empty_semi);
                include_current_empty_semi =
                    matches!(first.as_ast_node().kind, ast::StmtKind::Item(_))
                        && rest.first().is_some_and(Stmt::is_empty);
                stmts = rest;
            } else {
                self.visit_items_with_reordering(&items);
                include_current_empty_semi = false;
                stmts = stmts.cut(items.len()..);
            }
        }
    }

    fn format_mod(
        &mut self,
        mod_kind: &ast::ModKind,
        safety: ast::Safety,
        vis: &ast::Visibility,
        s: Span,
        ident: Ident,
        attrs: &[ast::Attribute],
    ) {
        let vis_str = utils::format_visibility(&self.get_context(), vis);
        self.push_str(&vis_str);
        self.push_str(format_safety(safety));
        self.push_str("mod ");
        let ident_str = rewrite_ident(&self.get_context(), ident).to_owned();
        self.push_str(&ident_str);

        if let ast::ModKind::Loaded(items, spans) = mod_kind {
            let inner_span = spans.inner_span;
            match self.config.brace_style() {
                BraceStyle::AlwaysNextLine => {
                    let new_line = self.block_indent.to_string_with_newline(self.config);
                    self.push_str(&new_line);
                    self.push_str("{");
                }
                _ => self.push_str(" {"),
            }
            let mod_lo = self.snippet_provider.span_after(s, "{");
            let body_snippet = self.snippet(mk_sp(mod_lo, inner_span.hi() - BytePos(1)));
            let body_snippet = body_snippet.trim();
            if body_snippet.is_empty() {
                self.push_str("}");
            } else {
                self.last_pos = mod_lo;
                self.block_indent = self.block_indent.block_indent(self.config);
                self.visit_attrs(attrs, ast::AttrStyle::Inner);
                self.walk_mod_items(items);
                let missing_span = self.next_span(inner_span.hi() - BytePos(1));
                self.close_block(missing_span, false);
            }
            self.last_pos = inner_span.hi();
        } else {
            self.push_str(";");
            self.last_pos = s.hi();
        }
    }

    pub(crate) fn format_crate(&mut self, krate: &ast::Crate, end_pos: BytePos) {
        self.visit_attrs(&krate.attrs, ast::AttrStyle::Inner);
        self.walk_mod_items(&krate.items);
        self.format_missing_with_indent(end_pos);
    }

    pub(crate) fn skip_empty_lines(&mut self, end_pos: BytePos) {
        while let Some(pos) = self
            .snippet_provider
            .opt_span_after(self.next_span(end_pos), "\n")
        {
            if !self.snippet(self.next_span(pos)).trim().is_empty() {
                return;
            }
            self.last_pos = pos;
        }
    }

    pub(crate) fn with_context<T>(&mut self, f: impl Fn(&RewriteContext<'_>) -> T) -> T {
        let context = self.get_context();
        let result = f(&context);

        self.macro_rewrite_failure |= context.macro_rewrite_failure.get();
        result
    }

    pub(crate) fn get_context(&self) -> RewriteContext<'_> {
        RewriteContext {
            config: self.config,
            inside_macro: Rc::new(Cell::new(false)),
            use_block: Cell::new(false),
            is_if_else_block: Cell::new(false),
            is_loop_block: Cell::new(false),
            force_one_line_chain: Cell::new(false),
            snippet_provider: self.snippet_provider,
            macro_rewrite_failure: Cell::new(false),
            is_macro_def: self.is_macro_def,
            report: self.report.clone(),
            skip_context: self.skip_context.clone(),
            skipped_range: self.skipped_range.clone(),
            memo: self.memo.clone(),
        }
    }

    fn add_semi_on_last_block_stmt(&self, stmt: &ast::Stmt) -> bool {
        let ast::StmtKind::Expr(expr) = &stmt.kind else {
            return false;
        };

        if self.is_macro_def {
            return false;
        }

        match expr.kind {
            ast::ExprKind::Ret(..) | ast::ExprKind::Continue(..) | ast::ExprKind::Break(..) => {
                self.config.trailing_semicolon()
            }

            ast::ExprKind::Loop(..)
            | ast::ExprKind::While(..)
            | ast::ExprKind::ForLoop { .. }
            | ast::ExprKind::Let(..)
            | ast::ExprKind::If(..)
            | ast::ExprKind::Match(..) => false,

            _ => {
                let allowed_to_add_semi = self.is_loop_block
                    && self.config.edition() >= Edition::Edition2024
                    && self.config.style_edition() >= StyleEdition::Edition2027;

                allowed_to_add_semi && self.config.trailing_semicolon()
            }
        }
    }
}
