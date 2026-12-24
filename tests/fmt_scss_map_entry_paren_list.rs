#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const MAPS: &str = "$breakpoints: (
  'sm-only': (min-width: #{$sm}) and (max-width: #{$md - 1}),
  'print': (type: print) or (type: screen),
  'pair': (a: 1) (b: 2),
  'nested': (inner: (deep: 1)),
  'plain': 1px solid red,
  (key: 1): value,
);
$merged: map-merge($base, (primary: red, secondary: blue));
$list: (a: 1) (b: 2);
.a {
  width: if($condition, (a: 1), (b: 2));
}
";

const LOGIC: &str = "$x: $aaaaaaaaaaaaaaaaaaaa and $bbbbbbbbbbbbbbbbbbbbbbbbbb or $cccccccccccccccccccccccc and $ddddddddd;
";

#[test]
fn map_entries_led_by_a_paren_group_dedent_and_break_around_it() {
    assert_matches_prettier("maps.scss", MAPS);
}

#[test]
fn long_logical_chains_keep_the_operator_at_the_line_end() {
    assert_matches_prettier("logic.scss", LOGIC);
}
