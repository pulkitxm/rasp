use std::path::Path;

use super::lint;

pub fn findings(rule: &str, source: &str) -> Vec<(usize, usize, String)> {
    lint(Path::new("a.swift"), source, |name| name == rule)
        .expect("the source is valid")
        .into_iter()
        .map(|finding| (finding.line, finding.column, finding.message))
        .collect()
}

#[track_caller]
pub fn assert_found(rule: &str, source: &str, expected: &[(usize, usize, &str)]) {
    let found = findings(rule, source);
    let found: Vec<_> = found
        .iter()
        .map(|(line, column, message)| (*line, *column, message.as_str()))
        .collect();
    assert_eq!(found, expected, "{source}");
}
