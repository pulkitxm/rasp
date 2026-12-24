#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use std::path::PathBuf;

use prettier::{assert_matches_prettier, format_stdin};

const SOURCE: &str = r##"$a: url("data:image/svg+xml,<svg viewBox='0 0 2 2'><circle r='.6' fill='#{$c}'/></svg>");
$b: "x '.50' '1.0' #{$c}";
$d: (
  a: 'x#{$c}"1.0"',
);

a {
  b: "x#{$c}'1.0'";
  c: "#{$c + '.50'}";
  --d: "r='.6' #{$c}";
}

@include m("r='.6' #{$c}");
"##;

const NESTED: &str = r#"a {
  b: "size-#{f(".50")}";
  c: "size-#{f(".50", "1.0", "1.50px")}'.50'";
}
"#;

#[test]
fn a_number_in_a_string_with_an_interpolation_is_kept() {
    assert_matches_prettier("input.scss", SOURCE);
}

#[test]
fn a_number_in_a_nested_string_is_kept() {
    let rasp = PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    let output = format_stdin(&rasp, &["fmt"], "input.scss", NESTED);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&output.stdout), NESTED);
}
