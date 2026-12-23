/*! Ported from `src/tools/rustfmt/src/closures.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use crate::count::Count;
use crate::syntax::ast::{self, Label};
use crate::syntax::span::Span;
use thin_vec::thin_vec;

use crate::attr::get_attrs_from_stmt;
use crate::config::StyleEdition;
use crate::config::options::{DefinitiveListTactic, ListTactic};
use crate::expr::{block_contains_comment, is_simple_block, is_unsafe_block, rewrite_cond};
use crate::items::{span_hi_for_param, span_lo_for_param};
use crate::lists::{ListFormatting, Separator, definitive_tactic, itemize_list, write_list};
use crate::overflow::OverflowableItem;
use crate::rewrite::{Rewrite, RewriteContext, RewriteError, RewriteErrorExt, RewriteResult};
use crate::shape::Shape;
use crate::types::rewrite_bound_params;
use crate::utils::{format_coro, last_line_width, left_most_sub_expr, outer_attributes, stmt_expr};

pub(crate) fn rewrite_closure(
    binder: &ast::ClosureBinder,
    constness: ast::Const,
    capture: ast::CaptureBy,
    coroutine_marker: Option<&ast::CoroutineMarker>,
    movability: ast::Movability,
    fn_decl: &ast::FnDecl,
    body: &ast::Expr,
    span: Span,
    context: &RewriteContext<'_>,
    shape: Shape,
) -> RewriteResult {
    let (prefix, extra_offset) = rewrite_closure_fn_decl(
        binder,
        constness,
        capture,
        coroutine_marker,
        movability,
        fn_decl,
        body,
        span,
        context,
        shape,
    )?;
    let body_shape = shape.offset_left(extra_offset, span)?;

    if let ast::ExprKind::Block(ref block, _) = body.kind {
        if block.stmts.is_empty() && !block_contains_comment(context, block) {
            return body
                .rewrite_result(context, shape)
                .map(|s| format!("{prefix} {s}"));
        }

        let result = match fn_decl.output {
            ast::FnRetTy::Default(_) if !context.inside_macro() => {
                try_rewrite_without_block(body, &prefix, context, shape, body_shape)
            }
            _ => Err(RewriteError::Unknown),
        };

        result.or_else(|_| rewrite_closure_block(body, &prefix, context, body_shape))
    } else {
        rewrite_closure_expr(body, &prefix, context, body_shape)
            .or_else(|_| rewrite_closure_with_block(body, &prefix, context, body_shape))
    }
}

fn try_rewrite_without_block(
    expr: &ast::Expr,
    prefix: &str,
    context: &RewriteContext<'_>,
    shape: Shape,
    body_shape: Shape,
) -> RewriteResult {
    let expr = get_inner_expr(expr, prefix, context);

    if is_block_closure_forced(context, expr) {
        rewrite_closure_with_block(expr, prefix, context, shape)
    } else {
        rewrite_closure_expr(expr, prefix, context, body_shape)
    }
}

fn get_inner_expr<'a>(
    expr: &'a ast::Expr,
    prefix: &str,
    context: &RewriteContext<'_>,
) -> &'a ast::Expr {
    if let ast::ExprKind::Block(ref block, ref label) = expr.kind
        && !needs_block(block, label.as_ref(), prefix, context)
        && let Some(expr) = block.stmts.first().and_then(stmt_expr)
    {
        return get_inner_expr(expr, prefix, context);
    }

    expr
}

fn needs_block(
    block: &ast::Block,
    label: Option<&Label>,
    prefix: &str,
    context: &RewriteContext<'_>,
) -> bool {
    let has_attributes = block
        .stmts
        .first()
        .is_some_and(|first_stmt| !get_attrs_from_stmt(first_stmt).is_empty());

    is_unsafe_block(block)
        || block.stmts.len() > 1
        || has_attributes
        || block_contains_comment(context, block)
        || prefix.contains('\n')
        || label.is_some()
}

fn veto_block(e: &ast::Expr) -> bool {
    matches!(
        e.kind,
        ast::ExprKind::Call(..)
            | ast::ExprKind::Binary(..)
            | ast::ExprKind::Cast(..)
            | ast::ExprKind::Type(..)
            | ast::ExprKind::Assign(..)
            | ast::ExprKind::AssignOp(..)
            | ast::ExprKind::Field(..)
            | ast::ExprKind::Index(..)
            | ast::ExprKind::Range(..)
            | ast::ExprKind::Try(..)
    )
}

fn rewrite_closure_with_block(
    body: &ast::Expr,
    prefix: &str,
    context: &RewriteContext<'_>,
    shape: Shape,
) -> RewriteResult {
    let left_most = left_most_sub_expr(body);
    let veto_block = veto_block(body) && !expr_requires_semi_to_be_stmt(left_most);
    if veto_block {
        return Err(RewriteError::Unknown);
    }

    let outer_attrs = outer_attributes(&body.attrs);
    let block = ast::Block {
        stmts: thin_vec![ast::Stmt {
            kind: ast::StmtKind::Expr(Box::new(body.clone())),
            span: body.span,
        }],
        rules: ast::BlockCheckMode::Default,
        span: outer_attrs
            .first()
            .map_or(body.span, |attr| attr.span.to(body.span)),
    };
    let block = crate::expr::rewrite_block_with_visitor(
        context,
        "",
        &block,
        Some(&outer_attrs),
        None,
        shape,
        false,
    )?;
    Ok(format!("{prefix} {block}"))
}

fn rewrite_closure_expr(
    expr: &ast::Expr,
    prefix: &str,
    context: &RewriteContext<'_>,
    shape: Shape,
) -> RewriteResult {
    fn allow_multi_line(expr: &ast::Expr) -> bool {
        match expr.kind {
            ast::ExprKind::Match(..)
            | ast::ExprKind::Gen(..)
            | ast::ExprKind::Block(..)
            | ast::ExprKind::TryBlock(..)
            | ast::ExprKind::Loop(..)
            | ast::ExprKind::Struct(..) => true,

            ast::ExprKind::AddrOf(_, _, ref expr)
            | ast::ExprKind::Try(ref expr)
            | ast::ExprKind::Unary(_, ref expr)
            | ast::ExprKind::Cast(ref expr, _) => allow_multi_line(expr),

            _ => false,
        }
    }

    let veto_multiline = (!allow_multi_line(expr) && !context.inside_macro())
        || context.config.force_multiline_blocks();
    expr.rewrite_result(context, shape)
        .and_then(|rw| {
            if veto_multiline && rw.contains('\n') {
                Err(RewriteError::Unknown)
            } else {
                Ok(rw)
            }
        })
        .map(|rw| format!("{prefix} {rw}"))
}

fn rewrite_closure_block(
    block: &ast::Expr,
    prefix: &str,
    context: &RewriteContext<'_>,
    shape: Shape,
) -> RewriteResult {
    Ok(format!(
        "{} {}",
        prefix,
        block.rewrite_result(context, shape)?
    ))
}

fn rewrite_closure_fn_decl(
    binder: &ast::ClosureBinder,
    constness: ast::Const,
    capture: ast::CaptureBy,
    coroutine_marker: Option<&ast::CoroutineMarker>,
    movability: ast::Movability,
    fn_decl: &ast::FnDecl,
    body: &ast::Expr,
    span: Span,
    context: &RewriteContext<'_>,
    shape: Shape,
) -> Result<(String, usize), RewriteError> {
    let binder = match binder {
        ast::ClosureBinder::For { generic_params, .. } if generic_params.is_empty() => {
            "for<> ".to_owned()
        }
        ast::ClosureBinder::For { generic_params, .. } => {
            let lifetime_str =
                rewrite_bound_params(context, shape, generic_params).unknown_error()?;
            format!("for<{lifetime_str}> ")
        }
        ast::ClosureBinder::NotPresent => String::new(),
    };

    let const_ = if matches!(constness, ast::Const::Yes(_)) {
        "const "
    } else {
        ""
    };

    let immovable = if movability == ast::Movability::Static {
        "static "
    } else {
        ""
    };
    let coro = coroutine_marker.map_or_default(|marker| format_coro(*marker));
    let capture_str = match capture {
        ast::CaptureBy::Value { .. } => "move ",
        ast::CaptureBy::Use { .. } => "use ",
        ast::CaptureBy::Ref => "",
    };
    let offset = binder
        .len()
        .plus(const_.len())
        .plus(immovable.len())
        .plus(coro.len())
        .plus(capture_str.len());
    let nested_shape = shape.shrink_left(offset, span)?.sub_width(4, span)?;

    let param_offset = nested_shape.indent + 1;
    let param_shape = nested_shape.offset_left(1, span)?.visual_indent(0);
    let ret_str = fn_decl.output.rewrite_result(context, param_shape)?;

    let param_items = itemize_list(
        context.snippet_provider,
        fn_decl.inputs.iter(),
        "|",
        ",",
        |param| span_lo_for_param(param),
        |param| span_hi_for_param(context, param),
        |param| param.rewrite_result(context, param_shape),
        context.snippet_provider.span_after(span, "|"),
        body.span.lo(),
        false,
    );
    let item_vec = param_items.collect::<Vec<_>>();
    let horizontal_budget = nested_shape.width.saturating_sub(ret_str.len().plus(1));
    let tactic = definitive_tactic(
        &item_vec,
        ListTactic::HorizontalVertical,
        Separator::Comma,
        horizontal_budget,
    );
    let param_shape = match tactic {
        DefinitiveListTactic::Horizontal => param_shape.sub_width(ret_str.len().plus(1), span)?,
        _ => param_shape,
    };

    let fmt = ListFormatting::new(param_shape, context.config)
        .tactic(tactic)
        .preserve_newline(true);
    let list_str = write_list(&item_vec, &fmt)?;
    let mut prefix = format!("{binder}{const_}{immovable}{coro}{capture_str}|{list_str}|");

    if !ret_str.is_empty() {
        if prefix.contains('\n') {
            prefix.push('\n');
            prefix.push_str(&param_offset.to_string(context.config));
        } else {
            prefix.push(' ');
        }
        prefix.push_str(&ret_str);
    }
    let extra_offset = last_line_width(&prefix, context.config.tab_spaces()).plus(1);

    Ok((prefix, extra_offset))
}

pub(crate) fn rewrite_last_closure(
    context: &RewriteContext<'_>,
    expr: &ast::Expr,
    shape: Shape,
) -> RewriteResult {
    if let ast::ExprKind::Closure(ref closure) = expr.kind {
        let ast::Closure {
            ref binder,
            constness,
            capture_clause,
            ref coroutine_marker,
            movability,
            ref fn_decl,
            ref body,
            fn_decl_span: _,
            fn_arg_span: _,
        } = **closure;
        let body = match body.kind {
            ast::ExprKind::Block(ref block, ref label)
                if !is_unsafe_block(block)
                    && !context.inside_macro()
                    && is_simple_block(context, block, Some(&body.attrs))
                    && label.is_none() =>
            {
                block.stmts.first().and_then(stmt_expr).unwrap_or(body)
            }
            _ => body,
        };
        let (prefix, extra_offset) = rewrite_closure_fn_decl(
            binder,
            constness,
            capture_clause,
            coroutine_marker.as_ref(),
            movability,
            fn_decl,
            body,
            expr.span,
            context,
            shape,
        )?;
        if prefix.contains('\n') {
            return Err(RewriteError::Unknown);
        }

        let body_shape = shape.offset_left(extra_offset, expr.span)?;

        if is_block_closure_forced(context, body) {
            return rewrite_closure_with_block(body, &prefix, context, body_shape).map(
                |body_str| match fn_decl.output {
                    ast::FnRetTy::Default(..) if body_str.lines().count() <= 7 => {
                        match rewrite_closure_expr(body, &prefix, context, shape) {
                            Ok(single_line_body_str) if !single_line_body_str.contains('\n') => {
                                single_line_body_str
                            }
                            _ => body_str,
                        }
                    }
                    _ => body_str,
                },
            );
        }

        let is_multi_lined_cond = rewrite_cond(context, body, body_shape)
            .is_some_and(|cond| cond.contains('\n') || cond.len() > body_shape.width);
        if is_multi_lined_cond {
            return rewrite_closure_with_block(body, &prefix, context, body_shape);
        }

        return expr.rewrite_result(context, shape);
    }
    Err(RewriteError::Unknown)
}

pub(crate) fn args_have_many_closure(args: &[OverflowableItem<'_>]) -> bool {
    args.iter()
        .filter_map(OverflowableItem::to_expr)
        .filter(|expr| matches!(expr.kind, ast::ExprKind::Closure(..)))
        .count()
        > 1
}

fn is_block_closure_forced(context: &RewriteContext<'_>, expr: &ast::Expr) -> bool {
    if context.inside_macro() {
        false
    } else {
        is_block_closure_forced_inner(expr, context.config.style_edition())
    }
}

fn is_block_closure_forced_inner(expr: &ast::Expr, style_edition: StyleEdition) -> bool {
    match expr.kind {
        ast::ExprKind::If(..) | ast::ExprKind::While(..) | ast::ExprKind::ForLoop { .. } => true,
        ast::ExprKind::Loop(..) if style_edition >= StyleEdition::Edition2024 => true,
        ast::ExprKind::AddrOf(_, _, ref expr)
        | ast::ExprKind::Try(ref expr)
        | ast::ExprKind::Unary(_, ref expr)
        | ast::ExprKind::Cast(ref expr, _) => is_block_closure_forced_inner(expr, style_edition),
        _ => false,
    }
}

fn expr_requires_semi_to_be_stmt(e: &ast::Expr) -> bool {
    !matches!(
        e.kind,
        ast::ExprKind::If(..)
            | ast::ExprKind::Match(..)
            | ast::ExprKind::Block(..)
            | ast::ExprKind::While(..)
            | ast::ExprKind::Loop(..)
            | ast::ExprKind::ForLoop { .. }
            | ast::ExprKind::TryBlock(..)
    )
}
