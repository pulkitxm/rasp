#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const LISTS: &str = ".a {
  color: #{$a, $b};
  --x: #{$a, $b};
  color: #{red($b), green($b)};
  margin: #{$a 1px, $b};
  --long: #{red($a-color-with-a-name) 1px, green($a-color-with-a-name), blue($a-color-with-a-name)};
  --long: #{$a-variable-with-a-long-name, $another-variable-with-a-long-name, $the-third-one, $d};
  color: #{$a-variable-with-a-long-name, $another-variable-with-a-long-name, $the-third-one, $d};
}
$x: #{red($b), green($b)};
$x: #{red($a-color-with-a-name), green($a-color-with-a-name), blue($a-color-with-a-name)};
@include b(#{$a, $b});
@include b(#{red($a-color-with-a-name), green($a-color-with-a-name), blue($a-color-with-a-name)});
";

const OPERATIONS: &str = r#".a {
  background: svg($the-icon-for-the-previous-slide) #{"/*rtl:" + svg($the-icon-for-the-next) + "*/"};
  background: svg($the-icon-for-the-previous-slide) #{"/*rtl:" + svg($the-icon-for-the-next) + "*/"} no-repeat;
  --x: svg($the-icon-for-the-previous-slide) #{"/*rtl:" + svg($the-icon-for-the-next) + "*/"};
  background: svg($the-icon-for-the-previous), b #{"/*rtl:" + svg($the-icon-for-the-next) + "*/"};
  margin: 1px #{$a+$b} 2px #{$a - $b};
}
$z: svg($the-icon-for-the-previous-slide) #{"/*rtl:" + svg($the-icon-for-the-next) + "*/"};
"#;

const CONDITIONS: &str = r#"@if $a {
  .a {
    --image: #{escape-svg($a-variable-with-a-name-that-is-long-enough-to-pas)};
    --image: #{escape-svg($a-variable-with-a-name-that-is-long-enough-to-pass)};
    background: svg($the-icon-for-the-previous-slide) #{"/*rtl:" + svg($the-icon-for-the-next) + "*/"};
  }
} @else {
  .a {
    --image: #{escape-svg($a-variable-with-a-name-that-is-long-enough-to-pass)};
  }
}
"#;

#[test]
fn a_list_in_braces_breaks_like_the_list_of_the_declaration() {
    assert_matches_prettier("a.scss", LISTS);
}

#[test]
fn an_operation_in_braces_fills_the_line_it_starts_on() {
    assert_matches_prettier("a.scss", OPERATIONS);
}

#[test]
fn braces_below_a_condition_count_the_semicolon() {
    assert_matches_prettier("a.scss", CONDITIONS);
}
