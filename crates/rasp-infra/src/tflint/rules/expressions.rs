use std::collections::HashSet;

use super::Report;
use crate::hcl::ast::{Expr, ExprKind, Operator, Part, Step};
use crate::text::Span;
use crate::tflint::eval::Evaluator;
use crate::tflint::expression::walk;

fn each<'a>(
    report: &mut Report<'_, '_, 'a>,
    json: bool,
    mut check: impl FnMut(&Expr<'a>, &str) -> Option<Span>,
    message: &str,
) {
    let mut found = Vec::new();
    for (index, value) in report.module.values() {
        let Some(file) = report.module.files.get(index) else {
            continue;
        };
        if file.source.is_json() && !json {
            continue;
        }
        let text = if file.source.is_json() {
            &file.source.shadow
        } else {
            &file.source.text
        };
        walk(value, &mut |expr| {
            found.extend(check(expr, text).map(|span| (index, span)));
        });
    }
    for (index, span) in found {
        report.add(index, span, message);
    }
}

pub(super) fn index(report: &mut Report<'_, '_, '_>) {
    let check = |expr: &Expr<'_>, text: &str| {
        let ExprKind::Access(base, Step::LegacyIndex(_) | Step::AttributeSplat) = &expr.kind else {
            return None;
        };
        let between = text.get(base.span.end..expr.span.end)?;
        let dot = between.rfind('.')?;
        Some(Span::new(base.span.end + dot, expr.span.end))
    };
    each(
        report,
        true,
        check,
        "use brackets to read an item of a list",
    );
}

pub(super) fn interpolation(report: &mut Report<'_, '_, '_>) {
    let check = |expr: &Expr<'_>, _: &str| match &expr.kind {
        ExprKind::Template(template)
            if !template.heredoc && matches!(template.parts[..], [Part::Interpolation(_)]) =>
        {
            Some(expr.span)
        }
        _ => None,
    };
    each(
        report,
        false,
        check,
        "write this value without `\"${` and `}\"`",
    );
}

pub(super) fn lookup(report: &mut Report<'_, '_, '_>) {
    let check = |expr: &Expr<'_>, _: &str| match &expr.kind {
        ExprKind::Call(call) if call.name.text == "lookup" && call.arguments.len() == 2 => {
            Some(expr.span)
        }
        _ => None,
    };
    each(
        report,
        false,
        check,
        "use `map[\"key\"]`, or give `lookup` a default value",
    );
}

fn is_empty_list(expr: &Expr<'_>) -> bool {
    matches!(&expr.kind, ExprKind::Tuple(items) if items.is_empty())
}

pub(super) fn empty_list(report: &mut Report<'_, '_, '_>) {
    let check = |expr: &Expr<'_>, _: &str| match &expr.kind {
        ExprKind::Binary(Operator::Equal | Operator::NotEqual, parts)
            if parts.iter().any(is_empty_list) =>
        {
            Some(expr.span)
        }
        _ => None,
    };
    each(
        report,
        false,
        check,
        "a list is never equal to `[]`: compare its `length` with 0",
    );
}

pub(super) fn duplicate_keys(report: &mut Report<'_, '_, '_>) {
    let module = report.module;
    let mut evaluator = None;
    let mut found = Vec::new();
    let scope = report.scope;
    for (index, value) in module.values() {
        if module
            .files
            .get(index)
            .is_some_and(|file| file.source.is_json())
        {
            continue;
        }
        walk(value, &mut |expr| {
            let ExprKind::Object(items) = &expr.kind else {
                return;
            };
            if items.len() < 2 {
                return;
            }
            let mut known = HashSet::new();
            for (key, _) in items {
                let name = match &key.kind {
                    ExprKind::Variable(name) => Some((*name).to_owned()),
                    ExprKind::Bool(value) => Some(value.to_string()),
                    ExprKind::Null => Some("null".to_owned()),
                    _ => evaluator
                        .get_or_insert_with(|| Evaluator::new(Some(scope)))
                        .quiet(index, key)
                        .and_then(|value| value.text()),
                };
                if let Some(name) = name
                    && !known.insert(name.clone())
                {
                    found.push((index, key.span, name));
                }
            }
        });
    }
    for (index, span, name) in found {
        report.add(
            index,
            span,
            format!("the key `{name}` is set more than once, and only the last one is kept"),
        );
    }
}
