use super::report::{Kind, report};
use super::tree::{self, Role};
use super::typing::{is_exactly, is_same_variable};
use super::{File, Rule, Violation, singletons};
use crate::ast::{Data, Flags, Id};

const FORMATTER: Kind = ("UnsynchronizedStaticFormatter", 3);
const GROUP: Kind = ("AvoidThreadGroup", 3);
const NOTIFY: Kind = ("UseNotifyAllInsteadOfNotify", 3);
const RUN: Kind = ("DontCallThreadRun", 4);
const VOLATILE: Kind = ("AvoidUsingVolatile", 2);

pub(super) const RULES: &[Rule] = &[
    avoid_volatile,
    notify_all,
    static_formatters,
    thread_groups,
    thread_runs,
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

fn thread_groups(file: &File<'_>, found: &mut Vec<Violation>) {
    let message = "Avoid using java.lang.ThreadGroup; it is not thread safe";
    for (id, node) in file.nodes() {
        let span = match &node.data {
            Data::NewClass { ty, .. } if file.types().is_a(*ty, "java.lang.ThreadGroup") => {
                tree::span(file, *ty)
            }
            Data::MethodInvocation { .. }
                if matches!(tree::called(file, id), Some((_, "getThreadGroup", _))) =>
            {
                tree::location(file, id)
            }
            _ => continue,
        };
        report(file, found, GROUP, span, message);
    }
}

fn thread_runs(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, _) in file.nodes() {
        if matches!(tree::called(file, id), Some((_, "run", [])))
            && file.types().matches(id, "java.lang.Thread#run()")
        {
            let message = "Dont call Thread.run() explicitly, use Thread.start()";
            report(file, found, RUN, tree::location(file, id), message);
        }
    }
}

fn static_formatters(file: &File<'_>, found: &mut Vec<Violation>) {
    let types = file.types();
    for (id, variable) in tree::first_declarators(file, Role::Field) {
        let is_formatter = tree::effective(file, id).contains(Flags::STATIC)
            && variable.ty.is_some_and(|ty| {
                types.is_a(ty, "java.text.Format")
                    && !is_exactly(file, ty, "org.apache.commons.lang3.time.FastDateFormat")
            });
        if !is_formatter {
            continue;
        }
        for usage in types.usages(id).iter() {
            if !is_receiver(file, *usage) || is_guarded(file, *usage) {
                continue;
            }
            let message = "Static Formatter objects should be accessed in a synchronized manner";
            report(
                file,
                found,
                FORMATTER,
                tree::location(file, *usage),
                message,
            );
        }
    }
}

fn is_receiver(file: &File<'_>, usage: Id) -> bool {
    let is_target = |call| {
        matches!(tree::called(file, call), Some((Some(target), ..))
            if tree::strip(file, target) == usage)
    };
    file.ancestors(tree::outermost(file, usage))
        .take(2)
        .any(is_target)
}

fn is_guarded(file: &File<'_>, usage: Id) -> bool {
    let lock = file
        .ancestors(usage)
        .find_map(|above| match file.data(above) {
            Data::Synchronized { expr: lock, .. } => Some(tree::strip(file, *lock)),
            _ => None,
        });
    lock.is_some_and(|lock| is_same_variable(file, lock, usage))
        || file.ancestors(usage).any(|above| {
            matches!(
                file.data(above),
                Data::Block {
                    is_static: true,
                    ..
                }
            )
        })
}
