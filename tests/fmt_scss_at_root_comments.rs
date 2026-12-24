#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SOURCE: &str = r#"a {
  @at-root #{&}/**/#{""} { b: c }
  @at-root .a/* c */.b , .c { b: c }
  @at-root .a /* c */ > .b { b: c }
  @at-root .a, /* c */ .b { b: c }
  @at-root .a /* c */ , .b { b: c }
  @at-root /* c */ .a { b: c }
  @at-root .a /* c */ { b: c }
  @at-root :not(/* c */ .a) { b: c }
  @at-root [a /* é */ = b] { b: c }
  @at-root #{$a /* c */} .b { b: c }
  @at-root (without: /* c */ media) { b: c }
  @at-root .a
  /* c */
  .b,
  .c { b: c }
  @at-root .a // c
  .b { b: c }
  @at-root .a, // c
  .b { b: c }
}
"#;

#[test]
fn a_comment_keeps_the_at_root_selector_as_written() {
    assert_matches_prettier("input.scss", SOURCE);
}

#[test]
fn a_comment_keeps_its_place_with_windows_line_endings() {
    let endings = SOURCE.trim_end().replace('\n', "\r\n");
    assert_matches_prettier("input.scss", &endings);
}
