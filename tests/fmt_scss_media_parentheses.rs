#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SOURCE: &str = r#"@media screen and (min-width: iv.$tablet) and (max-width: (iv.$desktop - 1px)) and (a: b) {
  a {
    b: c;
  }
}

@media screen and (max-width: math.div($a-very-long-variable-name, 2)) and (min-width: ($a + $b)) {
  a {
    b: c;
  }
}

@media (min-width: map.get($breakpoints, "md")) and (max-width: (map.get($breakpoints, "lg") - (1 * 2))) {
  a {
    b: c;
  }
}

@media screen and (max-width: ($wide - 1px)) {
  a {
    b: c;
  }
}
"#;

#[test]
fn parentheses_in_a_long_media_query_stay_on_the_line() {
    assert_matches_prettier("input.scss", SOURCE);
}
