use oxc_css_parser::ast::{ComponentValue, SassUnaryExpression, SassUnaryOperatorKind};
use oxc_formatter_core::SourceText;

use crate::format::to_span;

/// `1 / - 2` and `- 1 / 2` divide in Sass, `1 / -2` and `-1 / 2` are two numbers with a slash;
/// `- -$a` is a number, `--$a` a name.
pub(super) fn sign_needs_its_space(
    unary: &SassUnaryExpression<'_>,
    source: SourceText<'_>,
) -> bool {
    let end = u32::try_from(source.len()).unwrap_or(u32::MAX);
    let operand = unary.expr.span();
    if matches!(unary.op.kind, SassUnaryOperatorKind::Minus)
        && source.text_for(&to_span(operand)).starts_with('-')
    {
        return true;
    }
    is_number(&unary.expr)
        && (follows_a_number_and_a_slash(source.slice_range(0, unary.op.span.start))
            || precedes_a_slash_and_a_number(source.slice_range(operand.end, end)))
}

fn is_number(value: &ComponentValue<'_>) -> bool {
    matches!(
        value,
        ComponentValue::Number(_) | ComponentValue::Dimension(_) | ComponentValue::Percentage(_)
    )
}

fn precedes_a_slash_and_a_number(after: &str) -> bool {
    skip_gap(after)
        .strip_prefix('/')
        .map(skip_gap)
        .map(|rest| rest.strip_prefix(['-', '+']).map_or(rest, skip_gap))
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit() || c == '.'))
}

fn follows_a_number_and_a_slash(before: &str) -> bool {
    let Some(dividend) = trim_gap(before).strip_suffix('/').map(trim_gap) else {
        return false;
    };
    let is_part = |c: char| c.is_alphanumeric() || matches!(c, '.' | '%' | '_' | '-' | '$' | '+');
    dividend[dividend.trim_end_matches(is_part).len()..]
        .trim_start_matches(['-', '+'])
        .starts_with(|c: char| c.is_ascii_digit() || c == '.')
}

fn skip_gap(text: &str) -> &str {
    let text = text.trim_ascii_start();
    let rest = if let Some(comment) = text.strip_prefix("/*") {
        comment.split_once("*/")
    } else if let Some(comment) = text.strip_prefix("//") {
        comment.split_once('\n')
    } else {
        None
    };
    rest.map_or(text, |(_, rest)| skip_gap(rest))
}

fn trim_gap(text: &str) -> &str {
    let text = text.trim_ascii_end();
    if let Some(comment) = text.strip_suffix("*/") {
        return comment.rfind("/*").map_or(text, |start| trim_gap(&text[..start]));
    }
    let line = text.rfind('\n').map_or(0, |at| at + 1);
    match text[line..].rfind("//") {
        Some(start) if !text.ends_with('/') => trim_gap(&text[..line + start]),
        _ => text,
    }
}
