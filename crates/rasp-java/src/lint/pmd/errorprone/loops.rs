use crate::ast::{Data, Id};
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::{File, Violation};
use std::collections::BTreeSet;

const BRANCHING: Kind = ("AvoidBranchingStatementAsLastInLoop", 2);
const JUMBLED: Kind = ("JumbledIncrementer", 3);

pub fn branching_as_last(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        let is_break = matches!(node.data, Data::Break { .. });
        if !is_break && !matches!(node.data, Data::Continue { .. } | Data::Return { .. }) {
            continue;
        }
        if is_break && is_in_switch(file, id) {
            continue;
        }
        let is_loop = enclosing(file, id).is_some_and(|above| {
            matches!(
                file.data(above),
                Data::For { .. } | Data::ForEach { .. } | Data::While { .. } | Data::DoWhile { .. }
            )
        });
        if is_loop {
            let message = "Avoid using a branching statement as the last in a loop.";
            report(file, found, BRANCHING, tree::span(file, id), message);
        }
    }
}

fn is_in_switch(file: &File<'_>, id: Id) -> bool {
    let above = file.ancestors(id).nth(1);
    above.is_some_and(|above| matches!(file.data(above), Data::Switch { .. }))
}

fn enclosing(file: &File<'_>, id: Id) -> Option<Id> {
    let mut above = file.parent(id)?;
    while matches!(file.data(above), Data::Block { .. }) {
        let block = above;
        above = file.parent(block)?;
        let is_finally = matches!(file.data(above), Data::Try { finally: Some(finally), .. }
            if *finally == block);
        if is_finally {
            above = file.ancestors(above).nth(1)?;
        }
    }
    Some(above)
}

pub fn jumbled_incrementer(file: &File<'_>, found: &mut Vec<Violation>) {
    let is_for = |_, data: &Data<'_>| matches!(data, Data::For { .. });
    let mut nearest = None;
    for (id, node) in file.nodes() {
        let Data::For { init, update, .. } = &node.data else {
            continue;
        };
        if update.is_empty() {
            continue;
        }
        let nearest = nearest.get_or_insert_with(|| tree::nearest(file, is_for));
        let outer = file
            .parent(id)
            .and_then(|above| tree::lookup(nearest, above));
        if outer.is_none() {
            continue;
        }
        let used = accessed(file, update);
        let differs = |name: &&str| used.iter().any(|(other, _)| other != name);
        if !init.is_empty() && !declared(file, init).iter().any(differs) {
            continue;
        }
        let written: BTreeSet<&str> = used
            .iter()
            .filter(|(_, is_written)| *is_written)
            .map(|(name, _)| *name)
            .collect();
        let mut around = outer;
        while let Some(outer) = around {
            if let Data::For { init, .. } = file.data(outer)
                && declared(file, init)
                    .iter()
                    .any(|name| written.contains(name))
            {
                let message = "Avoid modifying an outer loop incrementer in an inner loop for update expression";
                report(file, found, JUMBLED, tree::span(file, id), message);
                break;
            }
            around = file
                .parent(outer)
                .and_then(|above| tree::lookup(nearest, above));
        }
    }
}

fn all<'f>(file: &'f File<'_>, roots: &'f [Id]) -> impl Iterator<Item = Id> {
    roots
        .iter()
        .flat_map(|root| std::iter::once(*root).chain(tree::descendants(file, *root, true)))
}

fn declared<'s>(file: &File<'s>, roots: &[Id]) -> Vec<&'s str> {
    all(file, roots)
        .filter_map(|id| Some(tree::variable(file, id)?.name))
        .collect()
}

fn accessed<'s>(file: &File<'s>, roots: &[Id]) -> Vec<(&'s str, bool)> {
    all(file, roots)
        .filter_map(|id| Some((tree::accessed(file, id)?, tree::is_written(file, id))))
        .collect()
}
