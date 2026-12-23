use std::path::{Path, absolute};

use crate::ast::{ClassKind, Data, Flags};
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::typing::is_annotated;
use crate::lint::pmd::{File, Violation, tree};

use super::nodes::dotted;

const ABSTRACT: Kind = ("AbstractClassWithoutAbstractMethod", 3);
const FUNCTIONAL: Kind = ("ImplicitFunctionalInterface", 2);
const SUPPRESSION: Kind = ("UnnecessaryWarningSuppression", 3);
const MISMATCH: Kind = ("TypeNameMismatch", 3);

pub(super) fn without_abstract_method(file: &File<'_>, found: &mut Vec<Violation>) {
    let is_abstract = |id| tree::explicit(file, id, Flags::ABSTRACT);
    for (id, class) in tree::classes(file) {
        if tree::is_regular_class(class)
            && is_abstract(id)
            && class.extends.is_none()
            && class.implements.is_empty()
            && !class
                .members
                .iter()
                .any(|member| tree::method(file, *member).is_some() && is_abstract(*member))
        {
            let message = "This abstract class does not have any abstract methods";
            report(file, found, ABSTRACT, tree::name_span(file, id), message);
        }
    }
}

pub(super) fn implicit_functional(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, class) in tree::classes(file) {
        if class.kind == ClassKind::Interface
            && !is_annotated(file, id, &["java.lang.FunctionalInterface"])
            && !tree::explicit(file, id, Flags::SEALED)
            && file.types().is_functional_interface(id)
        {
            let message = "Annotate this interface with @FunctionalInterface or with @SuppressWarnings(\"PMD.ImplicitFunctionalInterface\") to clarify your intent.";
            report(file, found, FUNCTIONAL, tree::name_span(file, id), message);
        }
    }
}

pub(super) fn misplaced(file: &File<'_>, found: &mut Vec<Violation>) {
    let Data::CompilationUnit { package, types, .. } = file.data(file.root) else {
        return;
    };
    let path = Path::new(file.path);
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let expected = name.strip_suffix(".java").unwrap_or(&name);
    for id in types {
        let Some(class) = tree::class(file, *id) else {
            continue;
        };
        if !class.name.is_empty() && class.name != expected {
            let name = class.name;
            let message =
                format!("Top-level type {name} should be defined in a file called {name}.java");
            report(file, found, MISMATCH, tree::name_span(file, *id), message);
        }
    }
    let Some(package) = package else {
        return;
    };
    let Data::Package { name, .. } = file.data(*package) else {
        return;
    };
    let folder = absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let folder = folder.parent().unwrap_or(path).to_string_lossy();
    let written = dotted(file, *name);
    if !folder.replace(['/', '\\'], ".").ends_with(&written) {
        let message = format!("File path does not match package {written}");
        report(file, found, MISMATCH, tree::span(file, *name), message);
    }
}

pub(super) fn unnecessary_suppressions(file: &File<'_>, found: &mut Vec<Violation>) {
    report(file, found, SUPPRESSION, (0, 0), "");
}
