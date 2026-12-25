use super::Rule;
use crate::lint::calls::{compared_literals, is_empty_string};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;

pub const RULE: Rule = Rule::warning("empty_string", check).opt_in();

const REASON: &str = "Prefer checking `isEmpty` over comparing `string` to an empty string literal";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for (position, literal) in compared_literals(file) {
        if is_empty_string(literal) {
            report.at(position, REASON);
        }
    }
}
