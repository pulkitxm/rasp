use std::fmt::Write as _;
use std::path::Path;

use rasp_ruby::config::{ConfigStore, Environment, Options as ConfigOptions};
use rasp_ruby::cop::Options;
use rasp_ruby::runner::{Request, run};

const INTERFACE_COPS: [&str; 3] = [
    "Sorbet/ForbidExtendTSigHelpersInShims",
    "Sorbet/ForbidRBIOutsideOfAllowedPaths",
    "Sorbet/SingleLineRbiClassModuleDefinitions",
];

fn file_name(cop: &str) -> &'static str {
    match cop.split('/').next() {
        Some("Bundler") => "Gemfile",
        Some("Gemspec") => "a.gemspec",
        Some("Rake") => "Rakefile",
        Some("Minitest") if cop == "Minitest/TestFileName" => "test/a.rb",
        Some("Minitest") => "a_test.rb",
        _ if INTERFACE_COPS.contains(&cop) => "a.rbi",
        Some("RSpec") => "a_spec.rb",
        _ => "a.rb",
    }
}

fn failures(config: &str, cases: &str) -> Vec<String> {
    let options = ConfigOptions {
        config: Some(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests")
                .join(config),
        ),
        ..ConfigOptions::default()
    };
    let config = ConfigStore::new(Path::new("."), options, Environment::from_process())
        .for_pwd()
        .unwrap();
    let mut failures = Vec::new();
    for case in cases.split("\n@@ ") {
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
    failures
}

#[test]
fn offenses_and_corrections_of_each_cop_match_rubocop() {
    let cases = include_str!("cops.txt");
    assert!(cases.matches("\n@@ ").count() > 800);
    let mut failures = failures("cops.yml", cases);
    failures.extend(self::failures("every_plugin.yml", cases));
    for plugin in [
        include_str!("minitest.txt"),
        include_str!("performance.txt"),
        include_str!("rake.txt"),
        include_str!("rspec.txt"),
        include_str!("shopify.txt"),
        include_str!("standard.txt"),
    ] {
        failures.extend(self::failures("every_plugin.yml", plugin));
    }
    failures.extend(self::failures("sorbet.yml", include_str!("sorbet.txt")));
    failures.extend(self::failures(
        "sorbet_options.yml",
        include_str!("sorbet_options.txt"),
    ));
    failures.extend(self::failures(
        "omit_parentheses.yml",
        include_str!("omit_parentheses.txt"),
    ));
    failures.extend(self::failures(
        "rspec_options.yml",
        include_str!("rspec_options.txt"),
    ));
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
