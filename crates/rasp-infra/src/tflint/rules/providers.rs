use std::collections::{BTreeMap, HashSet};

use super::Report;
use crate::hcl::ast::{Attribute, Block, Body, Expr, ExprKind, Item};
use crate::tflint::Finding;
use crate::tflint::module::{Module, quoted};

const BUILTIN: &str = "terraform.io/builtin/terraform";
const REGISTRY: &str = "registry.terraform.io";

type Requirements<'m, 'a> = BTreeMap<&'a str, (usize, &'m Attribute<'a>)>;

fn requirements<'m, 'a>(report: &Report<'_, 'm, 'a>, always: bool) -> Requirements<'m, 'a> {
    let required = |body: &'m Body<'a>| {
        blocks(body, "terraform")
            .flat_map(|block| blocks(&block.body, "required_providers"))
            .flat_map(|block| &block.body.items)
    };
    let mut found = BTreeMap::new();
    let mut repeated = HashSet::new();
    let files = report.module.files;
    let started = files.iter().any(|file| {
        let own = blocks(&file.tree.body, "terraform")
            .any(|block| blocks(&block.body, "required_providers").next().is_some());
        own && !file.source.is_override()
    });
    for (index, file) in files.iter().enumerate() {
        let changes = file.source.is_override();
        if changes && !started && !always {
            break;
        }
        for item in required(&file.tree.body) {
            let Item::Attribute(attribute) = item else {
                continue;
            };
            let name = attribute.name.text;
            if changes && !always && repeated.contains(name) {
                continue;
            }
            if found.insert(name, (index, attribute)).is_some() && !changes {
                _ = repeated.insert(name);
            }
        }
    }
    found
}

fn blocks<'m, 'a>(body: &'m Body<'a>, name: &str) -> impl Iterator<Item = &'m Block<'a>> {
    body.items.iter().filter_map(move |item| match item {
        Item::Block(block) if block.name.text == name => Some(block),
        _ => None,
    })
}

fn field<'e, 'a>(items: &'e [(Expr<'a>, Expr<'a>)], name: &str) -> Option<&'e Expr<'a>> {
    items
        .iter()
        .rfind(|(key, _)| match &key.kind {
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
    match (
        source && origin.is_none(),
        version && field(items, "version").is_none(),
    ) {
        (true, true) => Some("has no `source` and no `version`"),
        (true, false) => Some("has no `source`"),
        (false, true) => Some("has no `version`"),
        (false, false) => None,
    }
}

fn is_label(text: &str, may_have_underscore: bool) -> bool {
    text.starts_with(char::is_alphanumeric)
        && text.ends_with(char::is_alphanumeric)
        && !text.contains("--")
        && text
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || (c == '_' && may_have_underscore))
}

fn is_source(text: &str) -> bool {
    let parts: Vec<&str> = text.split('/').collect();
    match parts[..] {
        [kind] => is_label(kind, false),
        [space, kind] | [_, space, kind] => {
            let is_legacy = space == "-" && matches!(parts[..], [_, _] | [REGISTRY, ..]);
            (is_legacy || is_label(space, true))
                && is_label(kind, false)
                && !kind.to_lowercase().starts_with("terraform-")
        }
        _ => false,
    }
}

pub(in crate::tflint) fn check_sources(module: &Module<'_, '_>) -> Vec<Finding> {
    let mut findings = Vec::new();
    for (index, file) in module.files.iter().enumerate() {
        let required = blocks(&file.tree.body, "terraform")
            .flat_map(|block| blocks(&block.body, "required_providers"))
            .flat_map(|block| &block.body.items);
        for item in required {
            if let Item::Attribute(attribute) = item
                && let ExprKind::Object(items) = &attribute.value.kind
                && let Some(value) = field(items, "source")
                && let Some(source) = quoted(value)
                && !is_source(&source)
            {
                let message =
                    format!("`{source}` is not the address of a provider, such as `hashicorp/aws`");
                findings.push(module.error(index, value.span, message));
            }
        }
    }
    findings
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
    let requirements = requirements(report, false);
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
    for (name, (file, attribute)) in requirements(report, true) {
        if !used.contains(name) {
            report.add(
                file,
                attribute.name.span.to(attribute.value.span),
                format!("the provider `{name}` is required but never used"),
            );
        }
    }
}
