#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SOURCE: &str = "
.a { &:extend(.b); }
.a { &:extend(.b all); }
.a { &:extend(.b, .c); }
.a { &:extend(.b all, .c:hover all, .d .e); color: red }
.a {
  &:extend(.the-first-class-of-a-long-selector .the-second-class-of-a-long-selector .the-third-class all);
}
.a { .b { &:extend(.c, .d all); } }
";

#[test]
fn several_selectors_of_an_extend_take_one_line_each() {
    assert_matches_prettier("a.less", SOURCE);
}
