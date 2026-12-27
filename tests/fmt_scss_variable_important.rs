#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use std::path::Path;

use prettier::{assert_matches_prettier, format_stdin};

const VARIABLES: &str = r#"$a: "One Font", mono !important;
$a: one two, three four !important;
$a: (b, c) !important;
$a: (b: c) !important;
$a: b, c /* d */ !important;
$a: b !important;
$a: make($first, (b: c)) !important;
$a-name-of-a-variable: "One Font", "Another Font With A Long Name", mono, serif !important;
$a: a-name-of-a-value another-name-of-a-value-that-is-long a-third-name-of-a-value !important;

.a {
  $b: "One Font", mono !important;
}
"#;

#[test]
fn an_important_variable_breaks_as_without_it() {
    assert_matches_prettier("variables.scss", VARIABLES);
}

#[test]
fn an_important_behind_nested_properties_is_kept() {
    let rasp = Path::new(env!("CARGO_BIN_EXE_rasp"));
    let text = "a{font:{family:b}!important;c:d}";
    let kept = format_stdin(rasp, &["fmt"], "nested.scss", text);
    assert_eq!(
        String::from_utf8_lossy(&kept.stdout),
        "a {\n  font: {\n    family: b;\n  } !important;\n  c: d;\n}\n"
    );
}
