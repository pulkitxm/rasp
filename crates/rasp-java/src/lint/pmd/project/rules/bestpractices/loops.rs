use std::collections::BTreeSet;

use crate::ast::{BinaryOp, Data, Id};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::expressions::{boolean, variable_access};
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::{File, Violation, tree};

use super::nodes::is_loop;

const COUNT: Kind = ("ForLoopVariableCount", 3);
const LABEL: Kind = ("LabeledStatement", 3);
const LITERAL: Kind = ("WhileLoopWithLiteralBoolean", 3);
const MOST_VARIABLES: usize = 100;

pub(super) fn variable_count(options: &mut Options<'_>) -> Check {
    let most = options.number("maximumVariables", 1);
    if most > MOST_VARIABLES {
        options.refuse("maximumVariables");
    }
    Box::new(move |file, found| {
        for (_, node) in file.nodes() {
            let Data::For { init, .. } = &node.data else {
                continue;
            };
            let is_variable = |id: &&Id| tree::variable(file, **id).is_some();
            if let Some(first) = init.first().filter(is_variable)
                && init.len() > most
            {
                let message = "Too many control variables in the for statement";
                report(file, found, COUNT, tree::name_span(file, *first), message);
            }
        }
    })
}

pub(super) fn labels(options: &mut Options<'_>) -> Check {
    let allows_loops = options.flag("allowLoops", true);
    Box::new(move |file, found| {
        for id in used_labels(file) {
            let Data::Labeled { label, body } = file.data(id) else {
                continue;
            };
            if allows_loops && is_loop(file.data(*body)) {
                continue;
            }
            let message = format!("Avoid using labeled statements such as '{label}'.");
            report(file, found, LABEL, tree::span(file, id), message);
        }
    })
}

fn used_labels(file: &File<'_>) -> BTreeSet<Id> {
    let mut used = BTreeSet::new();
    for (id, node) in file.nodes() {
        let (Data::Break { label: Some(jump) } | Data::Continue { label: Some(jump) }) = node.data
        else {
            continue;
        };
        used.extend(file.ancestors(id).filter(
            |above| matches!(file.data(*above), Data::Labeled { label, .. } if *label == jump),
        ));
    }
    used
}

pub(super) fn literal_conditions(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        let (condition, is_first) = match node.data {
            Data::While { condition, .. } => (condition, true),
            Data::DoWhile { condition, .. } => (condition, false),
            _ => continue,
        };
        let condition = tree::strip(file, condition);
        let span = match boolean(file, condition) {
            Some(value) if !(is_first && value) => tree::location(file, condition),
            None if is_decided(file, condition, is_first) => tree::span(file, id),
            _ => continue,
        };
        report(file, found, LITERAL, span, "The loop can be simplified.");
    }
}

fn is_decided(file: &File<'_>, condition: Id, is_first: bool) -> bool {
    let Data::Binary { op, left, right } = file.data(condition) else {
        return false;
    };
    let sides = [tree::strip(file, *left), tree::strip(file, *right)];
    let values = sides.map(|side| boolean(file, side));
    let has_variable = sides
        .iter()
        .any(|side| variable_access(file, *side).is_some());
    let has_literal = values.iter().any(Option::is_some);
    match op {
        BinaryOp::Or | BinaryOp::BitOr if is_first => {
            !has_variable && values.contains(&Some(false))
        }
        BinaryOp::Or | BinaryOp::BitOr => {
            values.contains(&Some(true)) || has_literal && !has_variable
        }
        BinaryOp::And | BinaryOp::BitAnd if is_first => values.contains(&Some(false)),
        BinaryOp::And | BinaryOp::BitAnd => {
            values.contains(&Some(false)) || has_literal && !has_variable
        }
        _ => false,
    }
}
