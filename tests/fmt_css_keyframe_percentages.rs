#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SOURCE: &str = "@keyframes a {
  0.00% { a: 1.0% }
  12.50%,.5% { a: b }
  50.0% { a: b }
  1e1% { a: b }
  05% { a: b }
  entry 0.0%, exit 100.00% { a: b }
  FROM, to { a: b }
}
";

#[test]
fn percentages_of_keyframes_are_kept() {
    for name in ["input.css", "input.scss", "input.less"] {
        assert_matches_prettier(name, SOURCE);
    }
}
