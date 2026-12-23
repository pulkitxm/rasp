use crate::ast::{Data, Id};
use crate::lint::pmd::expressions::{accessed, within};
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Role};
use crate::lint::pmd::{File, Violation};

const UNCHECKED: Kind = ("CheckResultSet", 3);

pub(super) fn unchecked_navigation(file: &File<'_>, found: &mut Vec<Violation>) {
    if !file.nodes().any(|(id, _)| navigates(file, id)) {
        return;
    }
    file.ast.walk(file.root, &mut |id, _| {
        let is_skipped = match file.data(id) {
            Data::Return { .. } => true,
            Data::If { condition, .. } => holds_navigation(file, *condition),
            Data::While { condition, .. } => {
                holds_navigation(file, *condition) || holds_result(file, *condition)
            }
            _ => false,
        };
        if is_skipped {
            return false;
        }
        if navigates(file, id) && !is_tested(file, id) && !is_kept(file, id) {
            let message = "Always check the return of one of the navigation method (next,previous,first,last) of a ResultSet.";
            report(file, found, UNCHECKED, tree::location(file, id), message);
        }
        true
    });
}

fn navigates(file: &File<'_>, id: Id) -> bool {
    let Some((_, "next" | "previous" | "last" | "first", _)) = tree::called(file, id) else {
        return false;
    };
    let owner = file.types().call(id).sig.owner;
    file.types().is_exactly(owner, "java.sql.ResultSet")
}

fn holds_navigation(file: &File<'_>, condition: Id) -> bool {
    within(file, condition)
        .into_iter()
        .any(|id| navigates(file, id))
}

fn holds_result(file: &File<'_>, condition: Id) -> bool {
    within(file, condition).into_iter().any(|id| {
        accessed(file, id).is_some()
            && file
                .types()
                .declaration(id)
                .and_then(|variable| tree::variable(file, variable)?.init)
                .is_some_and(|init| holds_navigation(file, init))
    })
}

fn is_scope(file: &File<'_>, id: Id) -> bool {
    match file.data(id) {
        Data::Method(_) | Data::Lambda { .. } => true,
        Data::Block { .. } => file
            .parent(id)
            .is_some_and(|above| tree::class(file, above).is_some()),
        _ => false,
    }
}

fn is_tested(file: &File<'_>, call: Id) -> bool {
    let mut child = call;
    for above in file.ancestors(call).take_while(|id| !is_scope(file, *id)) {
        if matches!(file.data(above), Data::Conditional { condition, .. } if *condition == child) {
            return true;
        }
        child = above;
    }
    false
}

fn is_kept(file: &File<'_>, call: Id) -> bool {
    let is_declarator = |id: &Id| {
        tree::variable(file, *id).is_some()
            && !matches!(
                tree::role(file, *id),
                Role::EnumConstant
                    | Role::RecordComponent
                    | Role::Parameter
                    | Role::LambdaParameter
                    | Role::CatchParameter
                    | Role::Pattern
            )
    };
    let variable = file
        .ancestors(call)
        .take_while(|id| !is_scope(file, *id))
        .find(is_declarator);
    variable.is_some_and(|variable| {
        let usages = file.types().usages(variable);
        usages
            .first()
            .is_some_and(|first| !tree::is_written(file, *first))
    })
}
