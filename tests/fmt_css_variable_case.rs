#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use std::path::PathBuf;

use prettier::{assert_matches_prettier, format_stdin};

const SOURCE: &str = r#"@headerBackground: #2d6fc7;
@headerColor:#f7f2c7;
@bodyFont:"Open Sans";
@bodySize:  1.5em  2px;
@mixinSet: {
  color: red;
}
@Media print {
  a {
    b: c;
  }
}
@Page :first {
  a: b;
}
@Page:first {
  a: b;
}

a {
  @localWidth: 1px;
  width: @localWidth;
  @mixinSet();
}
"#;

const GLUED: &str =
    "@mainColor:red;\n@AltColor : blue;\na {\n  color: @mainColor;\n  background: @AltColor;\n}\n";

const COLONS: &str = "@Nest :hover {}
@Custom-Selector :--h h1;
@Extend :hover;
";

const NAMES_AT_THE_END: &[&str] = &[
    "@foo",
    "@tailwind",
    "@content",
    "@layer",
    "@Foo",
    "a{b:c}@d",
];

#[test]
fn a_variable_of_another_language_in_a_css_file_keeps_its_name() {
    assert_matches_prettier("input.css", SOURCE);
}

#[test]
fn a_selector_after_the_name_makes_no_variable() {
    assert_matches_prettier("input.css", COLONS);
}

#[test]
fn a_file_may_end_after_an_at_rule_name() {
    for source in NAMES_AT_THE_END {
        assert_matches_prettier("input.css", source);
    }
    assert_matches_prettier("input.md", "```css\n@tailwind\n```\n");
}

#[test]
fn a_variable_glued_to_its_value_keeps_its_name() {
    let output = format_stdin(
        &PathBuf::from(env!("CARGO_BIN_EXE_rasp")),
        &["fmt"],
        "input.css",
        GLUED,
    );
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&output.stdout), GLUED);
}
