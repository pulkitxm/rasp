#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SOURCE: &str = "
.a { > .b:not(.c) >, .d > .e { f: g } }
.a +, .b ~, .c > { d: e }
@media (a: b) { > .b >, .c { d: e } }
";

#[test]
fn a_selector_can_end_in_a_combinator() {
    assert_matches_prettier("a.less", SOURCE);
}
