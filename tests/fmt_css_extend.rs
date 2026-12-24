#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SOURCE: &str = "a {
  @extend  .a   .b ,.c>.d;
  @extend .a:hover, .b:not(.c,.d) !optional;
  @extend .a+.b~.c   >.d;
  @extend .aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, .bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb, .ccccccccc;
}
";

const COMPARISONS: &str = "@if $a == 1 {
  b: c;
}
@while $a != 1 {
  b: c;
}
@if $a==1 {
  b: c;
}
@include foo($a = 1, b: (c=d));
";

#[test]
fn an_extended_selector_keeps_its_spaces() {
    assert_matches_prettier("input.css", SOURCE);
    assert_matches_prettier("input.less", SOURCE);
}

#[test]
fn a_comparison_in_a_css_at_rule_keeps_its_spaces() {
    assert_matches_prettier("input.css", COMPARISONS);
}
