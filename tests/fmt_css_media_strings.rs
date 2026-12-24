#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SOURCE: &str = r##"@media screen and ("min-width:#{$foo}") {
  a {
    b: c;
  }
}

@media screen and ('min-width: #{$foo}') {
  a {
    b: c;
  }
}

@media #{$q} and ("a:#{$b}:#{$c + 1}") {
  a {
    b: c;
  }
}

@media ("#{$a}:#{$b}") and ("#{$c}") {
  a {
    b: c;
  }
}

@supports ("a:#{$b}") {
  a {
    b: c;
  }
}

@custom-media --a ("b:#{$c}");
"##;

#[test]
fn strings_in_media_queries_keep_their_interpolation() {
    assert_matches_prettier("input.scss", SOURCE);
}

#[test]
fn strings_in_less_media_queries_keep_their_interpolation() {
    assert_matches_prettier(
        "input.less",
        "@media (\"a: @{b}\") {\n  a {\n    b: c;\n  }\n}\n\n@media @c and (\"@{a}\") {\n  a {\n    b: c;\n  }\n}\n",
    );
}
