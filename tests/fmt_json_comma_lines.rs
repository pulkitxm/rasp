#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SOURCE: &str = r#"{
  "a": 1
  // one
  ,
  "b": 2
  // two

  ,
  "c": 3
  /* three */
  ,

  "d": [
    1
    // four
    ,
    2
  ]
}
"#;

#[test]
fn a_comma_on_its_own_line_is_no_empty_line() {
    for name in ["a.json", "a.jsonc", "a.json5"] {
        assert_matches_prettier(name, SOURCE);
    }
}
