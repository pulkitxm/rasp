use super::conditionals::{null_checked, path};
use super::project::Check;
use super::report::{Kind, report};
use super::tree::{self, Role};
use super::{File, Violation};
use crate::ast::{Data, Flags, Id, LiteralKind, Method};
use crate::lint::checkstyle::project::Options;

const DOUBLE_CHECKED: Kind = ("DoubleCheckedLocking", 1);
const NEW_INSTANCE: Kind = ("SingletonClassReturningNewInstance", 2);
const NOT_SAFE: Kind = ("NonThreadSafeSingleton", 3);

fn is_field(file: &File<'_>, declaration: Id) -> bool {
    matches!(
        tree::role(file, declaration),
        Role::Field | Role::EnumConstant | Role::RecordComponent
    )
}

fn is_static_field(file: &File<'_>, declaration: Id) -> bool {
    tree::role(file, declaration) == Role::Field
        && tree::effective(file, declaration).contains(Flags::STATIC)
}

fn assigned(file: &File<'_>, id: Id) -> Option<(Id, Id)> {
    match file.data(id) {
        Data::Assignment { target, value } | Data::CompoundAssignment { target, value, .. } => {
            Some((tree::strip(file, *target), tree::strip(file, *value)))
        }
        _ => None,
    }
}

fn is_void(file: &File<'_>, method: &Method<'_>) -> bool {
    method
        .return_type
        .is_none_or(|ty| matches!(file.data(ty), Data::PrimitiveType { name: "void" }))
}

fn returned(file: &File<'_>, inside: &[Id]) -> Vec<Option<Id>> {
    let returns = inside.iter().filter_map(|id| match file.data(*id) {
        Data::Return { expr } => Some(expr.map(|expr| tree::strip(file, expr))),
        _ => None,
    });
    returns.collect()
}

pub(super) fn double_checked_locking(file: &File<'_>, found: &mut Vec<Violation>) {
    let is_volatile = |id: Id| {
        file.types().declaration(id).is_some_and(|variable| {
            is_field(file, variable) && tree::explicit(file, variable, Flags::VOLATILE)
        })
    };
    for (id, method) in tree::methods(file) {
        let is_reference = method
            .return_type
            .is_some_and(|ty| !matches!(file.data(ty), Data::PrimitiveType { .. }));
        if method.constructor || !is_reference || method.body.is_none() {
            continue;
        }
        let inside = tree::descendants(file, id, false);
        let has_lock = |id: &Id| matches!(file.data(*id), Data::Synchronized { .. });
        if !inside.iter().any(has_lock) {
            continue;
        }
        let returns = returned(file, &inside);
        let [Some(result)] = returns.as_slice() else {
            continue;
        };
        let Some(variable) = file
            .types()
            .declaration(*result)
            .filter(|_| !is_volatile(*result))
        else {
            continue;
        };
        let init = tree::variable(file, variable).and_then(|variable| variable.init);
        let is_copy = !is_field(file, variable)
            && init.is_none_or(|init| is_volatile(tree::strip(file, init)))
            && inside
                .iter()
                .filter_map(|id| assigned(file, *id))
                .filter(|(target, _)| file.types().declaration(*target) == Some(variable))
                .all(|(_, value)| is_volatile(value));
        if is_copy {
            continue;
        }
        let checks_null = |condition: Id| {
            null_checked(file, condition)
                .and_then(|checked| path(file, checked, false))
                .is_some_and(|(owner, rest)| owner == variable && rest.is_empty())
        };
        let is_if = |id: Id| matches!(file.data(id), Data::If { .. });
        let is_broken = |outer: Id| {
            let Data::If { condition, .. } = file.data(outer) else {
                return false;
            };
            if !checks_null(*condition) || file.ancestors(outer).any(is_if) {
                return false;
            }
            let within = tree::descendants(file, outer, false);
            if within.iter().filter(|id| has_lock(id)).count() != 1 {
                return false;
            }
            let mut assignments = within
                .iter()
                .filter(|inner| {
                    matches!(file.data(**inner), Data::If { condition, .. } if checks_null(*condition))
                })
                .flat_map(|inner| tree::descendants(file, *inner, false))
                .filter_map(|id| assigned(file, id))
                .peekable();
            assignments.peek().is_some()
                && assignments.all(|(target, _)| file.types().declaration(target) == Some(variable))
        };
        if inside.iter().any(|id| is_broken(*id)) {
            let message = "Double checked locking is not thread safe in Java.";
            report(
                file,
                found,
                DOUBLE_CHECKED,
                tree::name_span(file, id),
                message,
            );
        }
    }
}

pub(super) fn unsafe_lazy_fields(file: &File<'_>, found: &mut Vec<Violation>) {
    lazy_fields(file, false, found);
}

pub(super) fn unsafe_lazy_fields_with(options: &mut Options<'_>) -> Check {
    _ = options.flag("checkNonStaticMethods", true);
    let with_instances = options.flag("checkNonStaticFields", false);
    Box::new(move |file, found| lazy_fields(file, with_instances, found))
}

