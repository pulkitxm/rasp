#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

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
