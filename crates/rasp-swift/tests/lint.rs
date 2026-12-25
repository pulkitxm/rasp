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

const KEPT_EXAMPLES: [(&str, &str); 48] = [
    ("comma_inheritance", "13.swift"),
    ("direct_return", "7.swift"),
    ("direct_return", "8.swift"),
    ("duplicate_imports", "12.swift"),
    ("duplicate_imports", "14.swift"),
    ("duplicate_imports", "15.swift"),
    ("duplicate_imports", "16.swift"),
    ("duplicate_imports", "17.swift"),
    ("duplicate_imports", "18.swift"),
    ("duplicate_imports", "19.swift"),
    ("duplicate_imports", "20.swift"),
    ("duplicate_imports", "21.swift"),
    ("duplicate_imports", "22.swift"),
    ("duplicate_imports", "25.swift"),
    ("duplicate_imports", "26.swift"),
    ("duplicate_imports", "27.swift"),
    ("explicit_init", "12.swift"),
    ("implicit_optional_initialization", "22.swift"),
    ("implicit_optional_initialization", "26.swift"),
    ("implicit_optional_initialization", "28.swift"),
    ("implicit_optional_initialization", "29.swift"),
    ("implicit_return", "17.swift"),
    ("implicit_return", "18.swift"),
    ("implicit_return", "19.swift"),
    ("implicit_return", "20.swift"),
    ("legacy_constant", "20.swift"),
    ("legacy_constructor", "25.swift"),
    ("non_overridable_class_declaration", "9.swift"),
    ("prefer_self_in_static_references", "5.swift"),
    ("prefer_self_in_static_references", "6.swift"),
    ("redundant_type_annotation", "38.swift"),
    ("redundant_type_annotation", "40.swift"),
    ("redundant_type_annotation", "41.swift"),
    ("redundant_type_annotation", "42.swift"),
    ("redundant_type_annotation", "43.swift"),
    ("redundant_type_annotation", "44.swift"),
    ("redundant_type_annotation", "46.swift"),
    ("redundant_type_annotation", "47.swift"),
    ("redundant_type_annotation", "48.swift"),
    ("redundant_type_annotation", "49.swift"),
    ("redundant_type_annotation", "50.swift"),
    ("redundant_type_annotation", "55.swift"),
    ("redundant_void_return", "19.swift"),
    ("redundant_void_return", "20.swift"),
    ("superfluous_else", "6.swift"),
    ("superfluous_else", "7.swift"),
    ("superfluous_else", "8.swift"),
    ("superfluous_else", "9.swift"),
];

const PARTLY_FIXED: [(&str, &str, &str); 1] = [(
    "direct_return",
    "9.swift",
    "func f(i: Int) -> Int {\n    if i > 1 {\n        return 2\n    } else {\n        let b = 2, a = 1\n        return b\n    }\n}",
)];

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
    let partly = PARTLY_FIXED
        .iter()
        .find(|(partly, path, _)| *partly == rule && example.path == Path::new(path));
    let expected = example
        .fixed
        .as_ref()
        .filter(|_| !is_kept)
        .unwrap_or(&example.source);
    let expected = partly.map_or(expected.as_str(), |(_, _, fixed)| fixed);
    let fixed = match fix(&path, &example.source, config) {
        Ok(fixed) => fixed,
        Err(error) => return Some(format!("cannot fix the source: {error}")),
    };
    if fixed != expected {
        return Some(format!("fixed to {fixed:?} instead of {expected:?}"));
    }
    let again = match fix(&path, &fixed, config) {
        Ok(again) => again,
        Err(error) => return Some(format!("cannot fix the fixed source: {error}")),
    };
    (again != fixed).then(|| format!("a second fix gives {again:?}"))
}
