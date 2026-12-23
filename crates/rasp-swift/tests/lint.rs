use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use rasp_swift::lint::config::Configuration;
use rasp_swift::lint::{fix, lint};
use serde::Deserialize;

#[derive(Deserialize)]
struct Group {
    config: String,
    examples: Vec<Example>,
}

#[derive(Deserialize)]
struct Example {
    path: PathBuf,
    source: String,
    findings: BTreeSet<String>,
    fixed: Option<String>,
}

const NEVER_FIXED: [&str; 20] = [
    "async_without_await",
    "empty_count",
    "final_test_case",
    "invisible_character",
    "joined_default_parameter",
    "legacy_nsgeometry_functions",
    "legacy_swiftui_aspect_ratio",
    "prefer_key_path",
    "private_swiftui_state",
    "private_unit_test",
    "redundant_nil_coalescing",
    "return_value_from_void_function",
    "self_binding",
    "strong_iboutlet",
    "test_case_accessibility",
    "trailing_closure",
    "unneeded_escaping",
    "unneeded_override",
    "unneeded_synthesized_initializer",
    "unneeded_throws_rethrows",
];

const KEPT_EXAMPLES: [(&str, &str); 3] = [
    ("implicit_optional_initialization", "26.swift"),
    ("implicit_optional_initialization", "28.swift"),
    ("implicit_optional_initialization", "29.swift"),
];

#[test]
fn every_rule_agrees_with_its_documented_examples() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/lint");
    let mut failures = Vec::new();
    let project = tempfile::tempdir().expect("a folder");
    fs::write(project.path().join(".swift-version"), "6.0\n").expect("a version");
    for entry in fs::read_dir(directory).expect("the examples") {
        let path = entry.expect("an entry").path();
        let rule = path.file_stem().expect("a rule").to_string_lossy();
        let text = fs::read_to_string(&path).expect("the examples of a rule");
        let groups: Vec<Group> = serde_json::from_str(&text).expect("valid examples");
        for group in groups {
            let config = Configuration::from_yaml(&group.config).expect("a valid configuration");
            for example in &group.examples {
                failures.extend(
                    check(&rule, &config, project.path(), example)
                        .map(|problem| format!("{rule} {}: {problem}", example.path.display())),
                );
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn check(rule: &str, config: &Configuration, project: &Path, example: &Example) -> Option<String> {
    let path = project.join(&example.path);
    let violations = match lint(&path, &example.source, config) {
        Ok(violations) => violations,
        Err(error) => return Some(format!("{error:?}")),
    };
    let findings: BTreeSet<_> = violations
        .iter()
        .filter(|violation| violation.rule == rule)
        .map(|violation| {
            format!(
                "{}:{} {}: {}",
                violation.location.line,
                violation
                    .location
                    .character
                    .map_or("-".to_owned(), |character| character.to_string()),
                violation.severity.name(),
                violation.reason
            )
        })
        .collect();
    if findings != example.findings {
        return Some(format!("{findings:?} instead of {:?}", example.findings));
    }
    let is_kept = NEVER_FIXED.contains(&rule)
        || KEPT_EXAMPLES
            .iter()
            .any(|(kept, path)| *kept == rule && example.path == Path::new(path));
    let expected = example
        .fixed
        .as_ref()
        .filter(|_| !is_kept)
        .unwrap_or(&example.source);
    let fixed = fix(&path, &example.source, config).expect("valid source");
    if fixed != *expected {
        return Some(format!("fixed to {fixed:?} instead of {expected:?}"));
    }
    let again = fix(&path, &fixed, config).expect("valid fixed source");
    (again != fixed).then(|| format!("a second fix gives {again:?}"))
}
