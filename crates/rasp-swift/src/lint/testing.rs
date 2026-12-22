use std::path::Path;

use super::config::Configuration;
use super::report::Violation;
use super::{fix, lint};

pub fn configuration(rule: &str, options: &str) -> Configuration {
    let text = format!("only_rules: [{rule}]\n{rule}: {options}\n");
    Configuration::from_yaml(&text).expect("the options are valid")
}

pub fn violations(rule: &str, options: &str, source: &str) -> Vec<Violation> {
    lint(Path::new("a.swift"), source, &configuration(rule, options)).expect("the source is valid")
}

pub fn positions(rule: &str, source: &str) -> Vec<(usize, usize)> {
    positions_with(rule, "{}", source)
}

pub fn positions_with(rule: &str, options: &str, source: &str) -> Vec<(usize, usize)> {
    violations(rule, options, source)
        .iter()
        .map(|violation| {
            let location = violation.location;
            (location.line, location.character.unwrap_or_default())
        })
        .collect()
}

pub fn fixed(rule: &str, source: &str) -> String {
    fixed_with(rule, "{}", source)
}

pub fn fixed_with(rule: &str, options: &str, source: &str) -> String {
    fix(Path::new("a.swift"), source, &configuration(rule, options)).expect("the source is valid")
}
