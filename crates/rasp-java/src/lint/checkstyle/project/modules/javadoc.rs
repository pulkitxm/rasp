mod docs;
mod method;
mod missing;
mod scope;
mod tags;
mod types;

use super::super::{Build, Check, Options};
pub use docs::{Comments, Reader};

pub(in super::super) const CHECKS: &[(&str, Build)] = &[
    ("InvalidJavadocPosition", position),
    ("JavadocMethod", method::javadoc_method),
    ("JavadocType", types::javadoc_type),
    ("JavadocVariable", missing::variable),
    ("MissingJavadocMethod", missing::method),
    ("MissingJavadocPackage", missing::package),
    ("MissingJavadocType", missing::type_comment),
];

const UNREADABLE: &str = "The Javadoc comment has a syntax error here";

fn only_tight(options: &mut Options<'_>) {
    if options.flag("violateExecutionOnNonTightHtml", false) {
        options.refuse("violateExecutionOnNonTightHtml");
    }
}

fn position(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        for at in source.comments().misplaced(source) {
            found.text(at, "Put the comment directly before a declaration");
        }
    })
}
