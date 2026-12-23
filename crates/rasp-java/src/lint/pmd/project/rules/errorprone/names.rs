use crate::ast::{Class, ClassKind, Id};
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Role};
use crate::lint::pmd::{File, Violation};
use std::collections::BTreeSet;

const LIKE_CLASS: Kind = ("MethodWithSameNameAsEnclosingClass", 3);
const LIKE_METHOD: Kind = ("AvoidFieldNameMatchingMethodName", 3);
const LIKE_TYPE: Kind = ("AvoidFieldNameMatchingTypeName", 3);

const fn is_class_or_interface(class: &Class<'_>) -> bool {
    matches!(class.kind, ClassKind::Class | ClassKind::Interface) && !class.name.is_empty()
}

fn fields<'f>(file: &'f File<'_>, class: &'f Class<'_>) -> impl Iterator<Item = (Id, &'f str)> {
    class.members.iter().filter_map(|member| {
        let variable = tree::variable(file, *member)?;
        (tree::role(file, *member) == Role::Field).then_some((*member, variable.name))
    })
}

pub(super) fn fields_like_methods(file: &File<'_>, found: &mut Vec<Violation>) {
    for (_, class) in tree::classes(file) {
        if matches!(class.kind, ClassKind::Record | ClassKind::Annotation) {
            continue;
        }
        let methods: BTreeSet<String> = class
            .members
            .iter()
            .filter_map(|member| tree::method(file, *member))
            .filter(|method| !method.constructor)
            .map(|method| method.name.to_lowercase())
            .collect();
        if methods.is_empty() {
            continue;
        }
        for (id, name) in fields(file, class) {
            if methods.contains(&name.to_lowercase()) {
                let message = format!("Field {name} has the same name as a method");
                let span = tree::declared_span(file, id);
                report(file, found, LIKE_METHOD, span, message);
            }
        }
    }
}

pub(super) fn fields_like_types(file: &File<'_>, found: &mut Vec<Violation>) {
    let nearest = tree::nearest(file, |id, _| {
        tree::class(file, id).is_some_and(is_class_or_interface)
    });
    for (id, class) in tree::classes(file) {
        let Some(owner) = tree::lookup(&nearest, id).and_then(|id| tree::class(file, id)) else {
            continue;
        };
        let owner = owner.name.to_lowercase();
        for (id, name) in fields(file, class) {
            if name.to_lowercase() == owner {
                let message = "It is somewhat confusing to have a field name matching the declaring class name";
                report(
                    file,
                    found,
                    LIKE_TYPE,
                    tree::declared_span(file, id),
                    message,
                );
            }
        }
    }
}

pub(super) fn methods_like_classes(file: &File<'_>, found: &mut Vec<Violation>) {
    let names: BTreeSet<&str> = tree::classes(file)
        .filter(|(_, class)| is_class_or_interface(class))
        .map(|(_, class)| class.name)
        .collect();
    for (id, method) in tree::methods(file) {
        let is_like = !method.constructor
            && names.contains(method.name)
            && file.ancestors(id).any(|above| {
                tree::class(file, above)
                    .is_some_and(|class| is_class_or_interface(class) && class.name == method.name)
            });
        if is_like {
            let message = "A method should not have the same name as its containing class";
            report(file, found, LIKE_CLASS, tree::name_span(file, id), message);
        }
    }
}
