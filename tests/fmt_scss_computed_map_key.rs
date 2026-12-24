#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SOURCE: &str = r#"$a: (#{$color}: 1);
$b: ("n" + $key: $value);
$c: map-merge($a, ($color: 1));
$d: ("n#{$key}": 1);
$e: (#{$color}: 1, b: 2, a-very-long-key-in-this-map: a-very-long-value, another-long-key: $another-long-value);
$f: (a: 1, #{$color}: 2);
$g: (
  // a
  #{$l}: $x,
  // b
  #{$d}: $y, // c
  /* d */ e: f // g
);
$h: (/* a */ #{$l}: $x, /* b */ c: d);
@function f($color) {
  $r: map-merge($r, ($color + "a": 1));
  @return map-merge($r, ($color + "a": 1));
}
"#;

#[test]
fn maps_with_a_computed_first_key_stay_inline() {
    assert_matches_prettier("input.scss", SOURCE);
}
