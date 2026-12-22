use crate::ast::{Data, Id};
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::{File, Violation};

const ASSIGNMENT: Kind = ("AssignmentInOperand", 3);
const UNARY: Kind = ("AvoidMultipleUnaryOperators", 2);

pub fn assignment_in_operand(file: &File<'_>, found: &mut Vec<Violation>) {
    let mut in_while = vec![false; file.ast.len()];
    for (id, node) in file.nodes() {
        let is_allowed = file.parent(id).is_some_and(|above| match file.data(above) {
            Data::While { condition, .. } => *condition == id,
            Data::Lambda { .. } => false,
            data => {
                data.is_expression() && in_while.get(above.0 as usize).copied().unwrap_or(false)
            }
        });
        if let Some(slot) = in_while.get_mut(id.0 as usize) {
            *slot = is_allowed;
        }
        let target = match node.data {
            Data::Assignment { target, .. } | Data::CompoundAssignment { target, .. } => target,
            Data::Unary { op, expr } if tree::writes(op) => expr,
            _ => continue,
        };
        if is_allowed || is_statement(file, id) {
            continue;
        }
        let message = match tree::stripped(file, target) {
            Data::Identifier { name } if !matches!(*name, "this" | "super") => {
                format!("Avoid assignment to {name} in operand")
            }
            _ => "Avoid assignments in operands".to_owned(),
        };
        let span = tree::location(file, id);
        report(file, found, ASSIGNMENT, span, message);
    }
}

fn is_statement(file: &File<'_>, id: Id) -> bool {
    let Some(above) = tree::parent(file, id) else {
        return true;
    };
    match file.data(above) {
        Data::ExpressionStatement { .. } | Data::Annotation { .. } | Data::Lambda { .. } => true,
        Data::For { init, update, .. } => init.contains(&id) || update.contains(&id),
        _ => false,
    }
}

pub fn multiple_unary(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        let Data::Unary { expr, .. } = node.data else {
            continue;
        };
        let is_unary = |data: &Data<'_>| matches!(data, Data::Unary { .. });
        if is_unary(tree::stripped(file, expr))
            && !tree::parent_data(file, id).is_some_and(is_unary)
        {
            let span = tree::location(file, id);
            let message = "Using multiple unary operators may be a bug, and/or is confusing.";
            report(file, found, UNARY, span, message);
        }
    }
}
