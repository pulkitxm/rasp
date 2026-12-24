#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const FUZZ_FIND: &str = include_str!("fixtures/fuzz/comment-in-at-root-selector.scss");

const AT_ROOT: &str = "@at-root .a /**/ .b{c:d}
@at-root .a // b
.c{d:e}
@at-root /* a */ .b /* c */ .d /* e */ {f:g}
@at-root a:not(/**/.b){c:d}
@at-root [a=b/**/]{c:d}
@at-root .a /**/ .b // c
{d:e}
@at-root .a/* b
 c */.d{e:f}
@at-root #{a}/**/#{b}/**/.c{d:e}
a{@at-root #{&}/**/.b{c:d}}
@at-root .a /* x */, .b{c:d}
@at-root .a,/* x */.b>.c{d:e}
@at-root .a // x
, .b{c:d}
@at-root .a>.b/* x */+.c,.d>.e{f:g}
";

const NEST: &str = "@nest .a /**/ .b{c:d}
a{@nest & > /* b */ .c{d:e}}
@nest .a /* b */, .c>.d{e:f}
@supports selector(.a /**/ .b){c{d:e}}
@supports selector(.a /* b */, .c>.d){e{f:g}}
";

const CUSTOM_SELECTOR: &str = "@custom-selector :--a .b /**/ .c;\n";

#[test]
fn a_comment_in_an_at_root_selector_stays_in_place() {
    assert_matches_prettier("found.scss", FUZZ_FIND);
    assert_matches_prettier("rules.scss", AT_ROOT);
    assert_matches_prettier("crlf.scss", &AT_ROOT.replace('\n', "\r\n"));
}

#[test]
fn a_comment_in_a_nest_or_supports_selector_stays_in_place() {
    for name in ["rules.css", "rules.scss", "rules.less"] {
        assert_matches_prettier(name, NEST);
    }
}

#[test]
fn a_comment_in_a_custom_selector_stays_in_place() {
    assert_matches_prettier("rules.scss", CUSTOM_SELECTOR);
}
