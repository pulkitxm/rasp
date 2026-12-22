use std::collections::{BTreeMap, HashMap, HashSet};

use super::Report;
use crate::hcl::ast::Item;
use crate::text::Span;
use crate::tflint::eval::constant;
use crate::tflint::expression::references;
use crate::tflint::module::{Unit, attribute_span};

pub(super) fn typed(report: &mut Report<'_, '_, '_>) {
    let module = report.module;
    for unit in module.all("variable") {
        if unit.get("type").is_none() {
            report.add(
                unit.file,
                module.span(unit.file, unit.block),
                format!("the variable `{}` has no type", unit.label(0)),
            );
        }
    }
}

pub(super) fn documented_variables(report: &mut Report<'_, '_, '_>) {
    documented(report, "variable");
}

pub(super) fn documented_outputs(report: &mut Report<'_, '_, '_>) {
    documented(report, "output");
}

fn documented(report: &mut Report<'_, '_, '_>, kind: &str) {
    let module = report.module;
    let unique = report.flag("unique", false);
    let mut known: BTreeMap<String, Vec<(usize, Span, &str)>> = BTreeMap::new();
    for unit in module.all(kind) {
        let description = unit.get("description");
        let text = description
            .and_then(|(_, attribute)| constant(&attribute.value).ok())
            .and_then(|value| value.text())
            .unwrap_or_default();
        match description {
            Some((file, attribute)) if !text.is_empty() => known.entry(text).or_default().push((
                file,
                attribute_span(attribute),
                unit.label(0),
            )),
            _ => report.add(
                unit.file,
                module.span(unit.file, unit.block),
                format!("the {kind} `{}` has no description", unit.label(0)),
            ),
        }
    }
    if !unique {
        return;
    }
    for same in known.values().filter(|same| same.len() > 1) {
        for (file, span, name) in same {
            report.add(
                *file,
                *span,
                format!("the {kind} `{name}` has the same description as another {kind}"),
            );
        }
    }
}

#[derive(Default)]
struct Used<'a> {
    names: HashSet<(&'a str, &'a str)>,
    data: HashSet<(&'a str, &'a str)>,
}

fn used<'a>(report: &Report<'_, '_, 'a>) -> Used<'a> {
    let mut own: HashMap<(usize, usize), &str> = HashMap::new();
    for unit in report.module.all("variable") {
        for (file, block) in unit
            .blocks
            .iter()
            .filter(|(_, block)| block.name.text == "validation")
        {
            for item in &block.body.items {
                if let Item::Attribute(attribute) = item
                    && matches!(attribute.name.text, "condition" | "error_message")
                {
                    _ = own.insert((*file, attribute.value.span.start), unit.label(0));
                }
            }
        }
    }
    let mut used = Used::default();
    for (file, value) in report.module.values() {
        let own = own.get(&(file, value.span.start));
        for found in references(value) {
            let Some(name) = found.name(0) else {
                continue;
            };
            if found.root == "var" && own.is_some_and(|own| *own == name) {
                continue;
            }
            _ = used.names.insert((found.root, name));
            if let (true, Some(label)) = (found.root == "data", found.name(1)) {
                _ = used.data.insert((name, label));
            }
        }
    }
    used
}

fn aliases<'a>(report: &Report<'_, '_, 'a>) -> HashSet<(String, &'a str)> {
    report
        .module
        .providers()
        .into_iter()
        .filter_map(|provider| Some((provider.name, provider.alias?)))
        .collect()
}

pub(super) fn unused(report: &mut Report<'_, '_, '_>) {
    let module = report.module;
    let used = used(report);
    let aliases = aliases(report);
    let mut found: BTreeMap<(&str, String), (usize, Span)> = BTreeMap::new();
    let whole = |unit: &Unit<'_, '_>| (unit.file, module.span(unit.file, unit.block));
    for unit in module.units() {
        match unit.block.name.text {
            "variable" if !used.names.contains(&("var", unit.label(0))) => {
                _ = found.insert(("variable", unit.label(0).to_owned()), whole(unit));
            }
            "data" if !used.data.contains(&(unit.label(0), unit.label(1))) => {
                let name = format!("{}.{}", unit.label(0), unit.label(1));
                _ = found.insert(("data source", name), whole(unit));
            }
            "check" => {
                for (file, block) in &unit.blocks {
                    let label = |index: usize| block.labels.get(index).map_or("", |l| l.text);
                    if block.name.text == "data" && !used.data.contains(&(label(0), label(1))) {
                        let name = format!("{}.{}", label(0), label(1));
                        _ = found.insert(("data source", name), (*file, module.span(*file, block)));
                    }
                }
            }
            "locals" => {
                for (file, attribute) in &unit.attributes {
                    if !used.names.contains(&("local", attribute.name.text)) {
                        _ = found.insert(
                            ("local value", attribute.name.text.to_owned()),
                            (*file, attribute_span(attribute)),
                        );
                    }
                }
            }
            "provider" => {
                let alias = unit
                    .get("alias")
                    .and_then(|(_, attribute)| constant(&attribute.value).ok()?.text());
                if let Some(alias) = alias
                    && !used.names.contains(&(unit.label(0), alias.as_str()))
                    && !aliases.contains(&(unit.label(0).to_owned(), alias.as_str()))
                {
                    let name = format!("{}.{alias}", unit.label(0));
                    _ = found.insert(("provider", name), whole(unit));
                }
            }
            _ => {}
        }
    }
    for ((kind, name), (file, span)) in found {
        report.add(file, span, format!("the {kind} `{name}` is never used"));
    }
}
