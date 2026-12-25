use super::Rule;
use super::first_where::filters_followed_by;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;

pub const RULE: Rule = Rule::warning("last_where", check).opt_in();

const REASON: &str = "Prefer using `.last(where:)` over `.filter { }.last` in collections";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in filters_followed_by(file, "last") {
        report.at(call.start_position(), REASON);
    }
}
