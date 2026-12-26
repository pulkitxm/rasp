#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SCSS: &str = "@supports (--a: b // one
  ) {
  c {
    d: e;
  }
}
@supports not (--a: b // one
  ) {
  c {
    d: e;
  }
}
@supports (--a: b /* one */) {
  c {
    d: e;
  }
}
";

#[test]
fn a_line_comment_in_a_custom_property_leaves_the_parenthesis_alone() {
    assert_matches_prettier("supports.scss", SCSS);
}
