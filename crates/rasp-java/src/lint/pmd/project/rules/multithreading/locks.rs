use crate::ast::{Data, Flags};
use crate::lint::pmd::expressions::constructor_call;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::typing::is_exactly;
use crate::lint::pmd::{File, Violation, tree};

const MAP: Kind = ("UseConcurrentHashMap", 3);
const METHOD: Kind = ("AvoidSynchronizedAtMethodLevel", 3);
const STATEMENT: Kind = ("AvoidSynchronizedStatement", 3);

pub(super) fn on_methods(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, method) in tree::methods(file) {
        if !method.constructor && tree::explicit(file, id, Flags::SYNCHRONIZED) {
            let message = "Use block level locking rather than method level synchronization";
            report(file, found, METHOD, tree::name_span(file, id), message);
        }
    }
}

pub(super) fn statements(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        if matches!(node.data, Data::Synchronized { .. }) {
            let message = "Use ReentrantLock rather than synchronization";
            report(file, found, STATEMENT, tree::location(file, id), message);
        }
    }
}

pub(super) fn plain_maps(file: &File<'_>, found: &mut Vec<Violation>) {
    let types = file.types();
    for (id, variable) in tree::variables(file) {
        let Some(init) = variable.init.filter(|_| !variable.enum_constant) else {
            continue;
        };
        let created = tree::strip(file, init);
        if constructor_call(file, created).is_some()
            && is_exactly(file, id, "java.util.Map")
            && !types.is_a(created, "java.util.concurrent.ConcurrentMap")
        {
            let span = (tree::name_span(file, id).0, tree::span(file, init).1);
            let message = "If you run in Java5 or newer and have concurrent access, you should use the ConcurrentHashMap implementation";
            report(file, found, MAP, span, message);
        }
    }
}
