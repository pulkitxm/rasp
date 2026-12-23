use crate::ast::{Data, Flags, Id, LiteralKind};
use crate::lint::pmd::dataflow::Dataflow;
use crate::lint::pmd::expressions::accessed;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Role};
use crate::lint::pmd::types::{Variable, access};
use crate::lint::pmd::{File, Violation};
use std::cell::OnceCell;

const NULL: Kind = ("NullAssignment", 3);

pub(super) fn assigned(file: &File<'_>, found: &mut Vec<Violation>) {
    let flow = OnceCell::new();
    for (id, node) in file.nodes() {
        let is_null = matches!(
            node.data,
            Data::Literal {
                kind: LiteralKind::Null
            }
        );
        if is_null && is_assigned(file, id, &flow) {
            let message = "Assigning an Object to null is a code smell.  Consider refactoring.";
            report(file, found, NULL, tree::location(file, id), message);
        }
    }
}

fn is_assigned(file: &File<'_>, id: Id, flow: &OnceCell<Dataflow>) -> bool {
    let Some(above) = tree::parent(file, id) else {
        return false;
    };
    match file.data(above) {
        Data::Assignment { target, value } | Data::CompoundAssignment { target, value, .. } => {
            let target = tree::strip(file, *target);
            tree::strip(file, *value) == id
                && !is_annotation_value(file, above)
                && !is_final(file, target, false)
                && !is_first(file, target, flow)
        }
        Data::Conditional { .. } => is_chosen(file, id),
        _ => false,
    }
}

fn is_chosen(file: &File<'_>, mut id: Id) -> bool {
    while let Some(above) = tree::parent(file, id) {
        match file.data(above) {
            Data::Conditional { condition, .. } => {
                if tree::strip(file, *condition) == id {
                    return false;
                }
                id = above;
            }
            Data::Assignment { target, .. } | Data::CompoundAssignment { target, .. } => {
                let target = tree::strip(file, *target);
                let is_annotation = file
                    .parent(above)
                    .is_some_and(|owner| matches!(file.data(owner), Data::Annotation { .. }));
                return !is_annotation && !is_final(file, target, true);
            }
            _ => return false,
        }
    }
    false
}

fn is_annotation_value(file: &File<'_>, assignment: Id) -> bool {
    file.parent(assignment)
        .is_some_and(|above| matches!(file.data(above), Data::Annotation { .. }))
}

fn is_final(file: &File<'_>, target: Id, only_fields: bool) -> bool {
    let types = file.types();
    if accessed(file, target).is_none() {
        return false;
    }
    match types.reference(target) {
        Some(Variable::Local(node)) => {
            !only_fields
                && tree::role(file, node) != Role::RecordComponent
                && tree::effective(file, node).contains(Flags::FINAL)
        }
        Some(Variable::Field { field, .. }) => types.field(field).flags & access::FINAL != 0,
        None => false,
    }
}

fn is_first(file: &File<'_>, target: Id, flow: &OnceCell<Dataflow>) -> bool {
    let Some(Variable::Local(node)) = file.types().reference(target) else {
        return false;
    };
    let is_blank = matches!(tree::role(file, node), Role::Local | Role::ForInit)
        && tree::variable(file, node).is_some_and(|variable| variable.init.is_none());
    is_blank
        && flow
            .get_or_init(|| Dataflow::new(file))
            .reaching(target)
            .is_none_or(|reaching| !reaching.is_partial && reaching.values.is_empty())
}
