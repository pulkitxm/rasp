#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SOURCE: &str = "a {
  --target: #UserMenu;
  background: var(#UserContext-icons: --icon);
  color: #ABC;
  border-color: #ABCDEFAB;
  outline-color: #ABCDEFABCD;
}
";

#[test]
fn only_hex_colors_lose_their_capitals() {
    assert_matches_prettier("input.css", SOURCE);
}
