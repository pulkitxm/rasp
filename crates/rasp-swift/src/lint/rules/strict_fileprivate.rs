use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{DeclModifierSyntax, Keyword};

pub const RULE: Rule = Rule::warning("strict_fileprivate", check).opt_in();

const REASON: &str = "`fileprivate` should be avoided";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for modifier in file.nodes::<DeclModifierSyntax<'_>>() {
        if modifier.name().is_keyword(Keyword::Fileprivate) {
            report.at(modifier.start_position(), REASON);
        }
    }
}
