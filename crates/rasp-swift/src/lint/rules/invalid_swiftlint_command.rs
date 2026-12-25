use super::Rule;
use crate::lint::commands::{Action, Command, Modifier};
use crate::lint::file::{File, Location};
use crate::lint::options::Options;
use crate::lint::report::Report;

pub const RULE: Rule = Rule::warning("invalid_swiftlint_command", check);

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for command in Command::all(file) {
        let reason = if command.follows_word {
            "swiftlint command should be preceded by whitespace or a comment character"
        } else if command.action == Action::Invalid {
            "swiftlint command does not have a valid action"
        } else if command.modifier == Some(Modifier::Invalid) {
            "swiftlint command does not have a valid modifier"
        } else if command.rules.is_empty() {
            "swiftlint command does not specify any rules"
        } else {
            continue;
        };
        let location = Location {
            line: command.line,
            character: command.range.map(|(start, _)| start),
        };
        report.location(location, report.severity, reason);
    }
}
