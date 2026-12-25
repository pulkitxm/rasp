use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use super::{Context, Rule};
use crate::actions::ast::{
    Job, Matrix, MatrixCombination, MatrixCombinations, MatrixRow, Raw, RawKind,
    contains_expression,
};
use crate::actions::budget::Budget;
use crate::actions::go::{quote, quotes};
use crate::actions::report::Reports;

type Repeats<'a> = Rc<[(&'a Raw, &'a Raw)]>;

#[derive(Default)]
pub(super) struct Matrices<'a> {
    repeats: HashMap<*const Raw, Repeats<'a>>,
}

#[derive(Default)]
struct Values<'a> {
    items: Vec<&'a Raw>,
    by_hash: HashMap<u64, Vec<&'a Raw>>,
    any_text: bool,
}

impl<'a> Values<'a> {
    fn equal_to(&self, value: &Raw, budget: &Budget) -> Option<&'a Raw> {
        self.by_hash
            .get(&value.hash)?
            .iter()
            .take_while(|_| budget.spend(value.weight))
            .find(|known| known.equals(value))
            .copied()
    }

    fn push(&mut self, value: &'a Raw) {
        self.items.push(value);
        self.by_hash.entry(value.hash).or_default().push(value);
        self.any_text |= matches!(&value.kind, RawKind::Scalar(text) if contains_expression(text));
    }

    fn cover(&self, wanted: &Raw, budget: &Budget) -> bool {
        if self.any_text || self.equal_to(wanted, budget).is_some() {
            return true;
        }
        if matches!(&wanted.kind, RawKind::Scalar(text) if !contains_expression(text)) {
            return false;
        }
        self.items
            .iter()
            .take_while(|value| budget.spend(value.weight.min(wanted.weight)))
            .any(|value| covers(value, wanted))
    }
}

fn find_repeats<'a>(list: &'a Raw, budget: &Budget) -> Repeats<'a> {
    let mut seen = Values::default();
    let mut repeats = Vec::new();
    for value in list.items() {
        if let Some(previous) = seen.equal_to(value, budget) {
            repeats.push((value.as_ref(), previous));
        } else {
            seen.push(value);
        }
    }
    repeats.into()
}

impl<'a> Matrices<'a> {
    fn check_duplicates(
        &mut self,
        name: &str,
        row: &'a MatrixRow,
        budget: &Budget,
        out: &mut Reports,
    ) {
        let Some(list) = &row.list else {
            return;
        };
        let repeats = self
            .repeats
            .entry(Rc::as_ptr(list))
            .or_insert_with(|| find_repeats(list, budget));
        let name = row.name.as_ref().map_or(name, |name| &name.value);
        for (value, previous) in repeats.iter().take_while(|_| !budget.is_spent()) {
            out.add(
                value.pos,
                format!(
                    "duplicate value {value} is found in matrix {}. the same value is at {}",
                    quote(name),
                    previous.pos
                ),
            );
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

fn check_exclude(matrix: &Matrix, budget: &Budget, out: &mut Reports) {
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
    let excluded: HashSet<&String> = assignments(matrix.exclude.as_ref())
        .map(|(name, _)| name)
        .collect();
    let mut rows: BTreeMap<&String, Values<'_>> = BTreeMap::new();
    for (name, row) in &matrix.rows {
        if row.expression.is_some() {
            continue;
        }
        let values = rows.entry(name).or_default();
        if excluded.contains(name) {
            row.values().iter().for_each(|value| values.push(value));
        }
    }
    for (name, assign) in assignments(include) {
        if is_ignored(name) {
            continue;
        }
        let values = rows.entry(name).or_default();
        if excluded.contains(name) && values.equal_to(&assign.value, budget).is_none() {
            values.push(&assign.value);
        }
    }
    let names = quotes(rows.keys());
    for (name, assign) in assignments(matrix.exclude.as_ref()).take_while(|_| !budget.is_spent()) {
        if is_ignored(name) {
            continue;
        }
        let Some(values) = rows.get(name) else {
            out.add(
                assign.key.pos,
                format!(
                    "{} in \"exclude\" section does not exist in matrix. available matrix configurations are {}",
                    quote(name),
                    names
                ),
            );
            continue;
        };
        if values.cover(&assign.value, budget) {
            continue;
        }
        let possible: Vec<String> = values.items.iter().map(ToString::to_string).collect();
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

impl<'a> Rule<'a> for Matrices<'a> {
    fn job_pre(&mut self, cx: &mut Context<'a>, job: &'a Job, out: &mut Reports) {
        let matrix = job.strategy.as_ref().and_then(|s| s.matrix.as_ref());
        let Some(matrix) = matrix.filter(|matrix| matrix.expression.is_none()) else {
            return;
        };
        for (name, row) in &matrix.rows {
            self.check_duplicates(name, row, cx.budget, out);
        }
        check_exclude(matrix, cx.budget, out);
    }
}