fn lazy_fields(file: &File<'_>, with_instances: bool, found: &mut Vec<Violation>) {
    let is_checked = |field: Id| {
        is_static_field(file, field) || with_instances && tree::role(file, field) == Role::Field
    };
    let message = "Singleton is not thread safe";
    let written = |id: Id| {
        let (target, _) = assigned(file, id)?;
        let field = file
            .types()
            .declaration(target)
            .filter(|field| is_checked(*field))?;
        let is_locked = file
            .ancestors(id)
            .any(|above| matches!(file.data(above), Data::Synchronized { .. }));
        (!is_locked).then_some(field)
    };
    for (id, method) in tree::methods(file) {
        if method.constructor || tree::explicit(file, id, Flags::SYNCHRONIZED) {
            continue;
        }
        for id in tree::descendants(file, id, false) {
            if let Data::If { condition, .. } = file.data(id)
                && checked_field(file, *condition).is_some_and(is_checked)
                && tree::descendants(file, id, false)
                    .into_iter()
                    .any(|id| written(id).is_some())
            {
                report(file, found, NOT_SAFE, tree::span(file, id), message);
            }
            if let Some((_, value)) = assigned(file, id)
                && let Data::Conditional { condition, .. } = file.data(value)
                && let Some(field) = written(id)
                && checked_field(file, *condition) == Some(field)
            {
                report(file, found, NOT_SAFE, tree::location(file, id), message);
            }
        }
    }
}

fn checked_field(file: &File<'_>, condition: Id) -> Option<Id> {
    let inside = tree::descendants(file, tree::strip(file, condition), false);
    let is_null = |id: &Id| tree::is_literal(file, *id, LiteralKind::Null);
    if !inside.iter().any(is_null) {
        return None;
    }
    let first = inside.into_iter().find(|id| is_reference(file, *id))?;
    file.types()
        .declaration(first)
        .filter(|variable| is_field(file, *variable))
}

fn is_reference(file: &File<'_>, id: Id) -> bool {
    match file.data(id) {
        Data::Identifier { name } => {
            let is_qualifier = matches!(
                tree::parent_data(file, id),
                Some(Data::MemberSelect { .. } | Data::MemberReference { .. })
            );
            let is_type = is_qualifier && name.starts_with(char::is_uppercase);
            tree::accessed(file, id).is_some()
                && (file.types().declaration(id).is_some() || !is_type)
        }
        Data::MemberSelect { name, .. } => {
            let is_called = file.parent(id).is_some_and(|above| {
                matches!(file.data(above), Data::MethodInvocation { select, .. } if *select == id)
            });
            !is_called && !matches!(*name, "class" | "this" | "super")
        }
        _ => false,
    }
}

pub(super) fn new_instances(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, method) in tree::methods(file) {
        if method.name != "getInstance" || method.constructor || is_void(file, method) {
            continue;
        }
        let inside = tree::descendants(file, id, false);
        let is_creation = |id: Id| matches!(file.data(id), Data::NewClass { .. });
        let is_suspicious = returned(file, &inside).into_iter().flatten().any(|result| {
            is_creation(result)
                || (!tree::is_boundary(file, result)
                    && tree::descendants(file, result, false)
                        .into_iter()
                        .any(is_creation))
                || returns_new_local(file, id, result)
        });
        if is_suspicious {
            let message = "getInstance method always creates a new object and hence does not comply to Singleton Design Pattern behaviour. Please review";
            report(
                file,
                found,
                NEW_INSTANCE,
                tree::name_span(file, id),
                message,
            );
        }
    }
}

fn returns_new_local(file: &File<'_>, method: Id, result: Id) -> bool {
    if tree::accessed(file, result).is_none() {
        return false;
    }
    let Some(variable) = file.types().declaration(result) else {
        return false;
    };
    if is_field(file, variable) || tree::role(file, variable) == Role::Parameter {
        return false;
    }
    let init = tree::variable(file, variable).and_then(|variable| variable.init);
    let mut holds_new = init.is_some_and(|init| is_new(file, init));
    for id in tree::descendants(file, method, true) {
        let Some((target, value)) = assigned(file, id) else {
            continue;
        };
        if file.types().declaration(target) != Some(variable) {
            continue;
        }
        holds_new |= is_new(file, value);
        let stores_too = |other: Id| {
            file.types()
                .declaration(other)
                .is_some_and(|other| is_field(file, other))
        };
        let is_kept = match file.data(value) {
            Data::NewClass { .. } => tree::parent(file, id)
                .and_then(|above| assigned(file, above))
                .is_some_and(|(outer, value)| value == id && stores_too(outer)),
            _ => assigned(file, value).is_some_and(|(inner, value)| {
                matches!(file.data(value), Data::NewClass { .. }) && stores_too(inner)
            }),
        };
        if is_kept {
            return false;
        }
    }
    holds_new
}

fn is_new(file: &File<'_>, id: Id) -> bool {
    let mut pending = vec![id];
    while let Some(id) = pending.pop() {
        match file.data(id) {
            Data::NewClass { .. } => return true,
            Data::Parenthesized { expr } | Data::TypeCast { expr, .. } => pending.push(*expr),
            Data::Assignment { value, .. } | Data::CompoundAssignment { value, .. } => {
                pending.push(*value);
            }
            Data::Conditional {
                then, otherwise, ..
            } => pending.extend([*then, *otherwise]),
            _ => {}
        }
    }
    false
}
