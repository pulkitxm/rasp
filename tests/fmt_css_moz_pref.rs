#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SOURCE: &str = r#"@media -moz-pref("a.b") {
  a{b:c}
}
@media -moz-pref("a.b") or -moz-pref("c.d") {
  a{b:c}
}
@media not   -moz-pref("a.b") {
  a{b:c}
}
@media -moz-pref("a.b") and (min-width:1px) and (not (-moz-pref("e"))) {
  a{b:c}
}
@media (min-width:1px) and (-moz-pref("a.b")), -moz-pref('x', "tabs") {
  a{b:c}
}
a {
  b: -moz-pref("a.b");
}
@import url("a.css") -moz-pref("a");
"#;

#[test]
fn a_media_query_can_ask_for_a_firefox_preference() {
    assert_matches_prettier("input.css", SOURCE);
}
