use super::super::project::Check;
use super::super::report::{Kind, report};
use super::super::tree::{self, Role};
use super::super::{File, Violation};
use crate::ast::{Data, Id};
use crate::lint::checkstyle::project::Options;

const RULE: Kind = ("VariableCanBeInlined", 3);
const RETURN: Kind = ("UnnecessaryLocalBeforeReturn", 3);
const ORDER: &str = "statementOrderMatters";

pub(super) fn variables(file: &File<'_>, found: &mut Vec<Violation>) {
    inlined(file, true, found);
}

pub(crate) fn inlined_variables(options: &mut Options<'_>) -> Check {
    let is_ordered = options.flag(ORDER, true);
    Box::new(move |file, found| inlined(file, is_ordered, found))
}

#[expect(
    clippy::manual_let_else,
    reason = "the match shows both outcomes side by side"
)]
fn inlined(file: &File<'_>, is_ordered: bool, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        let expr = match node.data {
            Data::Return { expr: Some(expr) } | Data::Yield { expr } | Data::Throw { expr } => expr,
            _ => continue,
        };
        if let Some((declared, name)) = used_only(file, id, expr, is_ordered) {
            let message = format!(
                "Consider simply using the value vs. storing it in local variable '{name}'."
            );
            let span = tree::declared_span(file, declared);
            report(file, found, RULE, span, message);
        }
    }
}

pub(crate) fn returned_variables(options: &mut Options<'_>) -> Check {
    let is_ordered = options.flag(ORDER, true);
    Box::new(move |file, found| {
        for (id, node) in file.nodes() {
            if let Data::Return { expr: Some(expr) } = node.data
                && let Some((declared, name)) = used_only(file, id, expr, is_ordered)
            {
                let message = format!(
                    "Consider simply returning the value vs storing it in local variable '{name}'"
                );
                let span = tree::declared_span(file, declared);
                report(file, found, RETURN, span, message);
            }
        }
    })
}

fn used_only<'s>(
    file: &File<'s>,
    statement: Id,
    expr: Id,
    is_ordered: bool,
) -> Option<(Id, &'s str)> {
    let previous = if is_ordered {
        Some(before(file, statement)?)
    } else {
        None
    };
    let expr = tree::strip(file, expr);
    _ = tree::accessed(file, expr)?;
    let declared = file.types().declaration(expr)?;
    let variable = tree::variable(file, declared)?;
    let is_local = matches!(tree::role(file, declared), Role::Local | Role::ForInit);
    let is_inlinable = is_local
        && previous.is_none_or(|previous| previous == variable.modifiers)
        && tree::annotations(file, variable.modifiers).is_empty()
        && file.types().usages(declared).len() == 1;
    is_inlinable.then_some((declared, variable.name))
}

#[expect(
    clippy::manual_let_else,
    reason = "the match shows both outcomes side by side"
)]
fn before(file: &File<'_>, statement: Id) -> Option<Id> {
    let statements = match file.data(file.parent(statement)?) {
        Data::Block { statements, .. } | Data::Case { statements, .. } => statements,
        _ => return None,
    };
    let start = file.ast[statement].start;
    let at = statements.partition_point(|other| file.ast[*other].start < start);
    let previous = statements.get(at.checked_sub(1)?)?;
    Some(tree::variable(file, *previous)?.modifiers)
}
