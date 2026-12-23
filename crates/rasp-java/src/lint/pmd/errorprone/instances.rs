use super::settings::list;
use crate::ast::{Class, ClassKind, Data, Flags, Id};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Visibility};
use crate::lint::pmd::typing::is_annotated;
use crate::lint::pmd::{File, Violation};

const UNREACHABLE: Kind = ("MissingStaticMethodInNonInstantiatableClass", 3);
const GENERATED: &[&str] = &[
    "lombok.NoArgsConstructor",
    "lombok.RequiredArgsConstructor",
    "lombok.AllArgsConstructor",
    "lombok.Builder",
];
const INJECTED: &[&str] = &[
    "org.springframework.beans.factory.annotation.Autowired",
    "javax.inject.Inject",
    "com.google.inject.Inject",
    "lombok.Builder",
];

const INJECTED_TEXT: &str = "org.springframework.beans.factory.annotation.Autowired,javax.inject.Inject,com.google.inject.Inject,lombok.Builder";

pub(super) fn unreachable_class(file: &File<'_>, found: &mut Vec<Violation>) {
    unreachable(file, INJECTED, found);
}

pub(crate) fn unreachable_classes(options: &mut Options<'_>) -> Check {
    let injected = list(options, "annotations", INJECTED_TEXT);
    Box::new(move |file, found| {
        let injected: Vec<&str> = injected.iter().map(String::as_str).collect();
        unreachable(file, &injected, found);
    })
}

fn unreachable(file: &File<'_>, injected: &[&str], found: &mut Vec<Violation>) {
    for (id, class) in tree::classes(file) {
        if !tree::is_top_level(file, id)
            || !matches!(class.kind, ClassKind::Class | ClassKind::Interface)
        {
            continue;
        }
        let is_utility = is_annotated(file, id, &["lombok.experimental.UtilityClass"]);
        if (is_utility || is_closed(file, (id, class), injected))
            && !is_reachable(file, (id, class), is_utility)
        {
            let message =
                "Class cannot be instantiated and does not provide any static methods or fields";
            report(file, found, UNREACHABLE, tree::name_span(file, id), message);
        }
    }
}

fn is_closed(file: &File<'_>, (id, class): (Id, &Class<'_>), injected: &[&str]) -> bool {
    let mut constructors = class
        .members
        .iter()
        .filter(|member| tree::method(file, **member).is_some_and(|method| method.constructor))
        .peekable();
    constructors.peek().is_some()
        && constructors.all(|constructor| {
            tree::visibility(file, *constructor) == Visibility::Private
                && !is_annotated(file, *constructor, injected)
        })
        && !is_annotated(file, id, GENERATED)
}

fn is_reachable(file: &File<'_>, (id, outer): (Id, &Class<'_>), is_utility: bool) -> bool {
    let types = file.types();
    let binary = types
        .declared_class(id)
        .map_or_else(String::new, |class| types.class(class).binary);
    outer.members.iter().any(|member| {
        let is_static = tree::effective(file, *member).contains(Flags::STATIC);
        let is_open = |id: Id| tree::visibility(file, id) != Visibility::Private;
        match file.data(*member) {
            Data::Method(method) => {
                !method.constructor && (is_utility || is_static) && is_open(*member)
            }
            Data::Variable(variable) => {
                !variable.enum_constant && (is_utility || is_static) && is_open(*member)
            }
            Data::Class(class) if matches!(class.kind, ClassKind::Class | ClassKind::Interface) => {
                let extended = class.extends.iter().chain(match class.kind {
                    ClassKind::Interface => class.implements.as_slice(),
                    _ => &[],
                });
                is_static
                    && is_open(*member)
                    && (extended
                        .filter_map(|ty| tree::simple_name(file, *ty))
                        .any(|name| name == outer.name)
                        || class.members.iter().any(|method| {
                            is_open(*method) && returns_instance(file, *method, &binary)
                        }))
            }
            _ => false,
        }
    })
}

fn returns_instance(file: &File<'_>, method: Id, outer: &str) -> bool {
    let is_instance = |id: Id| match file.data(id) {
        Data::Return { expr: Some(expr) } => file.types().is_a(tree::strip(file, *expr), outer),
        _ => false,
    };
    tree::method(file, method).is_some_and(|method| !method.constructor)
        && tree::descendants(file, method, true)
            .into_iter()
            .any(is_instance)
}
