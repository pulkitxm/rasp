pub mod access;
mod accessors;
pub mod attributes;
pub mod braces;
pub mod calls;
pub mod code_lines;
pub mod commands;
pub mod config;
pub mod config_file;
mod custom_rules;
pub mod declarations;
pub mod effects;
pub mod escapes;
pub mod file;
pub mod folding;
pub mod geometry;
mod kinds;
pub mod layout;
#[cfg(test)]
pub mod layout_testing;
#[cfg(test)]
mod marked;
pub mod modifiers;
pub mod names;
pub mod options;
pub mod ordering;
pub mod patterns;
pub mod project;
pub mod quick;
pub mod report;
pub mod rules;
pub mod scopes;
pub mod super_calls;
pub mod test_classes;
#[cfg(test)]
mod testing;
mod trivia;
pub mod visible_names;

use std::borrow::Cow;
use std::path::Path;

use crate::arena::Arena;
use crate::parser::{LanguageMode, SyntaxError, parse_source_file};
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

const MAXIMUM_PASSES: usize = 10;

pub fn fix(path: &Path, source: &str, config: &Configuration) -> Result<String, SyntaxError> {
    let start = with_line_feeds(source);
    let mut rules: Vec<&Rule> = config.enabled_rules().collect();
    let mut text = start.clone().into_owned();
    let mut passes = 0;
    loop {
        let changed = fix_once(path, &mut text, config, &rules)?;
        passes += 1;
        if changed.is_empty() {
            break;
        }
        if passes == MAXIMUM_PASSES {
            rules.retain(|rule| !changed.contains(&rule.id));
            text = start.clone().into_owned();
            passes = 0;
        }
    }
    if source.contains("\r\n") {
        text = text.replace('\n', "\r\n");
    }
    Ok(text)
}

fn fix_once(
    path: &Path,
    text: &mut String,
    config: &Configuration,
    rules: &[&Rule],
) -> Result<Vec<&'static str>, SyntaxError> {
    let mut changed = Vec::new();
    let mut rules = rules.iter();
    while let Some((rule, fixed)) = with_file(path, text, |file| {
        let commands = Commands::new(file);
        rules.find_map(|rule| {
            let mut edits = run(rule, file, &config.options(rule)).edits;
            edits.retain(|edit| commands.is_enabled(&rule.identifiers(), edit.location));
            let fixed = with_edits(text, edits);
            (fixed != *text && with_file(path, &fixed, |_| ()).is_ok()).then_some((rule, fixed))
        })
    })? {
        *text = fixed;
        changed.push(rule.id);
    }
    Ok(changed)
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
    let root = parse_source_file(&arena, source, LanguageMode::Swift5)
        .map_err(|error| error.at(source))?;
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

#[cfg(test)]
pub mod tests {
    use super::file::Location;
    use super::*;

    pub fn linted(rule: &str, options: &str, source: &str) -> Vec<Violation> {
        lint(Path::new("a.swift"), source, &configuration(rule, options))
            .expect("the source is valid")
    }

    pub fn findings(rule: &str, options: &str, source: &str) -> Vec<String> {
        linted(rule, options, source)
            .into_iter()
            .map(|violation| {
                let Location { line, character } = violation.location;
                character.map_or_else(
                    || line.to_string(),
                    |character| format!("{line}:{character}"),
                )
            })
            .collect()
    }

    pub fn fixed(rule: &str, options: &str, source: &str) -> String {
        fix(Path::new("a.swift"), source, &configuration(rule, options))
            .expect("the source is valid")
    }

    fn configuration(rule: &str, options: &str) -> Configuration {
        let options = options.replace('\n', "\n  ");
        let text = format!("only_rules: [{rule}]\n{rule}:\n  {options}");
        Configuration::from_yaml(&text).expect("the configuration is valid")
    }
}
pub mod views;
