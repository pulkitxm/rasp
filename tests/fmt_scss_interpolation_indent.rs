#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SCSS: &str = ".a {
  --line: (
    #{tokens.get-variable('body-compact-line-height-long', map.get($body-compact, line-height))} *
      1em
  );
  inset-block-start: calc(
    #{tokens.get-variable('decorator-offset-long-name', $close-button-inset-long)} + #{$close-size * 0.5}
  );
  --hang: #{math.div($gutter-wide-long-name, 2) - math.div($gutter-condensed-long-name, 2)};
  --short: #{math.div($gutter, 2)};
  --sole: #{tokens.get-variable('decorator-offset-long-name', $close-button-inset-long-name)};
  margin: foo(#{tokens.get-variable('decorator-offset-long-name', $close-button-inset-long-name)});
  padding: 1px #{tokens.get-variable('decorator-offset-long-name', $close-button-inset-long-name)};
  width: math.max(1px, (#{tokens.get-variable('decorator-offset-long-name', $close-button-inset-long)} * 2));
}
";

#[test]
fn a_call_inside_an_interpolation_indents_from_the_enclosing_group() {
    assert_matches_prettier("interpolation.scss", SCSS);
}
