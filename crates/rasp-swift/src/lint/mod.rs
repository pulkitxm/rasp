pub mod access;
pub mod attributes;
pub mod calls;
pub mod code_lines;
pub mod commands;
pub mod config;
pub mod config_file;
mod custom_rules;
pub mod declarations;
pub mod file;
pub mod folding;
mod kinds;
#[cfg(test)]
mod marked;
pub mod modifiers;
pub mod options;
pub mod ordering;
pub mod quick;
pub mod report;
pub mod rules;
pub mod scopes;
pub mod super_calls;
pub mod test_classes;
#[cfg(test)]
mod testing;

use std::borrow::Cow;
use std::path::Path;

use crate::arena::Arena;
use crate::parser::{SyntaxError, parse_source_file};
use commands::Commands;
use config::Configuration;
use custom_rules::CUSTOM_RULES;
use file::File;
use options::{Options, Severity};
use report::{Edit, Report, Violation};
use rules::{Rule, SUPERFLUOUS_DISABLE_COMMAND};

pub fn lint(
    path: &Path,
    source: &str,
    config: &Configuration,
) -> Result<Vec<Violation>, SyntaxError> {
    let source = with_line_feeds(source);
    let mut found = Vec::new();
    with_file(path, &source, |file| {
        let commands = Commands::new(file);
        let superfluous = config
            .enabled_rules()
            .find(|rule| rule.id == SUPERFLUOUS_DISABLE_COMMAND)
            .map(|rule| config.options(rule).severity(Severity::Warning));
        let mut keep = |identifiers: &[&str], violations: Vec<Violation>| {
            if let Some(severity) = superfluous {
                found.extend(commands.superfluous(identifiers, &violations, severity));
            }
            found.extend(
                violations
                    .into_iter()
                    .filter(|violation| commands.is_enabled(identifiers, violation.location)),
            );
        };
        for rule in config.enabled_rules() {
            let mut violations = run(rule, file, &config.options(rule)).violations;
            violations.retain(|violation| can_be_reported(&source, violation));
            keep(&rule.identifiers(), violations);
        }
        for (rule, mut violations) in custom_rules::check(file, config.enabled_custom_rules()) {
            violations.retain(|violation| can_be_reported(&source, violation));
            keep(&[&rule.id, CUSTOM_RULES], violations);
        }
        if let Some(severity) = superfluous {
            found.extend(commands.unknown_rules(&config.custom_rule_ids(), severity));
        }
    })?;
    for violation in &mut found {
        violation.severity = config.reported_severity(violation.severity);
    }
    found.sort_by(|a, b| (a.location, &a.rule).cmp(&(b.location, &b.rule)));
    Ok(found)
}

pub fn fix(path: &Path, source: &str, config: &Configuration) -> Result<String, SyntaxError> {
    let mut text = with_line_feeds(source).into_owned();
    for rule in config.enabled_rules() {
        let options = config.options(rule);
        let edits = with_file(path, &text, |file| {
            let commands = Commands::new(file);
            let mut edits = run(rule, file, &options).edits;
            edits.retain(|edit| commands.is_enabled(&rule.identifiers(), edit.location));
            edits
        })?;
        text = with_edits(&text, edits);
    }
    if source.contains("\r\n") {
        text = text.replace('\n', "\r\n");
    }
    Ok(text)
}

fn can_be_reported(source: &str, violation: &Violation) -> bool {
    let is_empty = source.is_empty() || source == "\n";
    let is_shebang = violation.location.line == 1 && source.starts_with("#!");
    !is_empty && !is_shebang
}

fn run<'r, 'a>(rule: &Rule, file: &'r File<'a>, options: &Options) -> Report<'r, 'a> {
    let mut report = Report::new(file, rule.id, options.severity(rule.severity));
    (rule.check)(file, options, &mut report);
    report
}

fn with_file<T>(
    path: &Path,
    source: &str,
    read: impl FnOnce(&File<'_>) -> T,
) -> Result<T, SyntaxError> {
    let arena = Arena::new();
    let root = parse_source_file(&arena, source).map_err(|error| error.at(source))?;
    Ok(read(&File::new(path, source, root)))
}

fn with_line_feeds(source: &str) -> Cow<'_, str> {
    if source.contains("\r\n") {
        Cow::Owned(source.replace("\r\n", "\n"))
    } else {
        Cow::Borrowed(source)
    }
}

fn with_edits(source: &str, mut edits: Vec<Edit>) -> String {
    edits.sort_by_key(|edit| (edit.start, edit.end));
    let mut text = String::with_capacity(source.len());
    let mut position = 0;
    for edit in edits {
        if edit.start < position {
            continue;
        }
        text.push_str(&source[position..edit.start]);
        text.push_str(&edit.text);
        position = edit.end;
    }
    text.push_str(&source[position..]);
    text
}
