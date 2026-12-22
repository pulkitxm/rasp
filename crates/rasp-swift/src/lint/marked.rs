use std::path::Path;

use super::config::Configuration;
use super::fix;
use super::lint;
use super::report::Violation;

pub fn violations(rule: &str, options: &str, source: &str) -> Vec<Violation> {
    lint(
        Path::new("marked.swift"),
        source,
        &configuration(rule, options),
    )
    .expect("the source parses")
}

pub fn fixed(rule: &str, options: &str, source: &str) -> String {
    fix(
        Path::new("marked.swift"),
        source,
        &configuration(rule, options),
    )
    .expect("the source parses")
}

pub fn assert_marked(rule: &str, options: &str, marked: &str) {
    let source = marked.replace('↓', "");
    let mut expected = Vec::new();
    for (line, number) in marked.split('\n').zip(1..) {
        let parts: Vec<_> = line.split('↓').collect();
        let mut character = 1;
        for part in &parts[..parts.len() - 1] {
            character += part.encode_utf16().count();
            expected.push((number, Some(character)));
        }
    }
    let found: Vec<_> = violations(rule, options, &source)
        .iter()
        .map(|violation| (violation.location.line, violation.location.character))
        .collect();
    assert_eq!(found, expected, "{marked}");
}

fn configuration(rule: &str, options: &str) -> Configuration {
    let options = if options.is_empty() { "{}" } else { options };
    Configuration::from_yaml(&format!("only_rules: [{rule}]\n{rule}: {options}"))
        .expect("the configuration is valid")
}
