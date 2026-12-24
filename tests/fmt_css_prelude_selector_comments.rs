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

const NEST: &str = "@nest .a /**/&, .b > & { c: d; }
@nest .a &/* c */ , .b > /* c */ & { c: d; }
@nest .a &, /* c */ .b > & { c: d; }
@nest .a &  ,
 /* c */
   .b > & { c: d; }
@nest /* c */ .a & { c: d; }
@nest .a & /* c */ { c: d; }
@nest .a & , .b{ c: d; }
@nest & > :not(/* c */.a) { c: d; }
";

#[test]
fn a_comment_keeps_the_nest_selector_as_written() {
    for name in ["input.css", "input.scss", "input.less"] {
        assert_matches_prettier(name, NEST);
    }
}
