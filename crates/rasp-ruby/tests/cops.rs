use std::fmt::Write as _;
use std::path::Path;

use rasp_ruby::config::{ConfigStore, Environment, Options as ConfigOptions};
use rasp_ruby::cop::Options;
use rasp_ruby::runner::{Request, run};

fn file_name(cop: &str) -> &'static str {
    match cop.split('/').next() {
        Some("Bundler") => "Gemfile",
        Some("Gemspec") => "a.gemspec",
        _ => "a.rb",
    }
}

#[test]
fn offenses_and_corrections_of_each_cop_match_rubocop() {
    let options = ConfigOptions {
        config: Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/cops.yml")),
        ..ConfigOptions::default()
    };
    let config = ConfigStore::new(Path::new("."), options, Environment::from_process())
        .for_pwd()
        .unwrap();
    let mut failures = Vec::new();
    let mut count = 0;
    let cases = include_str!("cops.txt").strip_suffix('\n').unwrap();
    for case in cases.split("\n@@ ") {
        count += 1;
        let (cop, case) = case.trim_start_matches("@@ ").split_once('\n').unwrap();
        let (source, expected) = case.split_once("\n== offenses\n").unwrap();
        let (offenses, corrected) = expected
            .split_once("\n== corrected\n")
            .map_or((expected, None), |(offenses, text)| (offenses, Some(text)));
        let request = Request {
            only: &[cop],
            options: Options {
                autocorrect: true,
                stdin: true,
                ..Options::default()
            },
            ..Request::default()
        };
        let outcome = run(file_name(cop), source, &config, request).unwrap();
        let mut found = String::new();
        for offense in &outcome.offenses {
            _ = writeln!(
                found,
                "{}:{} {}",
                offense.line, offense.column, offense.message
            );
        }
        if found.trim_end() != offenses.trim_end() || outcome.output.as_deref() != corrected {
            failures.push(format!("{cop}\n{source}\n{found}{:?}\n", outcome.output));
        }
    }
    assert!(count > 800);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
