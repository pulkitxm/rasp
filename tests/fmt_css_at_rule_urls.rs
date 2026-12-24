#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use std::path::PathBuf;

use prettier::{assert_matches_prettier, format_stdin};

const SOURCE: &str = "@a url(http://example.org);

@a b url(http://example.org) c url( //example.org/d ) e;

@a url(http://example.org)
{
  b: c;
}

.d {
  @e url(//example.org) f;
  background: url(http://example.org) no-repeat;
}
";

#[test]
fn urls_in_unknown_at_rules_are_no_comments() {
    assert_matches_prettier("input.scss", SOURCE);
}

#[test]
fn urls_in_unknown_less_at_rules_are_no_comments() {
    assert_matches_prettier(
        "input.less",
        "@a url(http://example.org);\n\n@b url(http://example.org)\n{\n  c: d;\n}\n",
    );
}

#[test]
fn a_long_url_takes_no_longer_per_byte() {
    let seconds = |slashes: usize| {
        let source = format!("a {{\n  b: url(data:x,{});\n}}\n", "//".repeat(slashes));
        let started = std::time::Instant::now();
        let rasp = PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
        let output = format_stdin(&rasp, &["fmt"], "input.css", &source);
        assert_eq!(output.stdout, source.as_bytes());
        started.elapsed().as_secs_f64()
    };
    let short = seconds(50_000).max(0.2);
    let long = seconds(500_000);
    assert!(long < short * 30.0, "{short} s, then {long} s");
}

#[test]
fn an_interpolated_url_in_an_unknown_at_rule_stays_whole() {
    let source = "@a URL(http://example.org/#{$b});\n";
    let rasp = PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    let output = format_stdin(&rasp, &["fmt"], "input.scss", source);
    assert_eq!(String::from_utf8_lossy(&output.stdout), source);
}

fn formatted(name: &str, source: &str) -> String {
    let rasp = PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    let output = format_stdin(&rasp, &["fmt"], name, source);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn a_comment_in_a_function_that_only_ends_in_url_stays_a_comment() {
    for name in ["my-url", "myurl", "my_url", "\u{e9}url"] {
        let text = formatted("input.scss", &format!("$x: {name}(//todo\n);\n"));
        let comment = text.lines().find(|line| line.contains("//todo"));
        assert!(
            comment.is_some_and(|line| line.ends_with("//todo")),
            "{text}"
        );
    }
}

#[test]
fn a_commented_url_over_two_lines_stays_a_comment() {
    let source = "// src: url(\n//  );\na {\n  b: c;\n}\n";
    for name in ["input.scss", "input.less"] {
        assert_eq!(formatted(name, source), source);
    }
}
