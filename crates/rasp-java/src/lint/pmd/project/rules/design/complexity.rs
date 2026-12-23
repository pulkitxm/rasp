use std::collections::{BTreeMap, BTreeSet};

use super::metrics::{self, Paths, Switches, Totals};
use super::{number, positive};
use crate::ast::{Class, ClassKind, Data, Id, Method};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::File;
use crate::lint::pmd::errorprone::list;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Role};
use crate::lint::pmd::types::Ty;

const COGNITIVE: Kind = ("CognitiveComplexity", 3);
const COUPLING: Kind = ("CouplingBetweenObjects", 3);
const CYCLOMATIC: Kind = ("CyclomaticComplexity", 3);
const PATHS: Kind = ("NPathComplexity", 3);
const STATEMENTS: Kind = ("NcssCount", 3);

fn operations<'f, 's>(file: &'f File<'s>) -> impl Iterator<Item = (Id, &'f Method<'s>)> {
    tree::methods(file).filter(|(_, method)| !method.compact)
}

const fn operation_kind(method: &Method<'_>) -> &'static str {
    if method.constructor {
        "constructor"
    } else {
        "method"
    }
}

const fn class_kind(class: &Class<'_>) -> &'static str {
    if tree::is_anonymous(class) {
        return "class";
    }
    match class.kind {
        ClassKind::Interface => "interface",
        ClassKind::Annotation => "annotation",
        ClassKind::Enum => "enum",
        ClassKind::Record => "record",
        _ => "class",
    }
}

pub(super) fn cognitive(options: &mut Options<'_>) -> Check {
    let limit = positive(options, "reportLevel", 15);
    Box::new(move |file, found| {
        for (id, method) in operations(file) {
            let value = metrics::cognitive(file, id);
            if value >= limit {
                let message = format!(
                    "The {} '{}' has a cognitive complexity of {value}, current threshold is {limit}",
                    operation_kind(method),
                    tree::signature(file, method)
                );
                report(file, found, COGNITIVE, tree::name_span(file, id), message);
            }
        }
    })
}

pub(super) fn paths(options: &mut Options<'_>) -> Check {
    let limit = positive(options, "reportLevel", 200);
    Box::new(move |file, found| {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let switches = Switches::new(file);
        for (id, method) in operations(file) {
            let value = metrics::paths(file, &switches, id);
            if value >= limit {
                let message = format!(
                    "The {} '{}' has an NPath complexity of {value}, current threshold is {limit}",
                    operation_kind(method),
                    tree::signature(file, method)
                );
                report(file, found, PATHS, tree::name_span(file, id), message);
            }
        }
    })
}

fn choices(options: &mut Options<'_>, name: &'static str, known: &[&str]) -> Vec<String> {
    let chosen = list(options, name, "");
    if chosen.iter().any(|word| !known.contains(&word.as_str())) {
        options.refuse(name);
    }
    chosen
}

pub(super) fn cyclomatic(options: &mut Options<'_>) -> Check {
    let class_limit = positive(options, "classReportLevel", 80);
    let method_limit = positive(options, "methodReportLevel", 10);
    let chosen = choices(
        options,
        "cycloOptions",
        &["ignoreBooleanPaths", "considerAssert"],
    );
    let paths = Paths {
        ignores_booleans: chosen.iter().any(|word| word == "ignoreBooleanPaths"),
        counts_asserts: chosen.iter().any(|word| word == "considerAssert"),
    };
    Box::new(move |file, found| {
        let totals = metrics::cyclomatic(file, paths);
        for (id, class) in tree::classes(file) {
            let (sum, highest) = totals.of_operations(file, class);
            if sum >= class_limit && !tree::is_interface(class) {
                let message = format!(
                    "The {} '{}' has a total cyclomatic complexity of {sum} (highest {highest}).",
                    class_kind(class),
                    class.name
                );
                report(file, found, CYCLOMATIC, tree::name_span(file, id), message);
            }
        }
        for (id, method) in operations(file) {
            let value = totals.of(id);
            if value >= method_limit {
                let message = format!(
                    "The {} '{}' has a cyclomatic complexity of {value}.",
                    operation_kind(method),
                    tree::signature(file, method)
                );
                report(file, found, CYCLOMATIC, tree::name_span(file, id), message);
            }
        }
    })
}

pub(super) fn statements(options: &mut Options<'_>) -> Check {
    let method_limit = positive(options, "methodReportLevel", 60);
    let class_limit = positive(options, "classReportLevel", 1500);
    let counts_imports = !choices(options, "ncssOptions", &["countImports"]).is_empty();
    Box::new(move |file, found| {
        let totals = metrics::statements(file, counts_imports);
        for (id, class) in tree::classes(file) {
            let value = totals.of(id);
            if value >= class_limit {
                let message = format!(
                    "The {} '{}' has a NCSS line count of {value} (Highest = {}).",
                    class_kind(class),
                    class.name,
                    highest(file, &totals, class)
                );
                report(file, found, STATEMENTS, tree::name_span(file, id), message);
            }
        }
        for (id, method) in operations(file) {
            let value = totals.of(id);
            if value >= method_limit {
                let message = format!(
                    "The {} '{}' has a NCSS line count of {value}.",
                    operation_kind(method),
                    tree::signature(file, method)
                );
                report(file, found, STATEMENTS, tree::name_span(file, id), message);
            }
        }
    })
}

fn highest(file: &File<'_>, totals: &Totals, class: &Class<'_>) -> String {
    if metrics::operations(file, class).next().is_none() {
        return i32::MIN.to_string();
    }
    totals.of_operations(file, class).1.to_string()
}

pub(super) fn coupling(options: &mut Options<'_>) -> Check {
    let limit = positive(options, "threshold", 20);
    Box::new(move |file, found| {
        let is_owner = |_, data: &Data<'_>| matches!(data, Data::Class(class) if is_counted(class));
        let owners = tree::nearest(file, is_owner);
        let mut used: BTreeMap<Id, BTreeSet<Ty>> = BTreeMap::new();
        for (id, _) in file.nodes() {
            if let Some(ty) = used_type(file, id)
                && let Some(owner) = tree::lookup(&owners, id)
                && !tree::class(file, owner).is_some_and(tree::is_interface)
                && let Some(ty) = coupled_type(file, id, ty)
            {
                _ = used.entry(owner).or_default().insert(ty);
            }
        }
        for (id, types) in used {
            if types.len() > limit {
                let message = format!(
                    "A value of {} may denote a high amount of coupling within the class (threshold: {})",
                    number(types.len()),
                    number(limit)
                );
                report(file, found, COUPLING, tree::name_span(file, id), message);
            }
        }
    })
}

const fn is_counted(class: &Class<'_>) -> bool {
    !tree::is_anonymous(class) && matches!(class.kind, ClassKind::Class | ClassKind::Interface)
}

fn used_type(file: &File<'_>, id: Id) -> Option<Id> {
    let ty = match file.data(id) {
        Data::Method(method) if !method.constructor => method.return_type,
        Data::Variable(variable) => variable
            .ty
            .filter(|_| !variable.is_var && is_typed_declaration(file, id)),
        _ => None,
    };
    let name = tree::name_span(file, id).0;
    ty.map(|ty| tree::written_type(file, ty, name))
}

fn is_typed_declaration(file: &File<'_>, id: Id) -> bool {
    let is_receiver = file
        .parent(id)
        .and_then(|above| tree::method(file, above))
        .is_some_and(|method| method.receiver == Some(id));
    let is_declaration = matches!(
        tree::role(file, id),
        Role::Field
            | Role::Local
            | Role::ForInit
            | Role::ForEach
            | Role::Resource
            | Role::Parameter
    );
    is_declaration && !is_receiver && tree::is_first_declarator(file, id)
}

fn coupled_type(file: &File<'_>, id: Id, node: Id) -> Option<Ty> {
    let types = file.types();
    let ty = types.type_of(node);
    let mut element = ty;
    while let Some(component) = types.component(element) {
        element = component;
    }
    if element.is_primitive() || element == Ty::VOID {
        return None;
    }
    let class = types.class_of(element);
    if class.is_some_and(|class| types.class(class).package == "java.lang") {
        return None;
    }
    let enclosing = tree::enclosing_class(file, id).and_then(|class| types.declared_class(class));
    let is_own = element == ty && class.is_some() && class == enclosing;
    (!is_own).then_some(ty)
}
