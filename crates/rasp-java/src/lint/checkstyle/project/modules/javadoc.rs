mod content;
mod docs;
mod method;
mod missing;
mod package;
mod pattern;
mod scope;
mod tags;
mod types;
mod written;

use super::super::{Build, Check, Options};
pub(crate) use docs::{Comments, Reader};

pub(in super::super) const CHECKS: &[(&str, Build)] = &[
    ("AtclauseOrder", content::order),
    ("InvalidJavadocPosition", position),
    ("JavadocBlockTagLocation", written::block_tags),
    ("JavadocContentLocation", written::location),
    ("JavadocLeadingAsteriskAlign", content::alignment),
    ("JavadocMethod", method::javadoc_method),
    ("JavadocMissingLeadingAsterisk", content::asterisks),
    ("JavadocMissingWhitespaceAfterAsterisk", written::whitespace),
    ("JavadocPackage", package::folder),
    ("JavadocParagraph", content::paragraphs),
    ("JavadocRegexp", pattern::build),
    ("JavadocTagContinuationIndentation", content::continuation),
    ("JavadocType", types::javadoc_type),
    ("JavadocVariable", missing::variable),
    ("MissingDeprecated", written::deprecated),
    ("MissingJavadocMethod", missing::method),
    ("MissingJavadocPackage", missing::package),
    ("MissingJavadocType", missing::type_comment),
    ("NonEmptyAtclauseDescription", content::descriptions),
    ("RequireEmptyLineBeforeBlockTagGroup", content::spacing),
    ("SingleLineJavadoc", content::single),
    ("SummaryJavadoc", content::summary),
    ("WriteTag", written::tag),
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
