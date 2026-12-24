#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SOURCE: &str = r#"- # a
  # b
  c: d
- # a
  # b
  c
- # a
  # b
  - c
- # a

  # b
  c: d
-
  # a
  # b

  c: d
- # a
  c: d
- &x # a
  # b
  c: d
- &y # a
  c: d
- # a
  # b
  "c"
- # a
  # b
  [c, d]
- # a
  # b
  |
  c
- # a
  # b
- c
"#;

#[test]
fn several_comments_after_a_dash_stay_beside_it() {
    assert_matches_prettier("input.yml", SOURCE);
}

#[test]
fn several_comments_after_an_explicit_key_stay_beside_it() {
    assert_matches_prettier("input.yml", "? # a\n  # b\n  c: d\n: # e\n  # f\n  g: h\n");
}
