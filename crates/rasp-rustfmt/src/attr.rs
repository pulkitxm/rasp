/*! Ported from `src/tools/rustfmt/src/attr.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use crate::bug::Cut;
use crate::count::Count;
use crate::syntax::ast;
use crate::syntax::span::{Span, sym};
use std::borrow::Cow;

use self::doc_comment::DocCommentFormatter;
use crate::comment::{
    CommentStyle, contains_comment, rewrite_doc_comment, rewrite_doc_comment_between,
};
use crate::config::IndentStyle;
use crate::config::options::{ListTactic, SeparatorTactic};
use crate::expr::rewrite_literal;
use crate::lists::{ListFormatting, Separator, definitive_tactic, itemize_list, write_list};
use crate::overflow;
use crate::rewrite::{Rewrite, RewriteContext, RewriteError, RewriteErrorExt, RewriteResult};
use crate::shape::Shape;
use crate::types::{PathContext, rewrite_path};
use crate::utils::{count_newlines, mk_sp};

mod doc_comment;

pub(crate) fn get_attrs_from_stmt(stmt: &ast::Stmt) -> &[ast::Attribute] {
    match &stmt.kind {
        ast::StmtKind::Let(local) => &local.attrs,
        ast::StmtKind::Expr(expr) | ast::StmtKind::Semi(expr) => &expr.attrs,
        ast::StmtKind::Item(item) => &item.attrs,
        ast::StmtKind::Empty => &[],
        ast::StmtKind::MacCall(mac) => &mac.attrs,
    }
}

pub(crate) fn get_span_without_attrs(stmt: &ast::Stmt) -> Span {
    match stmt.kind {
        ast::StmtKind::Let(ref local) => local.span,
        ast::StmtKind::Item(ref item) => item.span,
        ast::StmtKind::Expr(ref expr) | ast::StmtKind::Semi(ref expr) => expr.span,
        ast::StmtKind::MacCall(ref mac_stmt) => mac_stmt.mac.span(),
        ast::StmtKind::Empty => stmt.span,
    }
}

pub(crate) fn filter_inline_attrs(attrs: &[ast::Attribute], outer_span: Span) -> ast::AttrVec {
    attrs
        .iter()
        .filter(|a| outer_span.lo() <= a.span.lo() && a.span.hi() <= outer_span.hi())
        .cloned()
        .collect()
}

fn is_derive(attr: &ast::Attribute) -> bool {
    attr.has_name(sym::derive)
}

fn argument_shape(
    left: usize,
    right: usize,
    combine: bool,
    shape: Shape,
    context: &RewriteContext<'_>,
) -> Option<Shape> {
    let shape = match context.config.indent_style() {
        IndentStyle::Block => {
            if combine {
                shape.offset_left_opt(left)?
            } else {
                shape
                    .block_indent(context.config.tab_spaces())
                    .with_max_width(context.config)
            }
        }
        IndentStyle::Visual => shape
            .visual_indent(0)
            .shrink_left_opt(left)?
            .sub_width_opt(right)?,
    };
    Some(shape)
}

fn format_derive(
    derives: &[ast::Attribute],
    shape: Shape,
    context: &RewriteContext<'_>,
) -> Option<String> {
    let all_items = derives
        .iter()
        .map(|attr| {
            let item_spans = attr.meta_item_list().map(|meta_item_list| {
                meta_item_list
                    .into_iter()
                    .map(|meta_item_inner| meta_item_inner.span())
            })?;

            let items = itemize_list(
                context.snippet_provider,
                item_spans,
                ")",
                ",",
                |span| span.lo(),
                |span| span.hi(),
                |span| Ok(context.snippet(*span).to_owned()),
                context.snippet_provider.span_after(attr.span, "("),
                attr.span.hi(),
                false,
            );

            Some(items)
        })
        .collect::<Option<Vec<_>>>()?
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();

    let prefix = attr_prefix(derives.first()?);
    let argument_shape = argument_shape(
        "[derive()]".len().plus(prefix.len()),
        ")]".len(),
        false,
        shape,
        context,
    )?;
    let one_line_shape = shape
        .offset_left_opt("[derive()]".len().plus(prefix.len()))?
        .sub_width_opt("()]".len())?;
    let one_line_budget = one_line_shape.width;

    let tactic = definitive_tactic(
        &all_items,
        ListTactic::HorizontalVertical,
        Separator::Comma,
        argument_shape.width,
    );
    let trailing_separator = match context.config.indent_style() {
        IndentStyle::Block => SeparatorTactic::Always,
        IndentStyle::Visual => SeparatorTactic::Never,
    };

    let fmt = ListFormatting::new(argument_shape, context.config)
        .tactic(tactic)
        .trailing_separator(trailing_separator)
        .ends_with_newline(false);
    let item_str = write_list(&all_items, &fmt).ok()?;

    let nested = context.config.indent_style() == IndentStyle::Block
        && (item_str.contains('\n') || item_str.len() > one_line_budget);

    let mut result = String::with_capacity(128);
    result.push_str(prefix);
    result.push_str("[derive(");
    if nested {
        let nested_indent = argument_shape.indent.to_string_with_newline(context.config);
        result.push_str(&nested_indent);
        result.push_str(&item_str);
        result.push_str(&shape.indent.to_string_with_newline(context.config));
    } else if let SeparatorTactic::Always = context.config.trailing_comma() {
        result.push_str(&item_str);
    } else if item_str.ends_with(',') {
        result.push_str(item_str.cut(..item_str.len().minus(1)));
    } else {
        result.push_str(&item_str);
    }
    result.push_str(")]");

    Some(result)
}

fn take_while_with_pred<'a, P>(
    context: &RewriteContext<'_>,
    attrs: &'a [ast::Attribute],
    pred: P,
) -> &'a [ast::Attribute]
where
    P: Fn(&ast::Attribute) -> bool,
{
    let mut len = 0;
    let mut iter = attrs.iter().peekable();

    while let Some(attr) = iter.next() {
        if pred(attr) {
            len = len.plus(1);
        } else {
            break;
        }
        if let Some(next_attr) = iter.peek() {
            let span_between_attr = mk_sp(attr.span.hi(), next_attr.span.lo());
            let snippet = context.snippet(span_between_attr);
            if count_newlines(snippet) >= 2 || snippet.contains('/') {
                break;
            }
        }
    }

    attrs.cut(..len)
}

const OTHER_ATTRIBUTE: &str = "\n#[a]";

fn rewrite_initial_doc_comments(
    context: &RewriteContext<'_>,
    attrs: &[ast::Attribute],
    [above, below]: [Option<&str>; 2],
    shape: Shape,
) -> Result<(usize, Option<String>), RewriteError> {
    if attrs.is_empty() {
        return Ok((0, None));
    }
    let sugared_docs = take_while_with_pred(context, attrs, ast::Attribute::is_doc_comment);
    if !sugared_docs.is_empty() {
        let snippet = sugared_docs
            .iter()
            .map(|a| context.snippet(a.span))
            .collect::<Vec<_>>()
            .join(&shape.indent.to_string_with_newline(context.config));
        let shape = shape.comment(context.config);
        let below = attrs
            .iter()
            .skip(sugared_docs.len())
            .find(|attr| attr.is_documentation())
            .map(|attr| {
                let next = attrs.get(sugared_docs.len());
                let gap = if next.is_some_and(ast::Attribute::is_documentation) {
                    ""
                } else {
                    OTHER_ATTRIBUTE
                };
                format!("{gap}\n{}", context.snippet(attr.span))
            })
            .or_else(|| below.map(str::to_owned));
        let rewritten = rewrite_doc_comment_between(
            [above, below.as_deref()],
            &snippet,
            shape,
            context.config,
        )?;
        return Ok((sugared_docs.len(), Some(rewritten)));
    }

    Ok((0, None))
}

impl Rewrite for ast::MetaItemInner {
    fn rewrite(&self, context: &RewriteContext<'_>, shape: Shape) -> Option<String> {
        self.rewrite_result(context, shape).ok()
    }

    fn rewrite_result(&self, context: &RewriteContext<'_>, shape: Shape) -> RewriteResult {
        match self {
            ast::MetaItemInner::MetaItem(meta_item) => meta_item.rewrite_result(context, shape),
            ast::MetaItemInner::Lit(l) => rewrite_literal(context, l.lit, l.span, shape),
        }
    }
}

fn has_newlines_before_after_comment(comment: &str) -> (&str, &str) {
    let comment_begin = comment.find('/');
    let len = comment_begin.unwrap_or(comment.len());
    let mlb = count_newlines(comment.cut(..len)) > 1;
    let mla = if comment_begin.is_none() {
        mlb
    } else {
        comment
            .chars()
            .rev()
            .take_while(|c| c.is_whitespace())
            .filter(|&c| c == '\n')
            .count()
            > 1
    };
    (if mlb { "\n" } else { "" }, if mla { "\n" } else { "" })
}

impl Rewrite for ast::MetaItem {
    fn rewrite(&self, context: &RewriteContext<'_>, shape: Shape) -> Option<String> {
        self.rewrite_result(context, shape).ok()
    }

    fn rewrite_result(&self, context: &RewriteContext<'_>, shape: Shape) -> RewriteResult {
        Ok(match self.kind {
            ast::MetaItemKind::Word => {
                rewrite_path(context, PathContext::Type, None, &self.path, shape)?
            }
            ast::MetaItemKind::List(ref list) => {
                let path = rewrite_path(context, PathContext::Type, None, &self.path, shape)?;
                let has_trailing_comma = crate::expr::span_ends_with_comma(context, self.span);
                overflow::rewrite_with_parens(
                    context,
                    &path,
                    list.iter(),
                    shape.sub_width(1, self.span)?,
                    self.span,
                    context.config.attr_fn_like_width(),
                    Some(if has_trailing_comma {
                        SeparatorTactic::Always
                    } else {
                        SeparatorTactic::Never
                    }),
                )?
            }
            ast::MetaItemKind::NameValue(ref lit) => {
                let path = rewrite_path(context, PathContext::Type, None, &self.path, shape)?;
                let lit_shape = shape.shrink_left(path.len().plus(3), self.span)?;
                let value = rewrite_literal(context, lit.lit, lit.span, lit_shape)
                    .unwrap_or_else(|_| context.snippet(lit.span).to_owned());
                format!("{path} = {value}")
            }
        })
    }
}

impl Rewrite for ast::Attribute {
    fn rewrite(&self, context: &RewriteContext<'_>, shape: Shape) -> Option<String> {
        self.rewrite_result(context, shape).ok()
    }

    fn rewrite_result(&self, context: &RewriteContext<'_>, shape: Shape) -> RewriteResult {
        let snippet = context.snippet(self.span);
        if self.is_doc_comment() {
            rewrite_doc_comment(snippet, shape.comment(context.config), context.config)
        } else {
            let should_skip = self
                .name()
                .is_some_and(|s| context.skip_context.attributes.skip(&s.as_str()));
            let prefix = attr_prefix(self);

            if should_skip || contains_comment(snippet) {
                return Ok(snippet.to_owned());
            }

            if let Some(ref meta) = self.meta() {
                if context.config.normalize_doc_attributes()
                    && meta.has_name(sym::doc)
                    && let Some(ref literal) = meta.value_str()
                {
                    let comment_style = match self.style {
                        ast::AttrStyle::Inner => CommentStyle::Doc,
                        ast::AttrStyle::Outer => CommentStyle::TripleSlash,
                    };

                    let literal_str = literal.as_str();
                    let doc_comment_formatter =
                        DocCommentFormatter::new(&literal_str, comment_style);
                    let doc_comment = format!("{doc_comment_formatter}");
                    return rewrite_doc_comment(
                        &doc_comment,
                        shape.comment(context.config),
                        context.config,
                    );
                }

                let shape = shape.offset_left(prefix.len().plus(1), self.span)?;
                Ok(meta.rewrite_result(context, shape).map_or_else(
                    |_| snippet.to_owned(),
                    |rw| match &self.kind {
                        ast::AttrKind::Normal(normal_attr) => match normal_attr.unsafety {
                            ast::Safety::Unsafe(_) => format!("{prefix}[unsafe({rw})]"),
                            ast::Safety::Safe(_) | ast::Safety::Default => {
                                format!("{prefix}[{rw}]")
                            }
                        },
                        ast::AttrKind::DocComment(..) => format!("{prefix}[{rw}]"),
                    },
                ))
            } else {
                Ok(snippet.to_owned())
            }
        }
    }
}

impl Rewrite for [ast::Attribute] {
    fn rewrite(&self, context: &RewriteContext<'_>, shape: Shape) -> Option<String> {
        self.rewrite_result(context, shape).ok()
    }

    fn rewrite_result(&self, context: &RewriteContext<'_>, shape: Shape) -> RewriteResult {
        rewrite_attributes(self, [None; 2], context, shape)
    }
}

pub(crate) fn rewrite_attributes(
    attributes: &[ast::Attribute],
    [above, below]: [Option<&str>; 2],
    context: &RewriteContext<'_>,
    shape: Shape,
) -> RewriteResult {
    if attributes.is_empty() {
        return Ok(String::new());
    }

    let mut attrs = attributes;
    let mut last_doc = above.map(Cow::Borrowed);
    let mut result = String::new();

    let skip_derives = context.skip_context.attributes.skip("derive");

    loop {
        let Some(first_attr) = attrs.first() else {
            return Ok(result);
        };

        let (doc_comment_len, doc_comment_str) =
            rewrite_initial_doc_comments(context, attrs, [last_doc.as_deref(), below], shape)?;
        if let Some(doc_comment_str) = doc_comment_str {
            result.push_str(&doc_comment_str);
            last_doc = Some(Cow::Owned(doc_comment_str));

            let (doc_comments, other_attrs) =
                (attrs.cut(..doc_comment_len), attrs.cut(doc_comment_len..));
            let missing_span = doc_comments
                .last()
                .zip(other_attrs.first())
                .map(|(last, next)| mk_sp(last.span.hi(), next.span.lo()));
            if let Some(missing_span) = missing_span {
                let snippet = context.snippet(missing_span);
                let (mla, mlb) = has_newlines_before_after_comment(snippet);
                let comment = crate::comment::recover_missing_comment_in_span(
                    missing_span,
                    shape.with_max_width(context.config),
                    context,
                    0,
                )?;
                let comment = if comment.is_empty() {
                    format!("\n{mlb}")
                } else {
                    format!("{mla}{comment}\n{mlb}")
                };
                result.push_str(&comment);
                result.push_str(&shape.indent.to_string(context.config));
            }

            attrs = other_attrs;

            continue;
        }

        if let Some(doc) = &mut last_doc
            && !doc.ends_with(OTHER_ATTRIBUTE)
        {
            doc.to_mut().push_str(OTHER_ATTRIBUTE);
        }

        if !skip_derives && context.config.merge_derives() && is_derive(first_attr) {
            let derives = take_while_with_pred(context, attrs, is_derive);
            let derive_str = format_derive(derives, shape, context).unknown_error()?;
            result.push_str(&derive_str);

            let missing_span = derives
                .last()
                .zip(attrs.get(derives.len()))
                .map(|(last, next)| mk_sp(last.span.hi(), next.span.lo()));
            if let Some(missing_span) = missing_span {
                let comment = crate::comment::recover_missing_comment_in_span(
                    missing_span,
                    shape.with_max_width(context.config),
                    context,
                    0,
                )?;
                result.push_str(&comment);
                if let Some(next) = attrs.get(derives.len())
                    && next.is_doc_comment()
                {
                    let snippet = context.snippet(missing_span);
                    let (_, mlb) = has_newlines_before_after_comment(snippet);
                    result.push_str(mlb);
                }
                result.push('\n');
                result.push_str(&shape.indent.to_string(context.config));
            }

            attrs = attrs.cut(derives.len()..);

            continue;
        }

        let formatted_attr = first_attr.rewrite_result(context, shape)?;
        result.push_str(&formatted_attr);
        if first_attr.is_documentation() {
            last_doc = Some(Cow::Owned(formatted_attr));
        }

        let missing_span = attrs
            .get(1)
            .map(|next| mk_sp(first_attr.span.hi(), next.span.lo()));
        if let Some(missing_span) = missing_span {
            let comment = crate::comment::recover_missing_comment_in_span(
                missing_span,
                shape.with_max_width(context.config),
                context,
                0,
            )?;
            result.push_str(&comment);
            if let Some(next) = attrs.get(1)
                && next.is_doc_comment()
            {
                let snippet = context.snippet(missing_span);
                let (_, mlb) = has_newlines_before_after_comment(snippet);
                result.push_str(mlb);
            }
            result.push('\n');
            result.push_str(&shape.indent.to_string(context.config));
        }

        attrs = attrs.cut(1..);
    }
}

fn attr_prefix(attr: &ast::Attribute) -> &'static str {
    match attr.style {
        ast::AttrStyle::Inner => "#!",
        ast::AttrStyle::Outer => "#",
    }
}
