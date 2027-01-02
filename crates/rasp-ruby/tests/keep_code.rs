use std::path::Path;

use rasp_ruby::config::{ConfigStore, Environment, Options as ConfigOptions};
use rasp_ruby::cop::Options;
use rasp_ruby::runner::{Request, run};

fn corrected(cops: &str, text: &str, keep_code: bool) -> (usize, Option<String>) {
    let options = ConfigOptions {
        config: Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/keep_code.yml")),
        ..ConfigOptions::default()
    };
    let config = ConfigStore::new(Path::new("."), options, Environment::from_process())
        .for_pwd()
        .unwrap();
    let only: Vec<&str> = cops.split(',').collect();
    let request = Request {
        only: &only,
        options: Options {
            autocorrect: true,
            keep_code,
            ..Options::default()
        },
        ..Request::default()
    };
    let path = match cops.split('/').next() {
        Some("Minitest") => "test/a_test.rb",
        Some("RSpec") => "spec/a_spec.rb",
        _ => "a.rb",
    };
    let outcome = run(path, text, &config, request).unwrap();
    (outcome.offenses.len(), outcome.output)
}

fn cases(text: &str) -> Vec<(&str, &str)> {
    let cases = text.trim_end().split("\n@@ ");
    cases
        .map(|case| case.trim_start_matches("@@ ").split_once('\n').unwrap())
        .collect()
}

#[test]
fn corrections_of_plugins_that_change_the_program_are_only_reported() {
    let mut failures = Vec::new();
    for (cop, text) in cases(include_str!("keep_code.txt")) {
        let (_, output) = corrected(cop, text, false);
        if output.is_none() {
            failures.push(format!("{cop} corrects nothing in\n{text}"));
        }
        let (offenses, output) = corrected(cop, text, true);
        if offenses == 0 || output.is_some() {
            failures.push(format!("{cop}: {offenses} in\n{text}\n{output:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn other_corrections_of_these_cops_are_applied() {
    let mut failures = Vec::new();
    for (cop, case) in cases(include_str!("keep_code_corrected.txt")) {
        let (text, expected) = case.split_once("\n==\n").unwrap();
        let (_, output) = corrected(cop, text, true);
        if output.as_deref() != Some(expected) {
            failures.push(format!("{cop}\n{text}\n{output:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn directives_know_the_departments_and_cops_of_plugins() {
    let cop = "Migration/DepartmentName";
    let text = "# rubocop:disable Performance\n# rubocop:enable Performance\n";
    assert_eq!(corrected(cop, text, true), (0, None));
    let expected = "# rubocop:disable Performance/Detect\n".to_owned();
    assert_eq!(
        corrected(cop, "# rubocop:disable Detect\n", true),
        (1, Some(expected))
    );
}

#[test]
fn an_endless_method_keeps_the_comments_in_its_head() {
    let long = "why ".repeat(30);
    for text in [
        format!("def a(b) = # {long}\n  b.c\n"),
        format!("def a(b) # {long}\n  = b.c\n"),
        format!("def a = # {long}\n  # more\n  c\n"),
        format!("def # {long}\n  a = c\n"),
        format!("def self. # {long}\n  a(b) = b.c\n"),
    ] {
        for cop in ["Layout/LineLength", "Style/EndlessMethod"] {
            for keep_code in [true, false] {
                let found = corrected(cop, &text, keep_code);
                assert_eq!(found, (1, None), "{cop}: {text}");
            }
        }
    }
    let text = format!("def a(b) = c(b, # {long}\n             b) # end\n");
    let expected = format!("def a(b)\n  c(b, # {long}\n             b)\nend # end\n");
    let found = corrected("Layout/LineLength", &text, true);
    assert_eq!(found, (2, Some(expected)));
}
