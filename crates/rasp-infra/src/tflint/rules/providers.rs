use std::collections::{BTreeMap, HashSet};

use super::Report;
use crate::hcl::ast::{Attribute, Expr, ExprKind, Item};
use crate::tflint::module::quoted;

const BUILTIN: &str = "terraform.io/builtin/terraform";

fn requirements<'m, 'a>(
    report: &Report<'_, 'm, 'a>,
) -> BTreeMap<&'a str, (usize, &'m Attribute<'a>)> {
    let mut found = BTreeMap::new();
    for unit in report.module.all("terraform") {
        for (file, block) in &unit.blocks {
            if block.name.text != "required_providers" {
                continue;
            }
            for item in &block.body.items {
                if let Item::Attribute(attribute) = item {
                    _ = found.insert(attribute.name.text, (*file, attribute));
                }
            }
        }
    }
    found
}

fn field<'e, 'a>(items: &'e [(Expr<'a>, Expr<'a>)], name: &str) -> Option<&'e Expr<'a>> {
    items
        .iter()
        .find(|(key, _)| match &key.kind {
            ExprKind::Variable(text) => *text == name,
            _ => quoted(key).as_deref() == Some(name),
        })
        .map(|(_, value)| value)
}

fn problem(value: &Expr<'_>, source: bool, version: bool) -> Option<&'static str> {
    let ExprKind::Object(items) = &value.kind else {
        return matches!(value.kind, ExprKind::Template(_))
            .then_some("is only a version: use an object with `source` and `version`");
    };
    let origin = field(items, "source");
    if origin.and_then(quoted).as_deref() == Some(BUILTIN) {
        return None;
    }
    if source && origin.is_none() {
        return Some("has no `source`");
    }
    (version && field(items, "version").is_none()).then_some("has no `version`")
}

pub(super) fn required(report: &mut Report<'_, '_, '_>) {
    let module = report.module;
    let (source, version) = (report.flag("source", true), report.flag("version", true));
    for unit in module.all("provider") {
        if unit.get("version").is_some() {
            report.add(
                unit.file,
                module.span(unit.file, unit.block),
                format!(
                    "set the version of the provider `{}` in `required_providers`",
                    unit.label(0)
                ),
            );
        }
    }
    let requirements = requirements(report);
    let mut last = BTreeMap::new();
    for provider in module.providers() {
        _ = last.insert(provider.name.clone(), provider);
    }
    for (name, provider) in last {
        let Some((file, attribute)) = requirements.get(name.as_str()) else {
            if name != "terraform" {
                report.add(
                    provider.file,
                    provider.span,
                    format!("the provider `{name}` is not in `required_providers`"),
                );
            }
            continue;
        };
        if let Some(problem) = problem(&attribute.value, source, version) {
            report.add(
                *file,
                attribute.value.span,
                format!("the provider `{name}` {problem}"),
            );
        }
    }
}

pub(super) fn unused(report: &mut Report<'_, '_, '_>) {
    let used: HashSet<String> = report
        .module
        .providers()
        .into_iter()
        .map(|provider| provider.name)
        .collect();
    for (name, (file, attribute)) in requirements(report) {
        if !used.contains(name) {
            report.add(
                file,
                attribute.name.span.to(attribute.value.span),
                format!("the provider `{name}` is required but never used"),
            );
        }
    }
}
