use std::collections::HashSet;

use super::Report;
use crate::hcl::ast::{Expr, ExprKind, Operator, Part, Step};
use crate::text::Span;
use crate::tflint::eval::Evaluator;
use crate::tflint::expression::walk;
use crate::tflint::source::Source;

fn each<'a>(
    report: &mut Report<'_, '_, 'a>,
    json: bool,
    mut check: impl FnMut(&Expr<'a>, &Source, &mut dyn FnMut(Span)),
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
        walk(value, &mut |expr| {
            check(expr, file.source, &mut |span| found.push((index, span)));
        });
    }
    for (index, span) in found {
        report.add(index, span, message);
    }
}

pub(super) fn index(report: &mut Report<'_, '_, '_>) {
    let check = |expr: &Expr<'_>, source: &Source, add: &mut dyn FnMut(Span)| {
        let ExprKind::Access(access) = &expr.kind else {
            return;
        };
        let json = source.is_json();
        let text = if json { &source.shadow } else { &source.text };
        let mut splat = false;
        let mut end = access.base.span.end;
        for link in &access.steps {
            let from = std::mem::replace(&mut end, link.end);
            let wanted = match link.step {
                Step::LegacyIndex(_) => !json || !splat,
                Step::AttributeSplat => {
                    splat = true;
                    !json
                }
                _ => false,
            };
            let dot = text.get(from..link.end).and_then(|text| text.rfind('.'));
            if let (true, Some(dot)) = (wanted, dot)
                && source.text.as_bytes().get(from + dot) == Some(&b'.')
            {
                add(Span::new(from + dot, link.end));
            }
        }
    };
    each(
        report,
        true,
        check,
        "use brackets to read an item of a list",
    );
}

pub(super) fn interpolation(report: &mut Report<'_, '_, '_>) {
    let check = |expr: &Expr<'_>, _: &Source, add: &mut dyn FnMut(Span)| {
        if let ExprKind::Template(template) = &expr.kind
            && !template.heredoc
            && matches!(template.parts[..], [Part::Interpolation(_)])
        {
            add(expr.span);
        }
    };
    each(
        report,
        false,
        check,
        "write this value without `\"${` and `}\"`",
    );
}

pub(super) fn lookup(report: &mut Report<'_, '_, '_>) {
    let check = |expr: &Expr<'_>, _: &Source, add: &mut dyn FnMut(Span)| {
        if let ExprKind::Call(call) = &expr.kind
            && call.name.text == "lookup"
            && call.arguments.len() == 2
        {
            add(expr.span);
        }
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
    let check = |expr: &Expr<'_>, _: &Source, add: &mut dyn FnMut(Span)| {
        let ExprKind::Binary(chain) = &expr.kind else {
            return;
        };
        let mut empty = is_empty_list(&chain.first);
        for (operator, right) in &chain.rest {
            if matches!(operator, Operator::Equal | Operator::NotEqual)
                && (std::mem::take(&mut empty) || is_empty_list(right))
            {
                add(chain.first.span.to(right.span));
            }
            empty = false;
        }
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
