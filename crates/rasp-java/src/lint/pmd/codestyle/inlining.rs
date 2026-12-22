use super::super::report::{Kind, report};
use super::super::tree::{self, Role};
use super::super::{File, Violation};
use crate::ast::{Data, Id};

const RULE: Kind = ("VariableCanBeInlined", 3);

pub fn variables(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        let expr = match node.data {
            Data::Return { expr: Some(expr) } | Data::Yield { expr } | Data::Throw { expr } => expr,
            _ => continue,
        };
        let expr = tree::strip(file, expr);
        let Some(variable) = before(file, id) else {
            continue;
        };
        if tree::accessed(file, expr).is_none()
            || file.types().declaration(expr).is_none_or(|declared| {
                tree::variable(file, declared).map(|declared| declared.modifiers) != Some(variable)
                    || tree::role(file, declared) != Role::Local
            })
        {
            continue;
        }
        let Some(declared) = file.types().declaration(expr) else {
            continue;
        };
        if tree::annotations(file, variable).is_empty()
            && file.types().usages(declared).len() == 1
            && let Some(name) = tree::variable(file, declared).map(|declared| declared.name)
        {
            let message = format!(
                "Consider simply using the value vs. storing it in local variable '{name}'."
            );
            let span = tree::declared_span(file, declared);
            report(file, found, RULE, span, message);
        }
    }
}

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
