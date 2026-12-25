/*! Ported from `src/tools/rustfmt/src/pairs.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use crate::bug;
use crate::count::Count;
use crate::syntax::ast::{self, token};
use crate::syntax::span::Span;

use crate::config::IndentStyle;
use crate::config::options::SeparatorPlace;
use crate::rewrite::{Rewrite, RewriteContext, RewriteErrorExt, RewriteResult};
use crate::shape::Shape;
use crate::spanned::Spanned;
use crate::utils::{
    first_line_width, is_single_line, last_line_width, trimmed_last_line_width, wrap_str,
};

#[derive(Clone, Copy)]
pub(crate) struct PairParts<'a> {
    prefix: &'a str,
    infix: &'a str,
    suffix: &'a str,
}

impl<'a> PairParts<'a> {
    pub(crate) const fn new(prefix: &'a str, infix: &'a str, suffix: &'a str) -> Self {
        Self {
            prefix,
            infix,
            suffix,
        }
    }
    pub(crate) fn infix(infix: &'a str) -> PairParts<'a> {
        PairParts {
            prefix: "",
            infix,
            suffix: "",
        }
    }
}

pub(crate) fn rewrite_all_pairs(
    expr: &ast::Expr,
    shape: Shape,
    context: &RewriteContext<'_>,
) -> RewriteResult {
    expr.flatten(context, shape)
        .unknown_error()
        .and_then(|list| {
            if list.let_chain_count() > 0 && !list.can_rewrite_let_chain_single_line() {
                rewrite_pairs_multiline(&list, shape, context)
            } else {
                rewrite_pairs_one_line(&list, shape, context)
                    .unknown_error()
                    .or_else(|_| rewrite_pairs_multiline(&list, shape, context))
            }
        })
}

fn rewrite_pairs_one_line<T: Rewrite>(
    list: &PairList<'_, '_, T>,
    shape: Shape,
    context: &RewriteContext<'_>,
) -> Option<String> {
    if list.list.len() < 2 {
        bug::report();
    }

    let mut result = String::new();
    let base_shape = shape.block();

    for ((_, rewrite), s) in list.list.iter().zip(list.separators.iter()) {
        if let Ok(rewrite) = rewrite {
            if !is_single_line(rewrite) || result.len() > shape.width {
                return None;
            }

            result.push_str(rewrite);
            result.push(' ');
            result.push_str(s);
            result.push(' ');
        } else {
            return None;
        }
    }

    let prefix_len = result.len();
    let last_item = list.list.last()?.0;
    let cur_shape =
        base_shape.offset_left_opt(last_line_width(&result, context.config.tab_spaces()))?;
    let last_rewrite = last_item.rewrite(context, cur_shape)?;
    result.push_str(&last_rewrite);

    if first_line_width(&result) > shape.width {
        return None;
    }

    if !(is_single_line(&result) || last_rewrite.starts_with('{'))
        && (last_rewrite.starts_with('(') || prefix_len > context.config.tab_spaces())
    {
        return None;
    }

    wrap_str(
        result,
        context.config.max_width(),
        context.config.tab_spaces(),
        shape,
    )
}

fn rewrite_pairs_multiline<T: Rewrite>(
    list: &PairList<'_, '_, T>,
    shape: Shape,
    context: &RewriteContext<'_>,
) -> RewriteResult {
    let rhs_offset = shape.rhs_overhead(context.config);
    let nested_shape = (match context.config.indent_style() {
        IndentStyle::Visual => shape.visual_indent(0),
        IndentStyle::Block => shape.block_indent(context.config.tab_spaces()),
    })
    .with_max_width(context.config)
    .sub_width(rhs_offset, list.span)?;

    let indent_str = nested_shape.indent.to_string_with_newline(context.config);
    let mut result = String::new();

    let Some(((_, first_rw), rest)) = list.list.split_first() else {
        bug::report();
        return Ok(result);
    };
    result.push_str(first_rw.as_ref().map_err(std::clone::Clone::clone)?);

    for ((e, default_rw), s) in rest.iter().zip(list.separators.iter()) {
        let offset = if result.contains('\n') {
            0
        } else {
            shape.used_width()
        };
        if last_line_width(&result, context.config.tab_spaces()).plus(offset)
            <= nested_shape.used_width()
            && let Some(line_shape) =
                shape.offset_left_opt(s.len().plus(2).plus(trimmed_last_line_width(&result)))
            && let Ok(rewrite) = e.rewrite_result(context, line_shape)
        {
            result.push(' ');
            result.push_str(s);
            result.push(' ');
            result.push_str(&rewrite);
            continue;
        }

        match context.config.binop_separator() {
            SeparatorPlace::Back => {
                result.push(' ');
                result.push_str(s);
                result.push_str(&indent_str);
            }
            SeparatorPlace::Front => {
                result.push_str(&indent_str);
                result.push_str(s);
                result.push(' ');
            }
        }

        result.push_str(default_rw.as_ref().map_err(std::clone::Clone::clone)?);
    }
    Ok(result)
}

pub(crate) fn rewrite_pair<LHS, RHS>(
    lhs: &LHS,
    rhs: &RHS,
    pp: PairParts<'_>,
    context: &RewriteContext<'_>,
    shape: Shape,
    separator_place: SeparatorPlace,
) -> RewriteResult
where
    LHS: Rewrite + Spanned,
    RHS: Rewrite + Spanned,
{
    let tab_spaces = context.config.tab_spaces();
    let lhs_overhead = match separator_place {
        SeparatorPlace::Back => shape
            .used_width()
            .plus(pp.prefix.len())
            .plus(pp.infix.trim_end().len()),
        SeparatorPlace::Front => shape.used_width(),
    };
    let lhs_shape = Shape {
        width: context.budget(lhs_overhead),
        ..shape
    };
    let lhs_result = lhs
        .rewrite_result(context, lhs_shape)
        .map(|lhs_str| format!("{}{}", pp.prefix, lhs_str))?;

    let rhs_orig_result = shape
        .offset_left_opt(last_line_width(&lhs_result, tab_spaces).plus(pp.infix.len()))
        .and_then(|s| s.sub_width_opt(pp.suffix.len()))
        .and_then(|rhs_shape| rhs.rewrite_result(context, rhs_shape).ok());

    if let Some(ref rhs_result) = rhs_orig_result {
        let allow_same_line = lhs_result.len() <= tab_spaces
            || rhs_result
                .lines()
                .next()
                .is_some_and(|first_line| first_line.ends_with('{'));
        if !rhs_result.contains('\n') || allow_same_line {
            let one_line_width = last_line_width(&lhs_result, tab_spaces)
                .plus(pp.infix.len())
                .plus(first_line_width(rhs_result))
                .plus(pp.suffix.len());
            if one_line_width <= shape.width {
                return Ok(format!(
                    "{}{}{}{}",
                    lhs_result, pp.infix, rhs_result, pp.suffix
                ));
            }
        }
    }

    let mut rhs_shape = match context.config.indent_style() {
        IndentStyle::Visual => shape
            .sub_width(pp.suffix.len().plus(pp.prefix.len()), rhs.span())?
            .visual_indent(pp.prefix.len()),
        IndentStyle::Block => {
            let rhs_overhead = shape.rhs_overhead(context.config);
            Shape::indented(shape.indent.block_indent(context.config), context.config)
                .sub_width(rhs_overhead, rhs.span())?
        }
    };
    let infix = match separator_place {
        SeparatorPlace::Back => pp.infix.trim_end(),
        SeparatorPlace::Front => pp.infix.trim_start(),
    };
    if separator_place == SeparatorPlace::Front {
        rhs_shape = rhs_shape.offset_left(infix.len(), rhs.span())?;
    }
    let rhs_result = rhs.rewrite_result(context, rhs_shape)?;
    let indent_str = rhs_shape.indent.to_string_with_newline(context.config);
    let infix_with_sep = match separator_place {
        SeparatorPlace::Back => format!("{infix}{indent_str}"),
        SeparatorPlace::Front => format!("{indent_str}{infix}"),
    };
    Ok(format!(
        "{}{}{}{}",
        lhs_result, infix_with_sep, rhs_result, pp.suffix
    ))
}

trait FlattenPair: Rewrite + Sized {
    fn flatten(&self, _: &RewriteContext<'_>, _: Shape) -> Option<PairList<'_, '_, Self>> {
        None
    }
}

struct PairList<'a, 'b, T: Rewrite> {
    list: Vec<(&'b T, RewriteResult)>,
    separators: Vec<&'a str>,
    span: Span,
}

fn is_ident_or_bool_lit(expr: &ast::Expr) -> bool {
    match &expr.kind {
        ast::ExprKind::Path(None, path) if path.segments.len() == 1 => true,
        ast::ExprKind::Lit(token::Lit {
            kind: token::LitKind::Bool,
            ..
        }) => true,
        ast::ExprKind::Unary(_, expr)
        | ast::ExprKind::AddrOf(_, _, expr)
        | ast::ExprKind::Paren(expr)
        | ast::ExprKind::Try(expr) => is_ident_or_bool_lit(expr),
        _ => false,
    }
}

impl PairList<'_, '_, ast::Expr> {
    fn let_chain_count(&self) -> usize {
        self.list
            .iter()
            .filter(|(expr, _)| matches!(expr.kind, ast::ExprKind::Let(..)))
            .count()
    }

    fn can_rewrite_let_chain_single_line(&self) -> bool {
        let [(first, _), (second, _)] = self.list.as_slice() else {
            return false;
        };

        let fist_item_is_ident_or_bool_lit = is_ident_or_bool_lit(first);
        let second_item_is_let_chain = matches!(second.kind, ast::ExprKind::Let(..));

        fist_item_is_ident_or_bool_lit && second_item_is_let_chain
    }
}

impl FlattenPair for ast::Expr {
    fn flatten(
        &self,
        context: &RewriteContext<'_>,
        shape: Shape,
    ) -> Option<PairList<'_, '_, ast::Expr>> {
        let top_op = match self.kind {
            ast::ExprKind::Binary(op, _, _) => op.node,
            _ => return None,
        };

        let default_rewrite = |node: &ast::Expr, sep: usize, is_first: bool| {
            if is_first {
                return node.rewrite_result(context, shape);
            }
            let nested_overhead = sep.plus(1);
            let rhs_offset = shape.rhs_overhead(context.config);
            let nested_shape = (match context.config.indent_style() {
                IndentStyle::Visual => shape.visual_indent(0),
                IndentStyle::Block => shape.block_indent(context.config.tab_spaces()),
            })
            .with_max_width(context.config)
            .sub_width(rhs_offset, node.span)?;
            let default_shape = match context.config.binop_separator() {
                SeparatorPlace::Back => nested_shape.sub_width(nested_overhead, node.span)?,
                SeparatorPlace::Front => nested_shape.offset_left(nested_overhead, node.span)?,
            };
            node.rewrite_result(context, default_shape)
        };

        let mut stack = vec![];
        let mut list = vec![];
        let mut separators = vec![];
        let mut node = self;
        let span = self.span();
        loop {
            match node.kind {
                ast::ExprKind::Binary(op, ref lhs, ref rhs) if op.node == top_op => {
                    stack.push((op, rhs));
                    node = lhs;
                }
                _ => {
                    let op_len = separators.last().map_or(0, |s: &&str| s.len());
                    let rw = default_rewrite(node, op_len, list.is_empty());
                    list.push((node, rw));
                    if let Some((op, rhs)) = stack.pop() {
                        separators.push(op.node.as_str());
                        node = rhs;
                    } else {
                        break;
                    }
                }
            }
        }

        if list.len() != separators.len().plus(1) {
            bug::report();
        }
        Some(PairList {
            list,
            separators,
            span,
        })
    }
}

impl FlattenPair for ast::Ty {}
impl FlattenPair for ast::Pat {}
