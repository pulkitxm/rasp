#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const RANGES: &str = "@media (width>=1px) {
  a {
    color: red;
  }
}
@media (width >=1px) and (width<= 2px), (1px<width<=2px), (width  >  1px) {
  a {
    color: red;
  }
}
@media (width /* a */ >= /* b */ 1px) {
  a {
    color: red;
  }
}
";

#[test]
fn a_media_range_keeps_the_spaces_around_its_comparison() {
    assert_matches_prettier("ranges.css", RANGES);
    assert_matches_prettier("ranges.scss", RANGES);
    assert_matches_prettier("ranges.less", RANGES);
}

#[test]
fn a_comment_before_a_glued_and_stays() {
    for name in ["a.css", "a.scss", "a.less"] {
        for source in [
            "@media screen\n /* c */\n and(min-width:1px) { a { b: c } }\n",
            "@media screen /* c */ and(min-width:1px) { a { b: c } }\n",
            "@media only screen\n /* c */ and(min-width:1px) and (max-width:2px) { a { b: c } }\n",
        ] {
            assert_matches_prettier(name, source);
        }
    }
}
