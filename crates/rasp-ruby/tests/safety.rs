use std::path::Path;

use rasp_ruby::config::{ConfigStore, Environment, Options as ConfigOptions};
use rasp_ruby::cop::Options;
use rasp_ruby::runner::{Error, Outcome, Request, run};

fn try_correct(config: &str, text: &str) -> Result<Outcome, Error> {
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
    let request = Request {
        options: Options {
            autocorrect: true,
            ..Options::default()
        },
        ..Request::default()
    };
    run("a.rb", text, &config, request)
}

fn correct(text: &str) -> Outcome {
    try_correct("safety.yml", text).unwrap()
}

fn assert_reported_only(text: &str, cop: &str) {
    let outcome = correct(text);
    assert_eq!(outcome.offenses.len(), 1, "{text}");
    assert_eq!(outcome.offenses[0].cop, cop, "{text}");
    assert_eq!(outcome.output, None, "{text}");
}

#[test]
fn corrections_that_break_a_regular_expression_are_not_applied() {
    let class = "Style/RedundantRegexpCharacterClass";
    assert_reported_only("x = /[a] +/x\n", class);
    assert_reported_only("x = /\\u{61 62}+[a]abcdef/\n", class);
    assert_reported_only(
        "x = /\\u{61 62}+\\:abcdef/\n",
        "Style/RedundantRegexpEscape",
    );
    let output = correct("x = /\\u{61 62}[a]\\:/\n").output;
    assert_eq!(output.as_deref(), Some("x = /\\u{61 62}a:/\n"));
}

#[test]
fn a_contradictory_configuration_is_an_error() {
    let error = try_correct("misconfigured.yml", "x = 1\n").unwrap_err();
    assert_eq!(
        error,
        Error::Config(
            "The `Naming/PredicatePrefix` cop is misconfigured. Prefix has_ must be included in \
             NamePrefix because it is included in ForbiddenPrefixes."
                .to_owned()
        )
    );
}

#[test]
fn code_that_is_nested_too_deep_is_an_error() {
    for text in [
        format!("x = {}1{}\n", "(".repeat(20_000), ")".repeat(20_000)),
        format!("x = {}{}\n", "[".repeat(20_000), "]".repeat(20_000)),
        format!("x = {}\n", "(".repeat(20_000)),
        format!("x = {}1{}\n", "\"#{".repeat(20_000), "}\"".repeat(20_000)),
        format!("x = a{}\n", ".b".repeat(20_000)),
        format!("x = {}a\n", "a + ".repeat(20_000)),
        format!("x = {}a\n", "a && ".repeat(20_000)),
        format!("x = {}a\n", "!".repeat(20_000)),
        format!("{}{}\n", "if a\n".repeat(20_000), "end\n".repeat(20_000)),
        format!("x = {}1{}\n", "{a: ".repeat(20_000), "}".repeat(20_000)),
    ] {
        let thread = std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn(move || try_correct("safety.yml", &text));
        let result = thread.unwrap().join().unwrap();
        assert!(matches!(result, Err(Error::Syntax(_))), "{result:?}");
    }
}
