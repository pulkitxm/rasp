use crate::ast::{Data, Id};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::{File, Violation};

const ASSIGNMENT: Kind = ("AssignmentInOperand", 3);
const UNARY: Kind = ("AvoidMultipleUnaryOperators", 2);

#[derive(Debug, Clone, Copy, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is one property of the rule"
)]
struct Allowed {
    in_if: bool,
    in_for: bool,
    in_while: bool,
    in_do_while: bool,
    in_switch: bool,
    steps: bool,
}

impl Allowed {
    fn condition(self, data: &Data<'_>, id: Id) -> bool {
        match data {
            Data::While { condition, .. } => self.in_while && *condition == id,
            Data::DoWhile { condition, .. } => self.in_do_while && *condition == id,
            Data::If { condition, .. } => self.in_if && *condition == id,
            Data::Switch { selector, .. } => self.in_switch && *selector == id,
            Data::For { condition, .. } => self.in_for && *condition == Some(id),
            _ => false,
        }
    }
}

pub fn assignment_in_operand(file: &File<'_>, found: &mut Vec<Violation>) {
    let allowed = Allowed {
        in_while: true,
        ..Allowed::default()
    };
    assignments(file, allowed, found);
}

pub fn assignments_in_operands(options: &mut Options<'_>) -> Check {
    let allowed = Allowed {
        in_if: options.flag("allowIf", false),
        in_for: options.flag("allowFor", false),
        in_while: options.flag("allowWhile", false),
        in_do_while: options.flag("allowDoWhile", false),
        in_switch: options.flag("allowSwitch", false),
        steps: options.flag("allowIncrementDecrement", false),
    };
    Box::new(move |file, found| assignments(file, allowed, found))
}

fn assignments(file: &File<'_>, allowed: Allowed, found: &mut Vec<Violation>) {
    let mut in_condition = vec![false; file.ast.len()];
    for (id, node) in file.nodes() {
        let is_allowed = file.parent(id).is_some_and(|above| {
            let data = file.data(above);
            let is_inside = !matches!(data, Data::Lambda { .. }) && data.is_expression();
            allowed.condition(data, id)
                || is_inside && in_condition.get(above.0 as usize).copied().unwrap_or(false)
        });
        if let Some(slot) = in_condition.get_mut(id.0 as usize) {
            *slot = is_allowed;
        }
        let target = match node.data {
            Data::Assignment { target, .. } | Data::CompoundAssignment { target, .. } => target,
            Data::Unary { op, expr } if tree::writes(op) && !allowed.steps => expr,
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
        let inner = tree::strip(file, expr);
        let is_nested = match file.data(inner) {
            Data::Literal { .. } => {
                let (start, end) = tree::span(file, inner);
                file.text(start, end).starts_with('-')
            }
            data => is_unary(data),
        };
        if is_nested && !tree::parent_data(file, id).is_some_and(is_unary) {
            let span = tree::location(file, id);
            let message = "Using multiple unary operators may be a bug, and/or is confusing.";
            report(file, found, UNARY, span, message);
        }
    }
}
