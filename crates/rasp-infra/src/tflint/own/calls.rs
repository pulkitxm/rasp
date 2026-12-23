use std::collections::{HashMap, HashSet};
use std::path::Path;

use super::kinds::mismatch;
use super::names::Names;
use super::{ARGUMENT_TYPE, MISSING_ARGUMENT, Report, UNKNOWN_ARGUMENT};
use crate::hcl::ast::Item;
use crate::limit;
use crate::tflint::eval::{Evaluator, Scope};
use crate::tflint::module::{Loaded, Module, Unit, normal, quoted};
use crate::tflint::value::Value;

const META: &[&str] = &[
    "count",
    "depends_on",
    "for_each",
    "ignore_nested_deprecations",
    "lifecycle",
    "providers",
    "source",
    "version",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Repeat {
    Once,
    Count,
    Each,
}

impl Repeat {
    pub(super) fn of(unit: &Unit<'_, '_>) -> Self {
        if unit.get("for_each").is_some() {
            Self::Each
        } else if unit.get("count").is_some() {
            Self::Count
        } else {
            Self::Once
        }
    }
}

#[derive(Debug)]
pub(super) struct Call<'c, 'm, 'a> {
    unit: &'c Unit<'m, 'a>,
    source: String,
    pub(super) child: &'c Module<'m, 'a>,
    pub(super) repeat: Repeat,
}

pub(super) type Calls<'c, 'm, 'a> = HashMap<&'a str, Call<'c, 'm, 'a>>;

pub(super) fn local<'c, 'm, 'a>(
    module: &'c Module<'m, 'a>,
    dir: &Path,
    loaded: &'c Loaded<'_, 'm, 'a>,
) -> Calls<'c, 'm, 'a> {
    let mut names = HashSet::new();
    let mut calls = HashMap::new();
    for unit in module.all("module") {
        let name = unit.label(0);
        if !names.insert(name) {
            _ = calls.remove(name);
            continue;
        }
        let call = unit
            .get("source")
            .and_then(|(_, attribute)| quoted(&attribute.value))
            .filter(|source| source.starts_with("./") || source.starts_with("../"))
            .and_then(|source| {
                let child = *loaded.get(&normal(&dir.join(&source)))?;
                child
                    .filter(|child| child.whole && !child.files.is_empty())
                    .map(|child| (source, child))
            });
        if let Some((source, child)) = call {
            let call = Call {
                unit,
                source,
                child,
                repeat: Repeat::of(unit),
            };
            _ = calls.insert(name, call);
        }
    }
    calls
}

pub(super) fn check<'m, 'a>(
    report: &mut Report<'_, 'm, 'a>,
    calls: &Calls<'_, 'm, 'a>,
    scope: &Scope<'m, 'a>,
) {
    let mut names = Names::default();
    let mut evaluator = Evaluator::new(Some(scope));
    let mut calls: Vec<_> = calls.values().collect();
    calls.sort_by_key(|call| call.unit.label(0));
    for call in calls {
        if limit::look() {
            return;
        }
        arguments(report, call, &mut names, &mut evaluator);
    }
}

fn arguments<'m, 'a>(
    report: &mut Report<'_, 'm, 'a>,
    call: &Call<'_, 'm, 'a>,
    names: &mut Names,
    evaluator: &mut Evaluator<'_, 'a>,
) {
    let source = &call.source;
    let variables: HashMap<&str, &Unit<'m, 'a>> = call
        .child
        .all("variable")
        .map(|unit| (unit.label(0), unit))
        .collect();
    if call
        .unit
        .blocks
        .iter()
        .any(|(_, block)| block.name.text == "_")
    {
        return;
    }
    let items = call.unit.block.body.items.iter();
    let given: HashSet<&str> = items
        .map(|item| match item {
            Item::Attribute(attribute) => attribute.name.text,
            Item::Block(block) => block.name.text,
        })
        .collect();
    for (file, block) in &call.unit.blocks {
        let name = block.name.text;
        if !call.unit.overridden && name != "lifecycle" && !limit::step() {
            let message = format!("a module call takes no `{name}` block");
            report.add(UNKNOWN_ARGUMENT, *file, block.name.span, message);
        }
    }
    for (file, attribute) in &call.unit.attributes {
        let name = attribute.name.text;
        if META.contains(&name) || limit::step() {
            continue;
        }
        let Some(variable) = variables.get(name) else {
            if call.unit.overridden {
                continue;
            }
            let others = call.child.all("variable").map(|unit| unit.label(0));
            let near = names.near(name, others.filter(|name| !given.contains(name)));
            report.add(
                UNKNOWN_ARGUMENT,
                *file,
                attribute.name.span,
                format!("the module `{source}` has no variable `{name}`{near}"),
            );
            continue;
        };
        let Some(value) = evaluator.quiet(*file, &attribute.value) else {
            continue;
        };
        let kind = call.child.type_of(variable);
        let message = if value == Value::Null {
            let is_needed = variable.get("default").is_none()
                && Module::evaluate(variable, "nullable", &Scope::default()).bool() == Some(false);
            is_needed.then(|| format!("`{name}` has no default value and must not be `null`"))
        } else {
            mismatch(&value, &kind, name)
        };
        if let Some(message) = message {
            report.add(
                ARGUMENT_TYPE,
                *file,
                attribute.value.span,
                format!("{message}, in the module `{source}`"),
            );
        }
    }
    let mut missing: Vec<&str> = variables
        .iter()
        .filter(|(name, unit)| unit.get("default").is_none() && !given.contains(*name))
        .map(|(name, _)| *name)
        .collect();
    missing.sort_unstable();
    if missing.is_empty() {
        return;
    }
    let missing: Vec<String> = missing.iter().map(|name| format!("`{name}`")).collect();
    let (noun, verb) = if missing.len() == 1 {
        ("argument", "is")
    } else {
        ("arguments", "are")
    };
    let span = report.module.span(call.unit.file, call.unit.block);
    report.add(
        MISSING_ARGUMENT,
        call.unit.file,
        span,
        format!(
            "the {noun} {} of the module `{source}` {verb} missing",
            missing.join(", ")
        ),
    );
}
