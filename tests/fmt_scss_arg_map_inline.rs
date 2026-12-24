#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const ARGUMENTS: &str = "@include breakpoint((min: 1px) and (max: 2px));
@include breakpoint((min: 1px));
@include breakpoint((min: 1px) (max: 2px));
@include breakpoint($a, (min: 1px) and (max: 2px));
@include breakpoint($a, (min: 1px));
@include mq($key: (min: 1px) and (max: 2px));
.a {
  width: fn((a: 1) and (b: 2));
  width: fn((a: 1));
  width: fn(1 + (a: 1));
  width: map-get((a: 1) (b: 2), a);
}
$x: fn((a: 1) or (b: 2));
";

#[test]
fn maps_inside_compound_arguments_stay_inline() {
    assert_matches_prettier("arguments.scss", ARGUMENTS);
}
