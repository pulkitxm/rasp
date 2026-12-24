use super::Rule;
use crate::characters::character_count;
use crate::lint::commands::{Action, Command};
use crate::lint::file::{File, Location};
use crate::lint::options::Options;
use crate::lint::report::Report;

pub const RULE: Rule = Rule::warning("blanket_disable_command", check);

const ALLOWED_RULES: [&str; 5] = [
    "file_header",
    "file_length",
    "file_name",
    "file_name_no_space",
    "single_test_class",
];

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let commands = Command::all(file);
    let list = |key| options.strings(key).unwrap_or_default();
    let allowed = list("allowed_rules");
    let always_blanket = list("always_blanket_disable");
    let is_allowed = |rule: &str| {
        ALLOWED_RULES.contains(&rule)
            || allowed.iter().any(|name| name == rule)
            || always_blanket.iter().any(|name| name == rule)
    };

    for (command, rule) in still_disabled(file, &commands, report) {
        if !is_allowed(rule) {
            report_rule(
                file,
                report,
                command,
                rule,
                format!(
                    "Use 'next', 'this' or 'previous' instead to disable the '{rule}' rule once, or re-enable it as soon as possible`"
                ),
            );
        }
    }
    for command in &commands {
        for rule in &command.rules {
            if always_blanket.iter().any(|name| name == rule) {
                check_always_blanket(file, report, command, rule);
            }
        }
    }
}

fn still_disabled<'c, 'a>(
    file: &File<'a>,
    commands: &'c [Command<'a>],
    report: &mut Report<'_, '_>,
) -> Vec<(&'c Command<'a>, &'a str)> {
    let mut disabled: Vec<(&Command<'a>, &str)> = Vec::new();
    for command in commands {
        for rule in &command.rules {
            let known = disabled.iter().position(|(_, name)| name == rule);
            match (command.action, known) {
                (Action::Disable, Some(_)) => report_rule(
                    file,
                    report,
                    command,
                    rule,
                    format!("The disabled '{rule}' rule was already disabled"),
                ),
                (Action::Enable, None) => report_rule(
                    file,
                    report,
                    command,
                    rule,
                    format!("The enabled '{rule}' rule was not disabled"),
                ),
                _ => {}
            }
            if command.modifier.is_some() || command.action == Action::Invalid {
                continue;
            }
            if let Some(index) = known {
                _ = disabled.remove(index);
            }
            if command.action == Action::Disable {
                disabled.push((command, rule));
            }
        }
    }
    disabled
}

fn check_always_blanket(
    file: &File<'_>,
    report: &mut Report<'_, '_>,
    command: &Command<'_>,
    rule: &str,
) {
    let reason = match command.action {
        Action::Enable => "thus doesn't need to be re-enabled",
        Action::Disable if command.modifier.is_some() => {
            "thus cannot be disabled locally with 'previous', 'this' or 'next'"
        }
        _ => return,
    };
    report_rule(
        file,
        report,
        command,
        rule,
        format!("The '{rule}' rule applies to the whole file and {reason}"),
    );
}

fn report_rule(
    file: &File<'_>,
    report: &mut Report<'_, '_>,
    command: &Command<'_>,
    rule: &str,
    reason: String,
) {
    let text = file
        .lines
        .get(command.line - 1)
        .map_or("", |line| line.text);
    let location = Location {
        line: command.line,
        character: text
            .split_once(rule)
            .map(|(before, _)| character_count(before) + 1),
    };
    report.location(location, report.severity, reason);
}
