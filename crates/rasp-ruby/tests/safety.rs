use std::path::Path;

use rasp_ruby::config::{ConfigStore, Environment, Options as ConfigOptions};
use rasp_ruby::cop::Options;
use rasp_ruby::runner::{Outcome, Request, run};

fn correct(text: &str) -> Outcome {
    let options = ConfigOptions {
        config: Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/safety.yml")),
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
    run("a.rb", text, &config, request).unwrap()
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
