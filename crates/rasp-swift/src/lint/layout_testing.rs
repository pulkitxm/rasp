use std::path::Path;

use super::config::Configuration;
use super::options::Severity;
use super::{fix, lint};

pub fn configuration(rule: &str, options: &str) -> Configuration {
    Configuration::from_yaml(&format!("only_rules: {rule}\n{options}")).expect("the options parse")
}

pub fn findings(
    rule: &str,
    options: &str,
    source: &str,
) -> Vec<(usize, Option<usize>, Severity, String)> {
    lint(Path::new("a.swift"), source, &configuration(rule, options))
        .expect("the source parses")
        .into_iter()
        .map(|violation| {
            (
                violation.location.line,
                violation.location.character,
                violation.severity,
                violation.reason,
            )
        })
        .collect()
}

pub fn positions(rule: &str, options: &str, source: &str) -> Vec<(usize, Option<usize>)> {
    findings(rule, options, source)
        .into_iter()
        .map(|(line, character, ..)| (line, character))
        .collect()
}

pub fn fixed(rule: &str, options: &str, source: &str) -> String {
    fix(Path::new("a.swift"), source, &configuration(rule, options)).expect("the source parses")
}
