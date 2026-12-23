use super::super::performance::support::{call_on, declarators, receiver};
use crate::ast::{ClassKind, Data, Id};
use crate::lint::pmd::expressions::{constructor_call, declared_type};
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Role};
use crate::lint::pmd::types::NameKind;
use crate::lint::pmd::{File, Violation};

const RUN: Kind = ("OverridingThreadRun", 3);
const USE: Kind = ("DoNotUseThreads", 3);

const EXECUTORS: &str = "java.util.concurrent.Executors";
const SERVICE: &str = "java.util.concurrent.ExecutorService";
const THREAD: &str = "java.lang.Thread";

pub(super) fn overridden_runs(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, class) in tree::classes(file) {
        let is_class = tree::is_anonymous(class)
            || matches!(class.kind, ClassKind::Class | ClassKind::Interface);
        let is_run = |member: &&Id| {
            tree::method(file, **member).is_some_and(|method| {
                !method.constructor && method.name == "run" && method.params.is_empty()
            })
        };
        let mut runs = class.members.iter().filter(is_run).peekable();
        if !is_class || runs.peek().is_none() || !file.types().is_class_a(id, THREAD) {
            continue;
        }
        for run in runs {
            let message = "Don't override Thread.run() method, use Runnable instead";
            report(file, found, RUN, tree::name_span(file, *run), message);
        }
    }
}

pub(super) fn used(file: &File<'_>, found: &mut Vec<Violation>) {
    let message = "To be compliant to J2EE, a webapp should not use any thread.";
    for (id, node) in file.nodes() {
        let span = match node.data {
            Data::Identifier { .. } | Data::MemberSelect { .. } => {
                if !is_type_of_threads(file, id) || is_allowed(file, id) {
                    continue;
                }
                tree::span(file, whole_type(file, id))
            }
            Data::MethodInvocation { .. } if is_call_on_service(file, id) => {
                tree::location(file, id)
            }
            _ => continue,
        };
        report(file, found, USE, span, message);
    }
}

fn is_thread(file: &File<'_>, id: Id) -> bool {
    let types = file.types();
    types.is_a(id, THREAD) || types.is_a(id, SERVICE)
}

fn is_type_of_threads(file: &File<'_>, id: Id) -> bool {
    let types = file.types();
    if types.name_kind(id) == NameKind::Type {
        return is_thread(file, id);
    }
    let is_service = matches!(
        file.parent(id).map(|above| file.data(above)),
        Some(Data::Uses { .. } | Data::Provides { .. })
    );
    is_service
        && types
            .find_class(&written_name(file, id))
            .is_some_and(|class| {
                let ty = types.declared_type(class);
                types.is_subtype_of(ty, THREAD) || types.is_subtype_of(ty, SERVICE)
            })
}

fn written_name(file: &File<'_>, name: Id) -> String {
    let (start, end) = tree::span(file, name);
    let tokens = file.tokens(start, end).iter();
    tokens.map(|token| file.token_text(*token)).collect()
}

fn whole_type(file: &File<'_>, id: Id) -> Id {
    let mut whole = id;
    while let Some(above) = file.parent(whole)
        && let Data::ParameterizedType { ty, .. } | Data::AnnotatedType { ty, .. } =
            file.data(above)
        && *ty == whole
    {
        whole = above;
    }
    whole
}

fn is_call_on_service(file: &File<'_>, call: Id) -> bool {
    receiver(file, call).is_some_and(|target| {
        !matches!(file.data(target), Data::MethodInvocation { .. })
            && (file.types().is_a(target, EXECUTORS) || file.types().is_a(target, SERVICE))
    })
}

fn is_allowed(file: &File<'_>, id: Id) -> bool {
    let types = file.types();
    if let Some(call) = call_on(file, id) {
        let is_class_loader = types.matches(call, "_#currentThread()")
            && call_on(file, call)
                .is_some_and(|outer| types.matches(outer, "_#getContextClassLoader()"));
        return is_class_loader || types.matches(call, "_#onSpinWait()");
    }
    let whole = whole_type(file, id);
    let declared = file.parent(whole).filter(|above| {
        declared_type(file, *above) == Some(whole)
            && matches!(
                tree::role(file, *above),
                Role::Field | Role::Local | Role::ForInit | Role::ForEach | Role::Resource
            )
    });
    declared.is_some_and(|variable| is_repeated(file, variable, whole))
}

fn is_repeated(file: &File<'_>, variable: Id, ty: Id) -> bool {
    let line = |id: Id| file.line(tree::span(file, id).0);
    let all = match declarators(file, variable) {
        [] => std::slice::from_ref(&variable),
        all => all,
    };
    let values = all.iter().filter_map(|other| {
        let init = tree::variable(file, *other)?.init?;
        Some(tree::strip(file, init))
    });
    let mut has_thread = false;
    for value in values {
        has_thread |= is_thread(file, value);
        if constructor_call(file, value).is_some_and(|(created, _)| line(created) != line(ty)) {
            return false;
        }
    }
    has_thread
}
