#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SOURCE: &str = r#"@import "one", // about the second
  "two", // about the third
  "three"; // about all

@import "one", // about the second
  /* more */ "two",
  "three";

@import "one", "two" /* about the second */, "three";

@import "one", /* a */ "two", /* b */ "three";

@import "one",
  // on its own line
  "two";

@import "one"
  /* x */
  , /* y */ "two";

@import "one"
  /* x */
  , "two";

@import "one" /* x */ /* y */, "two", "three" /* z */;
"#;

#[test]
fn comments_between_imported_files_stay_in_place() {
    assert_matches_prettier("input.scss", SOURCE);
}
