use std::path::Path;

use rasp_ruby::config::{Config, ConfigStore, Environment, Options as ConfigOptions};
use rasp_ruby::cop::{Options, Status};
use rasp_ruby::runner::{Outcome, Request, run};

fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text.chars();
    while let Some(c) = rest.next() {
        out.push(match c {
            '\\' => match rest.next() {
                Some('n') => '\n',
                Some('t') => '\t',
                other => other.unwrap(),
            },
            _ => c,
        });
    }
    out
}

fn config(name: &str) -> std::sync::Arc<Config> {
    let options = ConfigOptions {
        config: Some(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests")
                .join(name),
        ),
        ..ConfigOptions::default()
    };
    ConfigStore::new(Path::new("."), options, Environment::from_process())
        .for_pwd()
        .unwrap()
}

fn correct(text: &str) -> Outcome {
    let request = Request {
        options: Options {
            autocorrect: true,
            ..Options::default()
        },
        ..Request::default()
    };
    run("a.rb", text, &config("directives.yml"), request).unwrap()
}

#[test]
fn redundant_directives_match_rubocop() {
    let mut failures = Vec::new();
    for case in include_str!("directives.txt").split("@@ ").skip(1) {
        let (source, rest) = case.split_once('\n').unwrap();
        let (offenses, output) = rest.split_once("=>").unwrap();
        let source = unescape(source);
        let outcome = correct(&source);
        let found: String = outcome
            .offenses
            .iter()
            .filter(|offense| offense.status != Status::Disabled)
            .map(|offense| {
                let state = if offense.status == Status::Corrected {
                    "corrected"
                } else {
                    "left"
                };
                format!(
                    "{} {} {} {state} {}\n",
                    offense.line,
                    offense.column + 1,
                    offense.cop,
                    offense.message
                )
            })
            .collect();
        let result = outcome.output.unwrap_or_else(|| source.clone());
        if found != offenses
            || result
                != unescape(
                    output
                        .trim_end_matches('\n')
                        .strip_prefix(' ')
                        .unwrap_or_default(),
                )
        {
            failures.push(format!(
                "{source}\nexpected:\n{offenses}\nfound:\n{found}\n{result}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n---\n"));
}

#[test]
fn removing_a_pop_after_code_keeps_the_line_break() {
    let outcome = correct("a # rubocop:pop\nb\n");
    assert_eq!(outcome.output.as_deref(), Some("a\nb\n"));
    assert!(outcome.same_meaning);
}

#[test]
fn unknown_cops_are_reported_when_no_extension_can_provide_them() {
    let text = "# rubocop:disable Naming/PredicateNames\n\
                # rubocop:disable Minitest/MultipleAssertions\n\
                # rubocop:disable MultipleAssertions\n";
    let outcome = run("a.rb", text, &config("extension.yml"), Request::default()).unwrap();
    let lines: Vec<usize> = outcome
        .offenses
        .iter()
        .filter(|offense| offense.cop == "Lint/CopDirectiveSyntax")
        .map(|offense| offense.line)
        .collect();
    assert_eq!(lines, [1]);
}

#[test]
fn directives_for_the_cops_of_an_extension_are_kept() {
    let text = "x = 1 # rubocop:disable Minitest/MultipleAssertions\n\
                y = 1 # rubocop:disable Minitest/MultipleAssertions, Layout/LineLength\n\
                # rubocop:disable Minitest\nz = 1\n# rubocop:enable Minitest\n\
                w = 1 # rubocop:disable Rails/Date\n";
    let request = Request {
        options: Options {
            autocorrect: true,
            ..Options::default()
        },
        ..Request::default()
    };
    let outcome = run("a.rb", text, &config("extension.yml"), request).unwrap();
    assert_eq!(
        outcome.output.as_deref(),
        Some(
            "x = 1 # rubocop:disable Minitest/MultipleAssertions\n\
             y = 1 # rubocop:disable Minitest/MultipleAssertions\n\
             # rubocop:disable Minitest\nz = 1\n# rubocop:enable Minitest\n\
             w = 1 # rubocop:disable Rails/Date\n"
        )
    );
}
