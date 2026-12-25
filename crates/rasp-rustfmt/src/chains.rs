/*! Ported from `src/tools/rustfmt/src/chains.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use crate::count::Count;
use std::borrow::Cow;
use std::cmp::min;

use crate::bug::{self, Cut};
use crate::syntax::ast;
use crate::syntax::span::{BytePos, Ident, Span};

use crate::comment::{CharClasses, FullCodeCharKind, RichChar, rewrite_comment};
use crate::config::{IndentStyle, StyleEdition};
use crate::expr::rewrite_call;
use crate::lists::extract_pre_comment;
use crate::macros::convert_try_mac;
use crate::rewrite::{
    ExceedsMaxWidthError, Rewrite, RewriteContext, RewriteError, RewriteErrorExt, RewriteResult,
};
use crate::shape::Shape;
use crate::utils::{
    self, filtered_str_fits, first_line_width, last_line_extendable, last_line_width, mk_sp,
    rewrite_ident, trimmed_last_line_width, wrap_str,
};

use thin_vec::ThinVec;

fn format_overflow_style(span: Span, context: &RewriteContext<'_>) -> String {
    let lines = context.snippet(span).lines().map(str::trim_end);
    lines.collect::<Vec<_>>().join("\n")
}

fn format_chain_item(
    item: &ChainItem,
    context: &RewriteContext<'_>,
    rewrite_shape: Shape,
    allow_overflow: bool,
) -> RewriteResult {
    if allow_overflow {
        item.rewrite_result(context, rewrite_shape)
            .or_else(|_| Ok(format_overflow_style(item.span, context)))
    } else {
        item.rewrite_result(context, rewrite_shape)
    }
}

fn get_block_child_shape(
    prev_ends_with_block: bool,
    context: &RewriteContext<'_>,
    shape: Shape,
) -> Shape {
    if prev_ends_with_block {
        shape.block_indent(0)
    } else {
        shape.block_indent(context.config.tab_spaces())
    }
    .with_max_width(context.config)
}

fn get_visual_style_child_shape(
    context: &RewriteContext<'_>,
    shape: Shape,
    offset: usize,
    parent_overflowing: bool,
    span: Span,
) -> Result<Shape, ExceedsMaxWidthError> {
    if parent_overflowing {
        Ok(shape.visual_indent(offset))
    } else {
        shape
            .with_max_width(context.config)
            .offset_left(offset, span)
            .map(|s| s.visual_indent(0))
    }
}

pub(crate) fn rewrite_chain(
    expr: &ast::Expr,
    context: &RewriteContext<'_>,
    shape: Shape,
) -> RewriteResult {
    let chain = Chain::from_ast(expr, context);

    if chain.children.is_empty() {
        return chain.parent.rewrite_result(context, shape);
    }

    chain.rewrite_result(context, shape)
}

#[derive(Debug)]
enum CommentPosition {
    SameLine,
    DifferentLine,
}

struct SubExpr<'a> {
    expr: Cow<'a, ast::Expr>,
    is_postfix_receiver: bool,
}

#[derive(Debug)]
struct ChainItem {
    kind: ChainItemKind,
    tries: usize,
    span: Span,
}

#[derive(Debug)]
enum ChainItemKind {
    Parent {
        expr: ast::Expr,
        parens: bool,
    },
    MethodCall(
        ast::PathSegment,
        Vec<ast::GenericArg>,
        ThinVec<Box<ast::Expr>>,
    ),
    StructField(Ident),
    TupleField {
        field: Ident,
        is_nested: bool,
    },
    Await,
    Use,
    Yield,
    Comment(String, CommentPosition),
}

impl ChainItemKind {
    fn is_block_like(&self, context: &RewriteContext<'_>, reps: &str) -> bool {
        match self {
            ChainItemKind::Parent { expr, .. } => utils::is_block_expr(context, expr, reps),
            ChainItemKind::MethodCall(..)
            | ChainItemKind::StructField(..)
            | ChainItemKind::TupleField { .. }
            | ChainItemKind::Await
            | ChainItemKind::Use
            | ChainItemKind::Yield
            | ChainItemKind::Comment(..) => false,
        }
    }

    fn is_tup_field_access_expr(expr: &ast::Expr) -> bool {
        match &expr.kind {
            ast::ExprKind::Field(_, right) => Self::is_tup_field_ident(right),
            _ => false,
        }
    }

    fn is_tup_field_ident(field: &Ident) -> bool {
        field.name.as_str().chars().all(|c| c.is_ascii_digit())
    }

    fn from_ast(
        context: &RewriteContext<'_>,
        expr: &ast::Expr,
        is_postfix_receiver: bool,
    ) -> (ChainItemKind, Span) {
        let (kind, span) = match &expr.kind {
            ast::ExprKind::MethodCall(call) => {
                let types = match call.seg.args.as_deref() {
                    Some(ast::GenericArgs::AngleBracketed(data)) => data
                        .args
                        .iter()
                        .filter_map(|x| match x {
                            ast::AngleBracketedArg::Arg(generic_arg) => Some(generic_arg.clone()),
                            ast::AngleBracketedArg::Constraint(_) => None,
                        })
                        .collect::<Vec<_>>(),
                    _ => vec![],
                };
                let span = mk_sp(call.receiver.span.hi(), expr.span.hi());
                let kind = ChainItemKind::MethodCall(call.seg.clone(), types, call.args.clone());
                (kind, span)
            }
            ast::ExprKind::Field(nested, field) => {
                let kind = if Self::is_tup_field_ident(field) {
                    ChainItemKind::TupleField {
                        field: *field,
                        is_nested: Self::is_tup_field_access_expr(nested),
                    }
                } else {
                    ChainItemKind::StructField(*field)
                };
                let span = mk_sp(nested.span.hi(), field.span.hi());
                (kind, span)
            }
            ast::ExprKind::Await(nested, _) => {
                let span = mk_sp(nested.span.hi(), expr.span.hi());
                (ChainItemKind::Await, span)
            }
            ast::ExprKind::Use(nested, _) => {
                let span = mk_sp(nested.span.hi(), expr.span.hi());
                (ChainItemKind::Use, span)
            }
            ast::ExprKind::Yield(ast::YieldKind::Postfix(nested)) => {
                let span = mk_sp(nested.span.hi(), expr.span.hi());
                (ChainItemKind::Yield, span)
            }
            _ => {
                return (
                    ChainItemKind::Parent {
                        expr: expr.clone(),
                        parens: is_postfix_receiver && should_add_parens(expr, context),
                    },
                    expr.span,
                );
            }
        };

        let lo = context.snippet_provider.span_before(span, ".");
        (kind, mk_sp(lo, span.hi()))
    }
}

impl Rewrite for ChainItem {
    fn rewrite(&self, context: &RewriteContext<'_>, shape: Shape) -> Option<String> {
        self.rewrite_result(context, shape).ok()
    }

    fn rewrite_result(&self, context: &RewriteContext<'_>, shape: Shape) -> RewriteResult {
        let shape = shape.sub_width(self.tries, self.span)?;
        let rewrite = match self.kind {
            ChainItemKind::Parent {
                ref expr,
                parens: true,
            } => crate::expr::rewrite_paren(context, expr, shape, expr.span)?,
            ChainItemKind::Parent {
                ref expr,
                parens: false,
            } => expr.rewrite_result(context, shape)?,
            ChainItemKind::MethodCall(ref segment, ref types, ref exprs) => {
                Self::rewrite_method_call(segment.ident, types, exprs, self.span, context, shape)?
            }
            ChainItemKind::StructField(ident) => format!(".{}", rewrite_ident(context, ident)),
            ChainItemKind::TupleField { field, is_nested } => format!(
                "{}.{}",
                if is_nested && context.config.style_edition() <= StyleEdition::Edition2021 {
                    " "
                } else {
                    ""
                },
                rewrite_ident(context, field)
            ),
            ChainItemKind::Await => ".await".to_owned(),
            ChainItemKind::Use => ".use".to_owned(),
            ChainItemKind::Yield => ".yield".to_owned(),
            ChainItemKind::Comment(ref comment, _) => {
                rewrite_comment(comment, false, shape, context.config)?
            }
        };
        Ok(format!("{rewrite}{}", "?".repeat(self.tries)))
    }
}

impl ChainItem {
    fn new(context: &RewriteContext<'_>, expr: &SubExpr<'_>, tries: usize) -> ChainItem {
        let (kind, span) = ChainItemKind::from_ast(context, &expr.expr, expr.is_postfix_receiver);
        ChainItem { kind, tries, span }
    }

    fn comment(span: Span, comment: String, pos: CommentPosition) -> ChainItem {
        ChainItem {
            kind: ChainItemKind::Comment(comment, pos),
            tries: 0,
            span,
        }
    }

    fn is_comment(&self) -> bool {
        matches!(self.kind, ChainItemKind::Comment(..))
    }

    fn rewrite_method_call(
        method_name: Ident,
        types: &[ast::GenericArg],
        args: &[Box<ast::Expr>],
        span: Span,
        context: &RewriteContext<'_>,
        shape: Shape,
    ) -> RewriteResult {
        let type_str = if types.is_empty() {
            String::new()
        } else {
            let type_list = types
                .iter()
                .map(|ty| ty.rewrite_result(context, shape))
                .collect::<Result<Vec<_>, RewriteError>>()?;

            format!("::<{}>", type_list.join(", "))
        };
        let callee_str = format!(".{}{}", rewrite_ident(context, method_name), type_str);
        rewrite_call(context, &callee_str, args, span, shape)
    }
}

#[derive(Debug)]
struct Chain {
    parent: ChainItem,
    children: Vec<ChainItem>,
}

impl Chain {
    fn from_ast(expr: &ast::Expr, context: &RewriteContext<'_>) -> Chain {
        fn is_tries(s: &str) -> bool {
            s.chars().all(|c| c == '?')
        }

        fn is_post_comment(s: &str) -> bool {
            let Some(comment_start_index) = s.chars().position(|c| c == '/') else {
                return false;
            };

            let Some(newline_index) = s.chars().position(|c| c == '\n') else {
                return true;
            };

            comment_start_index < newline_index
        }

        fn handle_post_comment(
            post_comment_span: Span,
            post_comment_snippet: &str,
            prev_span_end: &mut BytePos,
            children: &mut Vec<ChainItem>,
        ) {
            let white_spaces = &[' ', '\t'];
            if post_comment_snippet
                .trim_matches(white_spaces)
                .starts_with('\n')
            {
                return;
            }
            let trimmed_snippet = trim_tries(post_comment_snippet);
            if is_post_comment(&trimmed_snippet) {
                children.push(ChainItem::comment(
                    post_comment_span,
                    trimmed_snippet.trim().to_owned(),
                    CommentPosition::SameLine,
                ));
                *prev_span_end = post_comment_span.hi();
            }
        }

        let subexpr_list = Self::make_subexpr_list(expr, context);

        let mut rev_children = vec![];
        let mut sub_tries = 0;
        for subexpr in &subexpr_list {
            if let ast::ExprKind::Try(_) = subexpr.expr.kind {
                sub_tries = sub_tries.plus(1);
            } else {
                rev_children.push(ChainItem::new(context, subexpr, sub_tries));
                sub_tries = 0;
            }
        }

        let parent = rev_children.pop().unwrap_or_else(|| {
            bug::report();
            ChainItem::comment(expr.span, String::new(), CommentPosition::SameLine)
        });
        let mut children = vec![];
        let mut prev_span_end = parent.span.hi();
        let mut iter = rev_children.into_iter().rev().peekable();
        if let Some(first_chain_item) = iter.peek() {
            let comment_span = mk_sp(prev_span_end, first_chain_item.span.lo());
            let comment_snippet = context.snippet(comment_span);
            if !is_tries(comment_snippet.trim()) {
                handle_post_comment(
                    comment_span,
                    comment_snippet,
                    &mut prev_span_end,
                    &mut children,
                );
            }
        }
        while let Some(chain_item) = iter.next() {
            let comment_snippet = context.snippet(chain_item.span);
            let handle_comment =
                !(context.config.use_try_shorthand() || is_tries(comment_snippet.trim()));

            if handle_comment {
                let pre_comment_span = mk_sp(prev_span_end, chain_item.span.lo());
                let pre_comment_snippet = trim_tries(context.snippet(pre_comment_span));
                if let (Some(pre_comment), _) = extract_pre_comment(&pre_comment_snippet)
                    && !pre_comment.is_empty()
                {
                    children.push(ChainItem::comment(
                        pre_comment_span,
                        pre_comment.clone(),
                        CommentPosition::DifferentLine,
                    ));
                }
            }

            prev_span_end = chain_item.span.hi();
            children.push(chain_item);

            if !handle_comment {
                continue;
            }
            let Some(next_chain_item) = iter.peek() else {
                continue;
            };

            let post_comment_span = mk_sp(prev_span_end, next_chain_item.span.lo());
            let post_comment_snippet = context.snippet(post_comment_span);
            handle_post_comment(
                post_comment_span,
                post_comment_snippet,
                &mut prev_span_end,
                &mut children,
            );
        }

        Chain { parent, children }
    }

    fn make_subexpr_list<'a>(
        expr: &'a ast::Expr,
        context: &RewriteContext<'_>,
    ) -> Vec<SubExpr<'a>> {
        let mut subexpr_list = vec![SubExpr {
            expr: Cow::Borrowed(expr),
            is_postfix_receiver: false,
        }];

        while let Some(subexpr) = subexpr_list
            .last()
            .and_then(|last| Self::pop_expr_chain(&last.expr, context))
        {
            subexpr_list.push(subexpr);
        }

        subexpr_list
    }

    fn pop_expr_chain<'a>(
        expr: &Cow<'a, ast::Expr>,
        context: &RewriteContext<'_>,
    ) -> Option<SubExpr<'a>> {
        let expr = match expr {
            Cow::Borrowed(expr) => Self::receiver(expr)
                .map(|(receiver, postfix)| (Self::convert_try(receiver, context), postfix)),
            Cow::Owned(expr) => Self::receiver(expr).map(|(receiver, postfix)| {
                let receiver = Self::convert_try(receiver, context).into_owned();
                (Cow::Owned(receiver), postfix)
            }),
        };
        expr.map(|(expr, is_postfix_receiver)| SubExpr {
            expr,
            is_postfix_receiver,
        })
    }

    fn receiver(expr: &ast::Expr) -> Option<(&ast::Expr, bool)> {
        match &expr.kind {
            ast::ExprKind::MethodCall(call) => Some((&call.receiver, true)),
            ast::ExprKind::Field(subexpr, _)
            | ast::ExprKind::Await(subexpr, _)
            | ast::ExprKind::Use(subexpr, _)
            | ast::ExprKind::Yield(ast::YieldKind::Postfix(subexpr)) => Some((subexpr, true)),
            ast::ExprKind::Try(subexpr) => Some((subexpr, false)),
            _ => None,
        }
    }

    fn convert_try<'a>(expr: &'a ast::Expr, context: &RewriteContext<'_>) -> Cow<'a, ast::Expr> {
        match &expr.kind {
            ast::ExprKind::MacCall(mac) if context.config.use_try_shorthand() => {
                convert_try_mac(mac).map_or(Cow::Borrowed(expr), Cow::Owned)
            }
            _ => Cow::Borrowed(expr),
        }
    }
}

impl Rewrite for Chain {
    fn rewrite(&self, context: &RewriteContext<'_>, shape: Shape) -> Option<String> {
        self.rewrite_result(context, shape).ok()
    }

    fn rewrite_result(&self, context: &RewriteContext<'_>, shape: Shape) -> RewriteResult {
        let mut formatter = match context.config.indent_style() {
            IndentStyle::Block => {
                Box::new(ChainFormatterBlock::new(self)) as Box<dyn ChainFormatter>
            }
            IndentStyle::Visual => {
                Box::new(ChainFormatterVisual::new(self)) as Box<dyn ChainFormatter>
            }
        };

        formatter.format_root(&self.parent, context, shape)?;
        if let Some(result) = formatter.pure_root() {
            return wrap_str(
                result,
                context.config.max_width(),
                context.config.tab_spaces(),
                shape,
            )
            .max_width_error(shape.width, self.parent.span);
        }

        let first = self.children.first().unwrap_or(&self.parent);
        let last = self.children.last().unwrap_or(&self.parent);
        let children_span = mk_sp(first.span.lo(), last.span.hi());
        let full_span = self.parent.span.with_hi(children_span.hi());

        let child_shape = formatter.child_shape(context, shape, children_span)?;

        formatter.format_children(context, child_shape)?;
        formatter.format_last_child(context, shape, child_shape)?;

        let result = formatter.join_rewrites(context, child_shape)?;
        wrap_str(
            result,
            context.config.max_width(),
            context.config.tab_spaces(),
            shape,
        )
        .max_width_error(shape.width, full_span)
    }
}

trait ChainFormatter {
    fn format_root(
        &mut self,
        parent: &ChainItem,
        context: &RewriteContext<'_>,
        shape: Shape,
    ) -> Result<(), RewriteError>;
    fn child_shape(
        &self,
        context: &RewriteContext<'_>,
        shape: Shape,
        span: Span,
    ) -> Result<Shape, ExceedsMaxWidthError>;
    fn format_children(
        &mut self,
        context: &RewriteContext<'_>,
        child_shape: Shape,
    ) -> Result<(), RewriteError>;
    fn format_last_child(
        &mut self,
        context: &RewriteContext<'_>,
        shape: Shape,
        child_shape: Shape,
    ) -> Result<(), RewriteError>;
    fn join_rewrites(&self, context: &RewriteContext<'_>, child_shape: Shape) -> RewriteResult;
    fn pure_root(&mut self) -> Option<String>;
}

struct ChainFormatterShared<'a> {
    children: &'a [ChainItem],
    rewrites: Vec<String>,
    fits_single_line: bool,
    child_count: usize,
    allow_overflow: bool,
}

impl<'a> ChainFormatterShared<'a> {
    fn new(chain: &'a Chain) -> ChainFormatterShared<'a> {
        ChainFormatterShared {
            children: &chain.children,
            rewrites: Vec::with_capacity(chain.children.len().plus(1)),
            fits_single_line: false,
            child_count: chain.children.len(),
            allow_overflow: false,
        }
    }

    fn pure_root(&mut self) -> Option<String> {
        if self.children.is_empty() {
            if self.rewrites.len() != 1 {
                bug::report();
            }
            Some(self.rewrites.pop().unwrap_or_default())
        } else {
            None
        }
    }

    fn format_children(
        &mut self,
        context: &RewriteContext<'_>,
        child_shape: Shape,
    ) -> Result<(), RewriteError> {
        let Some((_, items)) = self.children.split_last() else {
            bug::report();
            return Ok(());
        };
        for item in items {
            let rewrite = format_chain_item(item, context, child_shape, self.allow_overflow)?;
            self.rewrites.push(rewrite);
        }
        Ok(())
    }

    fn format_last_child(
        &mut self,
        may_extend: bool,
        context: &RewriteContext<'_>,
        shape: Shape,
        child_shape: Shape,
    ) -> Result<(), RewriteError> {
        let last = self.children.last().unknown_error()?;
        let Some(root_rewrite) = self.rewrites.first() else {
            bug::report();
            return Err(RewriteError::Unknown);
        };
        let extendable = may_extend && last_line_extendable(root_rewrite);
        let prev_last_line_width = last_line_width(root_rewrite, context.config.tab_spaces());

        let almost_total = last.tries.plus(if extendable {
            prev_last_line_width
        } else {
            self.rewrites
                .iter()
                .map(|rw| utils::unicode_str_width(rw))
                .sum()
        });
        let one_line_budget = if self.child_count == 1 {
            shape.width
        } else {
            min(shape.width, context.config.chain_width())
        }
        .saturating_sub(almost_total);

        let all_in_one_line = !self.children.iter().any(ChainItem::is_comment)
            && self.rewrites.iter().all(|s| !s.contains('\n'))
            && one_line_budget > 0;
        let last_shape = if all_in_one_line {
            shape.sub_width(last.tries, last.span)?
        } else if extendable {
            child_shape.sub_width(last.tries, last.span)?
        } else {
            child_shape.sub_width(
                shape.rhs_overhead(context.config).plus(last.tries),
                last.span,
            )?
        };

        let mut last_subexpr_str = None;
        if all_in_one_line || extendable {
            let one_line_shape = if context.use_block_indent() {
                last_shape.offset_left_opt(almost_total)
            } else {
                last_shape
                    .visual_indent(almost_total)
                    .sub_width_opt(almost_total)
            };

            if let Some(one_line_shape) = one_line_shape
                && let Ok(rw) = last.rewrite_result(context, one_line_shape)
            {
                let line_count = rw.lines().count();
                let could_fit_single_line = first_line_width(&rw) <= one_line_budget;
                if could_fit_single_line && line_count >= 5 {
                    last_subexpr_str = Some(rw);
                    self.fits_single_line = all_in_one_line;
                } else {
                    let last_shape = child_shape.sub_width(
                        shape.rhs_overhead(context.config).plus(last.tries),
                        last.span,
                    )?;
                    match last.rewrite_result(context, last_shape) {
                        Ok(ref new_rw) if !could_fit_single_line => {
                            last_subexpr_str = Some(new_rw.clone());
                        }
                        Ok(ref new_rw) if new_rw.lines().count() >= line_count => {
                            last_subexpr_str = Some(rw);
                            self.fits_single_line = could_fit_single_line && all_in_one_line;
                        }
                        Ok(new_rw) => {
                            last_subexpr_str = Some(new_rw);
                        }
                        _ => {
                            last_subexpr_str = Some(rw);
                            self.fits_single_line = could_fit_single_line && all_in_one_line;
                        }
                    }
                }
            }
        }

        let last_shape = if context.use_block_indent() {
            last_shape
        } else {
            child_shape.sub_width(
                shape.rhs_overhead(context.config).plus(last.tries),
                last.span,
            )?
        };

        let last_subexpr_str =
            last_subexpr_str.unwrap_or(last.rewrite_result(context, last_shape)?);
        self.rewrites.push(last_subexpr_str);
        Ok(())
    }

    fn join_rewrites(&self, context: &RewriteContext<'_>, child_shape: Shape) -> RewriteResult {
        let connector = if self.fits_single_line {
            Cow::from("")
        } else {
            if context.force_one_line_chain.get() {
                return Err(RewriteError::ExceedsMaxWidth {
                    configured_width: child_shape.width,
                    span: self.children.last().unknown_error()?.span,
                });
            }
            child_shape.to_string_with_newline(context.config)
        };

        let mut rewrite_iter = self.rewrites.iter();
        let Some(root_rewrite) = rewrite_iter.next() else {
            bug::report();
            return Err(RewriteError::Unknown);
        };
        let mut result = root_rewrite.clone();
        let children_iter = self.children.iter();
        let iter = rewrite_iter.zip(children_iter);

        for (rewrite, chain_item) in iter {
            match chain_item.kind {
                ChainItemKind::Comment(_, CommentPosition::SameLine) => result.push(' '),
                ChainItemKind::Comment(_, CommentPosition::DifferentLine) => {
                    result.push_str(&connector);
                }
                _ => result.push_str(&connector),
            }
            result.push_str(rewrite);
        }

        Ok(result)
    }
}

struct ChainFormatterBlock<'a> {
    shared: ChainFormatterShared<'a>,
    root_ends_with_block: bool,
}

impl<'a> ChainFormatterBlock<'a> {
    fn new(chain: &'a Chain) -> ChainFormatterBlock<'a> {
        ChainFormatterBlock {
            shared: ChainFormatterShared::new(chain),
            root_ends_with_block: false,
        }
    }
}

impl ChainFormatter for ChainFormatterBlock<'_> {
    fn format_root(
        &mut self,
        parent: &ChainItem,
        context: &RewriteContext<'_>,
        shape: Shape,
    ) -> Result<(), RewriteError> {
        let mut root_rewrite: String = parent.rewrite_result(context, shape)?;

        let mut root_ends_with_block = parent.kind.is_block_like(context, &root_rewrite);
        let tab_width = context.config.tab_spaces().saturating_sub(shape.offset);

        while root_rewrite.len() <= tab_width && !root_rewrite.contains('\n') {
            let Some(item) = self.shared.children.first() else {
                bug::report();
                break;
            };
            if let ChainItemKind::Comment(..) = item.kind {
                break;
            }
            let shape = shape.offset_left(root_rewrite.len(), item.span)?;
            match &item.rewrite_result(context, shape) {
                Ok(rewrite) => root_rewrite.push_str(rewrite),
                Err(_) => break,
            }

            root_ends_with_block = last_line_extendable(&root_rewrite);

            self.shared.children = self.shared.children.cut(1..);
            if self.shared.children.is_empty() {
                break;
            }
        }
        self.shared.rewrites.push(root_rewrite);
        self.root_ends_with_block = root_ends_with_block;
        Ok(())
    }

    fn child_shape(
        &self,
        context: &RewriteContext<'_>,
        shape: Shape,
        _span: Span,
    ) -> Result<Shape, ExceedsMaxWidthError> {
        let block_end = self.root_ends_with_block;
        Ok(get_block_child_shape(block_end, context, shape))
    }

    fn format_children(
        &mut self,
        context: &RewriteContext<'_>,
        child_shape: Shape,
    ) -> Result<(), RewriteError> {
        self.shared.format_children(context, child_shape)
    }

    fn format_last_child(
        &mut self,
        context: &RewriteContext<'_>,
        shape: Shape,
        child_shape: Shape,
    ) -> Result<(), RewriteError> {
        self.shared
            .format_last_child(true, context, shape, child_shape)
    }

    fn join_rewrites(&self, context: &RewriteContext<'_>, child_shape: Shape) -> RewriteResult {
        self.shared.join_rewrites(context, child_shape)
    }

    fn pure_root(&mut self) -> Option<String> {
        self.shared.pure_root()
    }
}

struct ChainFormatterVisual<'a> {
    shared: ChainFormatterShared<'a>,
    offset: usize,
}

impl<'a> ChainFormatterVisual<'a> {
    fn new(chain: &'a Chain) -> ChainFormatterVisual<'a> {
        ChainFormatterVisual {
            shared: ChainFormatterShared::new(chain),
            offset: 0,
        }
    }
}

impl ChainFormatter for ChainFormatterVisual<'_> {
    fn format_root(
        &mut self,
        parent: &ChainItem,
        context: &RewriteContext<'_>,
        shape: Shape,
    ) -> Result<(), RewriteError> {
        let parent_shape = shape.visual_indent(0);
        let mut root_rewrite = parent.rewrite_result(context, parent_shape)?;
        let multiline = root_rewrite.contains('\n');
        self.offset = if multiline {
            last_line_width(&root_rewrite, context.config.tab_spaces())
                .saturating_sub(shape.used_width())
        } else {
            trimmed_last_line_width(&root_rewrite)
        };

        if !multiline || parent.kind.is_block_like(context, &root_rewrite) {
            let Some(item) = self.shared.children.first() else {
                bug::report();
                return Err(RewriteError::Unknown);
            };
            if let ChainItemKind::Comment(..) = item.kind {
                self.shared.rewrites.push(root_rewrite);
                return Ok(());
            }
            let child_shape = parent_shape
                .visual_indent(self.offset)
                .sub_width(self.offset, item.span)?;
            let rewrite = item.rewrite_result(context, child_shape)?;
            if filtered_str_fits(
                &rewrite,
                context.config.max_width(),
                context.config.tab_spaces(),
                shape,
            ) {
                root_rewrite.push_str(&rewrite);
            } else {
                let rewrite = item.rewrite_result(context, parent_shape)?;
                root_rewrite.push_str(&rewrite);
                self.offset = 0;
            }

            self.shared.children = self.shared.children.cut(1..);
        }

        self.shared.rewrites.push(root_rewrite);
        Ok(())
    }

    fn child_shape(
        &self,
        context: &RewriteContext<'_>,
        shape: Shape,
        span: Span,
    ) -> Result<Shape, ExceedsMaxWidthError> {
        get_visual_style_child_shape(context, shape, self.offset, false, span)
    }

    fn format_children(
        &mut self,
        context: &RewriteContext<'_>,
        child_shape: Shape,
    ) -> Result<(), RewriteError> {
        self.shared.format_children(context, child_shape)
    }

    fn format_last_child(
        &mut self,
        context: &RewriteContext<'_>,
        shape: Shape,
        child_shape: Shape,
    ) -> Result<(), RewriteError> {
        self.shared
            .format_last_child(false, context, shape, child_shape)
    }

    fn join_rewrites(&self, context: &RewriteContext<'_>, child_shape: Shape) -> RewriteResult {
        self.shared.join_rewrites(context, child_shape)
    }

    fn pure_root(&mut self) -> Option<String> {
        self.shared.pure_root()
    }
}

fn trim_tries(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    let mut line_buffer = String::with_capacity(s.len());
    for (kind, rich_char) in CharClasses::new(s.chars()) {
        match rich_char.get_char() {
            '\n' => {
                if result.is_empty() || !line_buffer.trim().is_empty() {
                    result.push_str(&line_buffer);
                    result.push('\n');
                }
                line_buffer.clear();
            }
            '?' if kind == FullCodeCharKind::Normal => {}
            c => line_buffer.push(c),
        }
    }
    if !line_buffer.trim().is_empty() {
        result.push_str(&line_buffer);
    }
    result
}

fn should_add_parens(expr: &ast::Expr, context: &RewriteContext<'_>) -> bool {
    match expr.kind {
        ast::ExprKind::Lit(ref lit) => crate::expr::lit_ends_in_dot(lit, context),
        ast::ExprKind::Closure(ref cl) => match cl.body.kind {
            ast::ExprKind::Range(_, _, ast::RangeLimits::HalfOpen) => true,
            ast::ExprKind::Lit(ref lit) => crate::expr::lit_ends_in_dot(lit, context),
            _ => false,
        },
        _ => false,
    }
}
