use super::classes::is_class_or_interface;
use super::number;
use crate::ast::Data;
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Role};

const CLASS: Kind = ("ShortClassName", 4);
const GENERICS: Kind = ("GenericsNaming", 4);
const LONG: Kind = ("LongVariable", 3);
const METHOD: Kind = ("ShortMethodName", 3);
const SHORT: Kind = ("ShortVariable", 3);

fn length(name: &str) -> usize {
    name.chars().count()
}

pub(super) fn long_variables(options: &mut Options<'_>) -> Check {
    let minimum = number(options, "minimum", 17, 1..=100);
    Box::new(move |file, found| {
        for (id, variable) in tree::variables(file) {
            if length(variable.name) > minimum && variable.receiver_name.is_none() {
                let message = format!(
                    "Avoid excessively long variable names like {}",
                    variable.name
                );
                report(file, found, LONG, tree::declared_span(file, id), message);
            }
        }
    })
}

pub(super) fn short_variables(options: &mut Options<'_>) -> Check {
    let minimum = number(options, "minimum", 3, 1..=100);
    Box::new(move |file, found| {
        for (id, variable) in tree::variables(file) {
            if length(variable.name) >= minimum
                || variable.name == "_"
                || variable.receiver_name.is_some()
                || matches!(
                    tree::role(file, id),
                    Role::ForInit | Role::ForEach | Role::CatchParameter | Role::LambdaParameter
                )
            {
                continue;
            }
            let message = format!("Avoid variables with short names like {}", variable.name);
            report(file, found, SHORT, tree::declared_span(file, id), message);
        }
    })
}

pub(super) fn short_classes(options: &mut Options<'_>) -> Check {
    let minimum = number(options, "minimum", 5, 1..=100);
    Box::new(move |file, found| {
        for (id, class) in tree::classes(file) {
            if is_class_or_interface(class) && length(class.name) < minimum {
                let message = format!("Avoid short class names like {}", class.name);
                report(file, found, CLASS, tree::name_span(file, id), message);
            }
        }
    })
}

pub(super) fn short_methods(options: &mut Options<'_>) -> Check {
    let minimum = number(options, "minimum", 3, 1..=100);
    Box::new(move |file, found| {
        for (id, method) in tree::methods(file) {
            if !method.constructor && length(method.name) < minimum {
                let message = "Avoid using short method names";
                report(file, found, METHOD, tree::name_span(file, id), message);
            }
        }
    })
}

pub(super) fn generics(_: &mut Options<'_>) -> Check {
    Box::new(|file, found| {
        for (id, node) in file.nodes() {
            if let Data::TypeParameter { name, .. } = node.data
                && (length(name) > 1 || name.to_uppercase() != name)
            {
                let message = "Generics names should be a one letter long and upper case.";
                report(file, found, GENERICS, tree::span(file, id), message);
            }
        }
    })
}
