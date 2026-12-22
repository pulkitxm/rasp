use std::collections::BTreeMap;

use super::{Context, Rule};
use crate::actions::ast::{
    Job, Matrix, MatrixCombination, MatrixCombinations, MatrixRow, Raw, RawKind,
    contains_expression,
};
use crate::actions::go::{quote, quotes};
use crate::actions::report::Reports;

pub(super) struct Matrices;

fn check_duplicates(name: &str, row: &MatrixRow, out: &mut Reports) {
    let mut seen: Vec<&Raw> = Vec::new();
    for value in &row.values {
        if let Some(previous) = seen.iter().find(|seen| seen.equals(value)) {
            let name = row.name.as_ref().map_or(name, |name| &name.value);
            out.add(
                value.pos,
                format!(
                    "duplicate value {value} is found in matrix {}. the same value is at {}",
                    quote(name),
                    previous.pos
                ),
            );
        } else {
            seen.push(value);
        }
    }
}

fn covers(value: &Raw, wanted: &Raw) -> bool {
    if matches!(&wanted.kind, RawKind::Scalar(text) if contains_expression(text)) {
        return true;
    }
    match (&value.kind, &wanted.kind) {
        (RawKind::Object(props), RawKind::Object(wanted)) => wanted
            .iter()
            .all(|(name, wanted)| props.get(name).is_some_and(|value| covers(value, wanted))),
        (RawKind::Array(items), RawKind::Array(wanted)) => {
            items.len() == wanted.len()
                && items
                    .iter()
                    .zip(wanted)
                    .all(|(value, wanted)| covers(value, wanted))
        }
        (RawKind::Scalar(text), _) => contains_expression(text) || value.equals(wanted),
        _ => false,
    }
}

fn assignments(
    combinations: Option<&MatrixCombinations>,
) -> impl Iterator<Item = (&String, &crate::actions::ast::MatrixAssign)> {
    combinations
        .into_iter()
        .flat_map(|section| &section.combinations)
        .filter_map(|combination| match combination {
            MatrixCombination::Assigns(assigns) => Some(assigns),
            MatrixCombination::Expression(_) => None,
        })
        .flatten()
}

fn check_exclude(matrix: &Matrix, out: &mut Reports) {
    let include = matrix.include.as_ref();
    let has_combinations =
        |section: Option<&MatrixCombinations>| section.is_some_and(|s| !s.combinations.is_empty());
    if !has_combinations(matrix.exclude.as_ref())
        || include.is_some_and(MatrixCombinations::contains_expression)
    {
        return;
    }
    if matrix.rows.is_empty() && !has_combinations(include) {
        out.add(
            matrix.pos,
            "\"exclude\" section exists but no matrix variation exists",
        );
        return;
    }
    let is_ignored = |name: &String| {
        matrix
            .rows
            .get(name)
            .is_some_and(|row| row.expression.is_some())
    };
    let mut rows: BTreeMap<&String, Vec<&Raw>> = matrix
        .rows
        .iter()
        .filter(|(_, row)| row.expression.is_none())
        .map(|(name, row)| (name, row.values.iter().collect()))
        .collect();
    for (name, assign) in assignments(include) {
        if is_ignored(name) {
            continue;
        }
        let values = rows.entry(name).or_default();
        if !values.iter().any(|value| value.equals(&assign.value)) {
            values.push(&assign.value);
        }
    }
    for (name, assign) in assignments(matrix.exclude.as_ref()) {
        if is_ignored(name) {
            continue;
        }
        let Some(values) = rows.get(name) else {
            out.add(
                assign.key.pos,
                format!(
                    "{} in \"exclude\" section does not exist in matrix. available matrix configurations are {}",
                    quote(name),
                    quotes(rows.keys())
                ),
            );
            continue;
        };
        if values.iter().any(|value| covers(value, &assign.value)) {
            continue;
        }
        let possible: Vec<String> = values.iter().map(ToString::to_string).collect();
        out.add(
            assign.value.pos,
            format!(
                "value {} in \"exclude\" does not match in matrix {} combinations. possible values are {}",
                assign.value,
                quote(name),
                possible.join(", ")
            ),
        );
    }
}

impl<'a> Rule<'a> for Matrices {
    fn job_pre(&mut self, _cx: &mut Context<'a>, job: &'a Job, out: &mut Reports) {
        let matrix = job.strategy.as_ref().and_then(|s| s.matrix.as_ref());
        let Some(matrix) = matrix.filter(|matrix| matrix.expression.is_none()) else {
            return;
        };
        for (name, row) in &matrix.rows {
            check_duplicates(name, row, out);
        }
        check_exclude(matrix, out);
    }
}
