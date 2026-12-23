use std::path::Path;

use rasp_ruby::config::{ConfigStore, Environment, Options};
use rasp_ruby::cop::Severity;
use rasp_ruby::runner::{Request, lint, run};

fn offenses(bytes: &[u8]) -> Vec<(&'static str, usize, usize, String)> {
    let options = Options {
        force_default_config: true,
        ..Options::default()
    };
    let config = ConfigStore::new(Path::new("."), options, Environment::from_process())
        .for_pwd()
        .unwrap();
    lint("a.rb", bytes.to_vec(), &config)
        .unwrap()
        .offenses
        .into_iter()
        .map(|offense| {
            assert_eq!(
                offense.severity == Severity::Fatal,
                offense.cop == "Lint/Syntax"
            );
            (offense.cop, offense.line, offense.column, offense.message)
        })
        .collect()
}

#[test]
fn every_syntax_error_is_an_offense() {
    let suffix = "\n(Using Ruby 2.7 parser; configure using `TargetRubyVersion` parameter, \
                  under `AllCops`)";
    let found = offenses(b"foo(,)\nbar\nbaz(,)\n");
    let expected = [1, 3].map(|line| {
        let message = format!("unexpected token tCOMMA{suffix}");
        ("Lint/Syntax", line, 4, message)
    });
    assert_eq!(found, expected);
}

#[test]
fn bytes_that_are_not_text_are_an_offense() {
    for (bytes, message) in [
        (&b"x = '\xe9'\n"[..], "Invalid byte sequence in utf-8."),
        (
            &b"# encoding: Nonsense\nx = 1\n"[..],
            "Unknown encoding name - nonsense.",
        ),
    ] {
        let found = offenses(bytes);
        assert_eq!(found, [("Lint/Syntax", 1, 0, message.to_owned())]);
    }
}

#[test]
fn a_file_in_a_declared_encoding_is_checked() {
    let found = offenses(b"# encoding: iso-8859-1\n\nfoo('\xe9'  )\n");
    let found: Vec<_> = found
        .iter()
        .filter(|found| found.0 != "Layout/EndOfLine")
        .map(|found| (found.0, found.1, found.2))
        .collect();
    assert_eq!(
        found,
        [
            ("Style/FrozenStringLiteralComment", 1, 0),
            ("Layout/ExtraSpacing", 3, 7),
            ("Layout/SpaceInsideParens", 3, 7)
        ]
    );
}

#[test]
fn a_message_about_a_binary_file_shows_its_text() {
    for rest in [&b""[..], b"# \xff\n"] {
        let start = b"# encoding: binary\n\n\xc3\xa9t\xc3\xa9.()\n";
        let found = offenses(&[start, rest].concat());
        let message = "Prefer the use of `\u{e9}t\u{e9}.call` over `\u{e9}t\u{e9}.()`.";
        assert!(
            found.contains(&("Style/LambdaCall", 3, 0, message.to_owned())),
            "{found:?}"
        );
    }
}

#[test]
fn decoded_text_with_a_binary_declaration_is_shown_as_it_is() {
    let config = ConfigStore::new(
        Path::new("."),
        Options {
            force_default_config: true,
            ..Options::default()
        },
        Environment::from_process(),
    )
    .for_pwd()
    .unwrap();
    let text = "# encoding: binary\n\n\u{e9}t\u{e9}.()\n";
    let outcome = run("a.rb", text, &config, Request::default()).unwrap();
    let message = "Prefer the use of `\u{e9}t\u{e9}.call` over `\u{e9}t\u{e9}.()`.";
    assert!(
        outcome
            .offenses
            .iter()
            .any(|found| found.message == message)
    );
}
