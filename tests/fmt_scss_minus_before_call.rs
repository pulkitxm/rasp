#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SCSS: &str = ".a {
  width: math.div($gutter-wide-and-long, 2) - math.div($gutter-condensed-long, 2);
  width: $gutter-wide-and-very-long-variable-name - math.div($gutter-condensed, 2);
  width: $gutter-wide-and-very-long-variable-name - $gutter-condensed-long-name;
  width: $gutter-wide-and-very-long-variable-name + math.div($gutter-condensed, 2);
  height: calc(100% - var(--tearsheet-vertical-gap-long, calc(#{$spacing-11} + #{$spacing-03})));
  padding: calc((size('height') - var(--temp-expressive-line-height-long)) / 2 - to-rem(1px));
  margin: calc(density('padding-inline-long') * 3 + to-rem(16px) - to-rem(1px)) 0 0 0;
}
";

const LESS: &str = ".a {
  width: percentage(@gutter-wide-and-long, 2) - percentage(@gutter-condensed-long, 2);
  width: @gutter-wide-and-very-long-variable-name - percentage(@gutter-condensed, 2);
  width: @gutter-wide-and-very-long-variable-name - @gutter-condensed-long-name;
  width: @gutter-wide-and-very-long-variable-name + percentage(@gutter-condensed, 2);
  height: calc(100% - var(--tearsheet-vertical-gap-long, calc(@s11 + @s03)));
  padding: calc((size('height') - var(--temp-expressive-line-height-long)) / 2 - to-rem(1px));
  margin: calc(density('padding-inline-long') * 3 + to-rem(16px) - to-rem(1px)) 0 0 0;
}
";

#[test]
fn scss_minus_before_a_call_keeps_the_call_on_its_line() {
    assert_matches_prettier("hug.scss", SCSS);
}

#[test]
fn less_minus_before_a_call_still_breaks_after_the_minus() {
    assert_matches_prettier("hug.less", LESS);
}
