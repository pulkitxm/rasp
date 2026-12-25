use super::Rule;
use crate::lint::calls::calls_without_message;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;

pub const RULE: Rule = Rule::warning("fatal_error_message", check).opt_in();

const REASON: &str = "A fatalError call should have a message";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in calls_without_message(file, "fatalError") {
        report.at(call.start_position(), REASON);
    }
}
