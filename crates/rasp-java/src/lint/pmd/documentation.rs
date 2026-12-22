use super::names::Names;
use super::report::{Kind, report};
use super::tree::{self, Visibility};
use super::{File, Rule, Violation, comments};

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
    let injected = Names::new(
        file,
        &[
            "javax.inject.Inject",
            "org.springframework.beans.factory.annotation.Autowired",
        ],
    );
    for (id, method) in tree::methods(file) {
        let Some(body) = method.body else {
            continue;
        };
        let span = tree::span(file, body);
        let is_empty = tree::block(file, body).is_some_and(<[_]>::is_empty);
        if !is_empty || method.compact || comments::in_block(file, span) {
            continue;
        }
        if !method.constructor {
            report(file, found, METHOD, span, "Document empty method body");
        } else if tree::visibility(file, id) != Visibility::Private && !injected.annotates(file, id)
        {
            let span = tree::name_span(file, id);
            report(file, found, CONSTRUCTOR, span, "Document empty constructor");
        }
    }
}
