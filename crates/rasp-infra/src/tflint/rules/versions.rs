use std::cmp::Ordering;

use super::Report;
use crate::hcl::ast::ExprKind;
use crate::text::Span;
use crate::tflint::eval::constant;
use crate::tflint::expression::references;

pub(super) fn required(report: &mut Report<'_, '_, '_>) {
    let module = report.module;
    if module
        .all("terraform")
        .any(|unit| unit.get("required_version").is_some())
    {
        return;
    }
    let message = "set `required_version` in the `terraform` block";
    if let Some(unit) = module.all("terraform").next() {
        report.add(unit.file, module.span(unit.file, unit.block), message);
        return;
    }
    let named = |name: &str| {
        module
            .files
            .iter()
            .position(|file| file.source.name == name)
    };
    let index = if module.files.len() == 1 {
        Some(0)
    } else {
        named("terraform.tf").or_else(|| named("main.tf"))
    };
    match index {
        Some(index) => report.add(index, Span::new(0, 0), message),
        None => report.missing("terraform.tf", message),
    }
}

#[derive(Debug)]
struct Version {
    parts: Vec<u64>,
    early: bool,
}

#[derive(Debug)]
struct Constraint<'a> {
    operator: &'a str,
    version: Version,
}

const LARGEST: u64 = i64::MAX.unsigned_abs();
const OPERATORS: &[&str] = &["!=", ">=", "<=", "~>", "=", ">", "<"];

fn are_names(text: &str) -> bool {
    text.split('.').all(|name| {
        !name.is_empty()
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'~'))
    })
}

fn version(text: &str) -> Option<Version> {
    let text = text.strip_prefix('v').unwrap_or(text);
    let (text, build) = text.split_once('+').unwrap_or((text, "0"));
    let end = text.find(|c: char| !c.is_ascii_digit() && c != '.');
    let (numbers, early) = text.split_at_checked(end.unwrap_or(text.len()))?;
    if !are_names(build) || !(early.is_empty() || are_names(early)) {
        return None;
    }
    let parts = numbers
        .split('.')
        .map(|part| part.parse().ok().filter(|part| *part <= LARGEST))
        .collect::<Option<Vec<u64>>>()?;
    Some(Version {
        parts,
        early: !matches!(early, "" | "-"),
    })
}

fn constraints(text: &str) -> Option<Vec<Constraint<'_>>> {
    text.split(',')
        .map(|part| {
            let part = part.trim();
            let operator = OPERATORS
                .iter()
                .find(|operator| part.starts_with(**operator))
                .copied()
                .unwrap_or_default();
            let rest = part.strip_prefix(operator).unwrap_or(part).trim();
            Some(Constraint {
                operator,
                version: version(rest)?,
            })
        })
        .collect()
}

pub(in crate::tflint) fn is_constraint(text: &str) -> bool {
    constraints(text).is_some()
}

pub(in crate::tflint) fn allows(text: &str, parts: &[u64]) -> Option<bool> {
    let wanted = constraints(text)?;
    Some(wanted.iter().all(|one| accepts(one, parts)))
}

fn compare(parts: &[u64], wanted: &Version) -> Ordering {
    let length = parts.len().max(wanted.parts.len());
    let padded = |parts: &[u64]| -> Vec<u64> {
        parts
            .iter()
            .copied()
            .chain(std::iter::repeat(0))
            .take(length)
            .collect()
    };
    padded(parts)
        .cmp(&padded(&wanted.parts))
        .then(if wanted.early {
            Ordering::Greater
        } else {
            Ordering::Equal
        })
}

fn accepts(constraint: &Constraint<'_>, parts: &[u64]) -> bool {
    let order = compare(parts, &constraint.version);
    match constraint.operator {
        "!=" => order != Ordering::Equal,
        ">" => order == Ordering::Greater,
        "<" => order == Ordering::Less,
        ">=" => order != Ordering::Less,
        "<=" => order != Ordering::Greater,
        "~>" => {
            let fixed = constraint.version.parts.len().saturating_sub(1).max(1);
            order != Ordering::Less
                && constraint
                    .version
                    .parts
                    .iter()
                    .take(fixed)
                    .zip(parts)
                    .all(|(wanted, found)| wanted == found)
        }
        _ => order == Ordering::Equal,
    }
}

const LAST_PATCH: u64 = 11;

pub(super) fn workspace(report: &mut Report<'_, '_, '_>) {
    let module = report.module;
    let remote = module
        .all("terraform")
        .flat_map(|unit| &unit.blocks)
        .any(|(_, block)| {
            block.name.text == "backend"
                && block
                    .labels
                    .first()
                    .is_some_and(|label| label.text == "remote")
        });
    if !remote {
        return;
    }
    let texts: Vec<String> = module
        .all("terraform")
        .filter_map(|unit| unit.get("required_version"))
        .filter_map(|(_, attribute)| constant(&attribute.value).ok()?.text())
        .collect();
    let wanted: Vec<Constraint<'_>> = texts
        .iter()
        .filter_map(|text| constraints(text))
        .flatten()
        .collect();
    let old = (0..=LAST_PATCH).any(|patch| wanted.iter().all(|one| accepts(one, &[1, 0, patch])));
    if texts.is_empty() || !old {
        return;
    }
    let mut found = Vec::new();
    for (index, value) in module.values() {
        let json = module
            .files
            .get(index)
            .is_some_and(|file| file.source.is_json());
        for reference in references(value) {
            if reference.root == "terraform" && reference.name(0) == Some("workspace") {
                let whole = json && !matches!(value.kind, ExprKind::Variable(_));
                found.push((index, if whole { value.span } else { reference.span }));
            }
        }
    }
    for (index, span) in found {
        report.add(
            index,
            span,
            "`terraform.workspace` is always `default` with a `remote` backend in Terraform 1.0",
        );
    }
}
