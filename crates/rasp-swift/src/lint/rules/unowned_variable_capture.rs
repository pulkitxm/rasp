use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{ClosureCaptureSpecifierSyntax, Keyword};

pub const RULE: Rule = Rule::warning("unowned_variable_capture", check).opt_in();

const REASON: &str = "Prefer capturing references as weak to avoid potential crashes";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let allows_unsafe = options.bool("allow_explicit_unsafe_unowned", false);
    for capture in file.nodes::<ClosureCaptureSpecifierSyntax<'_>>() {
        let is_unsafe = capture
            .detail()
            .is_some_and(|detail| detail.is_keyword(Keyword::Unsafe));
        if capture.specifier().is_keyword(Keyword::Unowned) && !(allows_unsafe && is_unsafe) {
            report.at(capture.start_position(), REASON);
        }
    }
}
