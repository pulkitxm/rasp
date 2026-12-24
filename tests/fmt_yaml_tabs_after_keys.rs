#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use std::path::Path;

use prettier::{assert_matches_prettier, format_stdin};

const SOURCE: &str = "a:\tb
b:\t\t-1
c:\t\t\td e
f:
  g:\th
  i:\ttrue
j: { k:\tl, m:\t\tn }
o: [p:\tq]
u: { ? x
  :\ty }
r:\ts # t
\"v\":\tw
";

#[test]
fn tabs_may_separate_a_key_from_its_value() {
    assert_matches_prettier("input.yaml", SOURCE);
}

#[test]
fn a_tab_cannot_indent_a_mapping_below_an_explicit_key() {
    let output = format_stdin(
        Path::new(env!("CARGO_BIN_EXE_rasp")),
        &["fmt"],
        "input.yaml",
        "? a\n:\tb: c\n",
    );
    assert!(!output.status.success());
}

#[test]
fn a_block_cannot_start_after_a_tab_on_the_line_of_its_key() {
    for text in ["a:\t- b\n", "a:\tb: c\n", "a:\t? b\n", "{ a:\t- b }\n"] {
        let output = format_stdin(
            Path::new(env!("CARGO_BIN_EXE_rasp")),
            &["fmt"],
            "input.yaml",
            text,
        );
        assert_eq!(output.status.code(), Some(2), "rasp accepted {text:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("Syntax error"),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
