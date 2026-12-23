use super::shared::is_statement_call;
use crate::ast::{Data, Id};
use crate::lint::pmd::expressions::variable_access;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::typing::is_exactly;
use crate::lint::pmd::{File, Violation};

const IN_FINALLY: Kind = ("DoNotThrowExceptionInFinally", 4);
const LOGGED: Kind = ("UseCorrectExceptionLogging", 3);
const LOST: Kind = ("AvoidLosingExceptionInformation", 2);
const NULL_POINTER: Kind = ("AvoidCatchingNPE", 3);
const THROWABLE: Kind = ("AvoidCatchingThrowable", 3);

const ACCESSORS: [&str; 5] = [
    "java.lang.Throwable#getMessage()",
    "java.lang.Throwable#getLocalizedMessage()",
    "java.lang.Throwable#getCause()",
    "java.lang.Throwable#getStackTrace()",
    "java.lang.Object#toString()",
];

fn caught<'f>(file: &'f File<'_>, name: &'f str) -> impl Iterator<Item = (Id, Id)> {
    file.nodes().filter_map(move |(_, node)| {
        let Data::Catch { param, .. } = node.data else {
            return None;
        };
        let ty = tree::variable(file, param)?.ty?;
        let is_wanted =
            !matches!(file.data(ty), Data::UnionType { .. }) && is_exactly(file, ty, name);
        is_wanted.then_some((param, ty))
    })
}

pub(super) fn null_pointers(file: &File<'_>, found: &mut Vec<Violation>) {
    for (_, ty) in caught(file, "java.lang.NullPointerException") {
        let message =
            "Avoid catching NullPointerException; consider removing the cause of the NPE.";
        report(file, found, NULL_POINTER, tree::span(file, ty), message);
    }
}

pub(super) fn throwables(file: &File<'_>, found: &mut Vec<Violation>) {
    for (param, _) in caught(file, "java.lang.Throwable") {
        let message = "A catch statement should never catch throwable since it includes errors.";
        report(
            file,
            found,
            THROWABLE,
            tree::declared_span(file, param),
            message,
        );
    }
}

fn in_catch_blocks(file: &File<'_>) -> Vec<Option<Id>> {
    tree::nearest(file, |id, _| {
        file.parent(id).is_some_and(
            |above| matches!(file.data(above), Data::Catch { block, .. } if *block == id),
        )
    })
}

pub(super) fn lost_information(file: &File<'_>, found: &mut Vec<Violation>) {
    let blocks = in_catch_blocks(file);
    for (id, _) in file.nodes() {
        if tree::lookup(&blocks, id).is_some()
            && tree::called(file, id).is_some()
            && is_statement_call(file, id)
            && ACCESSORS
                .iter()
                .any(|pattern| file.types().matches(id, pattern))
        {
            let message = "Avoid statements in a catch block that invoke accessors on the exception without using the information";
            report(file, found, LOST, tree::location(file, id), message);
        }
    }
}

pub(super) fn thrown_in_finally(file: &File<'_>, found: &mut Vec<Violation>) {
    let blocks = tree::nearest(file, |id, _| {
        file.parent(id).is_some_and(
            |above| matches!(file.data(above), Data::Try { finally, .. } if *finally == Some(id)),
        )
    });
    let mut is_reported = vec![false; file.ast.len()];
    for (id, node) in file.nodes() {
        if !matches!(node.data, Data::Throw { .. }) {
            continue;
        }
        let mut around = tree::lookup(&blocks, id);
        while let Some(block) = around {
            let Some(slot) = is_reported.get_mut(block.0 as usize).filter(|slot| !**slot) else {
                break;
            };
            *slot = true;
            let (start, end) = tree::span(file, block);
            let start = file.previous(start).map_or(start, |token| token.start);
            let message =
                "A throw statement in a finally block makes the control flow hard to understand.";
            report(file, found, IN_FINALLY, (start, end), message);
            around = file
                .parent(block)
                .and_then(|above| tree::lookup(&blocks, above));
        }
    }
}

pub(super) fn logged(file: &File<'_>, found: &mut Vec<Violation>) {
    let blocks = in_catch_blocks(file);
    let types = file.types();
    for (id, _) in file.nodes() {
        let Some((_, _, args @ [_])) = tree::called(file, id) else {
            continue;
        };
        let mut around = tree::lookup(&blocks, id);
        if around.is_none()
            || args
                .iter()
                .any(|arg| tree::called(file, tree::strip(file, *arg)).is_some())
            || !types.matches(id, "org.apache.commons.logging.Log#_(java.lang.Object)")
        {
            continue;
        }
        let mut names = Vec::new();
        while let Some(catch) = around.and_then(|block| file.parent(block)) {
            if let Data::Catch { param, .. } = file.data(catch) {
                names.extend(tree::variable(file, *param).map(|param| param.name));
            }
            around = tree::lookup(&blocks, catch);
        }
        let is_named = |id: Id| variable_access(file, id).is_some_and(|name| names.contains(&name));
        let is_used = args.iter().any(|arg| {
            is_named(*arg)
                || tree::descendants(file, *arg, true)
                    .into_iter()
                    .any(is_named)
        });
        if is_used {
            let message = "Use the correct logging statement for logging exceptions";
            report(file, found, LOGGED, tree::location(file, id), message);
        }
    }
}
