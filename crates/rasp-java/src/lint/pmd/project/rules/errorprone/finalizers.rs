use super::shared::{calls_super, is_on_super, operand};
use crate::ast::{Data, Id, Method};
use crate::lint::pmd::report::{Kind, Span, report};
use crate::lint::pmd::testing::is_void;
use crate::lint::pmd::tree::{self, Visibility};
use crate::lint::pmd::{File, Violation};

const CALLED: Kind = ("AvoidCallingFinalize", 3);
const FORGOTTEN: Kind = ("FinalizeDoesNotCallSuperFinalize", 3);
const HIDDEN: Kind = ("FinalizeShouldBeProtected", 3);
const OVERLOADED: Kind = ("FinalizeOverloaded", 3);
const USELESS: Kind = ("FinalizeOnlyCallsSuperFinalize", 3);

const NAME: &str = "finalize";

pub(super) fn called(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, _) in file.nodes() {
        let is_called = matches!(tree::called(file, id), Some((_, NAME, [])))
            && file.types().matches(id, "java.lang.Object#finalize()");
        if is_called && !(is_on_super(file, id) && is_in_finalizer(file, id)) {
            let message = "Avoid calling finalize() explicitly";
            report(file, found, CALLED, tree::location(file, id), message);
        }
    }
}

fn is_in_finalizer(file: &File<'_>, call: Id) -> bool {
    let owner = file
        .ancestors(call)
        .find_map(|above| match file.data(above) {
            Data::Method(method) if !method.constructor => {
                Some(method.name == NAME && method.params.is_empty() && is_void(file, method))
            }
            Data::Block { .. } if tree::is_nested(file, above) => Some(false),
            _ => None,
        });
    owner.unwrap_or(false)
}

fn finalizers<'f, 's>(file: &'f File<'s>) -> impl Iterator<Item = (Id, &'f Method<'s>)> {
    tree::methods(file).filter(|(_, method)| method.name == NAME && !method.constructor)
}

pub(super) fn overloaded(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, _) in finalizers(file).filter(|(_, method)| !method.params.is_empty()) {
        let message = "Finalize methods should not be overloaded";
        report(file, found, OVERLOADED, tree::name_span(file, id), message);
    }
}

pub(super) fn visible(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, method) in finalizers(file) {
        if method.params.is_empty() && tree::visibility(file, id) != Visibility::Protected {
            let message = "If you override finalize(), make it protected";
            report(file, found, HIDDEN, tree::name_span(file, id), message);
        }
    }
}

pub(super) fn useless(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, method) in finalizers(file) {
        let body = method.body.and_then(|body| tree::block(file, body));
        let is_useless = method.params.is_empty()
            && matches!(body, Some([only]) if is_super_statement(file, *only));
        if is_useless {
            let message = "Finalize should do something besides just calling super.finalize()";
            report(file, found, USELESS, tree::name_span(file, id), message);
        }
    }
}

fn is_super_statement(file: &File<'_>, statement: Id) -> bool {
    matches!(file.data(statement), Data::ExpressionStatement { expr }
        if calls_super(file, Some(*expr), NAME))
}

pub(super) fn forgotten(file: &File<'_>, found: &mut Vec<Violation>) {
    for (_, method) in finalizers(file) {
        let body = method.body.filter(|_| method.params.is_empty());
        let statements = body.and_then(|body| tree::block(file, body));
        let Some((last, span)) = statements.and_then(|all| last(file, all)) else {
            continue;
        };
        if !calls_super(file, operand(file, last), NAME) && !calls_in_finally(file, last) {
            let message = "Last statement in finalize method should be a call to super.finalize()";
            report(file, found, FORGOTTEN, span, message);
        }
    }
}

fn calls_in_finally(file: &File<'_>, statement: Id) -> bool {
    let Data::Try {
        finally: Some(finally),
        ..
    } = file.data(statement)
    else {
        return false;
    };
    let statements = tree::block(file, *finally).unwrap_or_default();
    statements.iter().any(|id| is_super_statement(file, *id))
}

fn last(file: &File<'_>, statements: &[Id]) -> Option<(Id, Span)> {
    let last = *statements.last()?;
    if tree::variable(file, last).is_none() {
        return Some((last, tree::location(file, last)));
    }
    let first = tree::runs(file, statements).last()?.first()?;
    Some((last, tree::name_span(file, *first)))
}
