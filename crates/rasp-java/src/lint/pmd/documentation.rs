use super::project::Check;
use super::report::{Kind, report};
use super::tree::{self, Visibility};
use super::typing::is_annotated;
use super::{File, Rule, Violation, comments};
use crate::ast::{Data, Id};
use crate::lint::checkstyle::project::Options;

const CONSTRUCTOR: Kind = ("UncommentedEmptyConstructor", 3);
const DANGLING: Kind = ("DanglingJavadoc", 3);
const METHOD: Kind = ("UncommentedEmptyMethodBody", 3);

pub(super) const RULES: &[Rule] = &[dangling_javadoc, uncommented_bodies];

fn dangling_javadoc(file: &File<'_>, found: &mut Vec<Violation>) {
    for doc in comments::dangling(file) {
        let message = "Javadoc comment does not belong to any class, method or field";
        report(file, found, DANGLING, (doc.start, doc.end), message);
    }
}

fn uncommented_bodies(file: &File<'_>, found: &mut Vec<Violation>) {
    for (_, method) in tree::methods(file) {
        if let Some(body) = method.body
            && !method.constructor
            && tree::block(file, body).is_some_and(<[_]>::is_empty)
        {
            let span = tree::span(file, body);
            if !comments::in_block(file, span) {
                report(file, found, METHOD, span, "Document empty method body");
            }
        }
    }
    empty_constructors(file, found, false);
}

pub(super) fn uncommented_constructors(options: &mut Options<'_>) -> Check {
    let ignores_calls = options.flag("ignoreExplicitConstructorInvocation", false);
    Box::new(move |file, found| empty_constructors(file, found, ignores_calls))
}

fn empty_constructors(file: &File<'_>, found: &mut Vec<Violation>, ignores_calls: bool) {
    let injected = [
        "javax.inject.Inject",
        "org.springframework.beans.factory.annotation.Autowired",
    ];
    for (id, method) in tree::methods(file) {
        let Some(body) = method
            .body
            .filter(|_| method.constructor && !method.compact)
        else {
            continue;
        };
        let is_empty = tree::block(file, body).is_some_and(|statements| match statements {
            [] => true,
            [only] => ignores_calls && is_constructor_call(file, *only),
            _ => false,
        });
        if is_empty
            && !comments::in_block(file, tree::span(file, body))
            && tree::visibility(file, id) != Visibility::Private
            && !is_annotated(file, id, &injected)
        {
            let span = tree::name_span(file, id);
            report(file, found, CONSTRUCTOR, span, "Document empty constructor");
        }
    }
}

fn is_constructor_call(file: &File<'_>, statement: Id) -> bool {
    let Data::ExpressionStatement { expr } = file.data(statement) else {
        return false;
    };
    matches!(file.data(*expr), Data::MethodInvocation { select, .. }
    if matches!(
        file.data(*select),
        Data::Identifier { name: "this" | "super" }
            | Data::MemberSelect { name: "this" | "super", .. }
    ))
}
