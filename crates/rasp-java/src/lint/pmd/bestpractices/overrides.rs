use super::super::report::{Kind, report};
use super::super::tree;
use super::super::{File, Violation};

const RULE: Kind = ("MissingOverride", 3);

pub(super) fn missing(file: &File<'_>, found: &mut Vec<Violation>) {
    let types = file.types();
    for (id, method) in tree::methods(file) {
        if method.constructor
            || types.overridden(id).is_none()
            || types
                .annotation(method.modifiers, "java.lang.Override")
                .is_some()
        {
            continue;
        }
        let signature = tree::signature(file, method);
        let message = format!("The method '{signature}' is missing an @Override annotation.");
        report(file, found, RULE, tree::name_span(file, id), message);
    }
}
