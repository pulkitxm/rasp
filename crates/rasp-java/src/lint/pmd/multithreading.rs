use super::report::{Kind, report};
use super::tree::{self, Role};
use super::{File, Rule, Violation, singletons};
use crate::ast::Flags;

const NOTIFY: Kind = ("UseNotifyAllInsteadOfNotify", 3);
const VOLATILE: Kind = ("AvoidUsingVolatile", 2);

pub(super) const RULES: &[Rule] = &[
    avoid_volatile,
    notify_all,
    singletons::double_checked_locking,
    singletons::unsafe_lazy_fields,
];

fn avoid_volatile(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, _) in tree::first_declarators(file, Role::Field) {
        if tree::explicit(file, id, Flags::VOLATILE) {
            let message = "Use of modifier volatile is not recommended.";
            report(file, found, VOLATILE, tree::name_span(file, id), message);
        }
    }
}

fn notify_all(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, _) in file.nodes() {
        if let Some((_, "notify", [])) = tree::called(file, id) {
            let span = tree::location(file, id);
            let message = "Call Thread.notifyAll() rather than Thread.notify()";
            report(file, found, NOTIFY, span, message);
        }
    }
}
