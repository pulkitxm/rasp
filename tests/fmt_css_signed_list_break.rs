#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const CSS: &str = ".a {
	transition-property: color, background-color, border-color, text-decoration-color, fill, stroke, opacity, box-shadow, transform, filter;
	transition-property: color, -webkit-filter;
	font-family: -apple-system, sans-serif;
	font-family: system-ui, -apple-system;
	will-change: color, -moz-x, border-color;
	margin: 0 -1px;
	transition-property: color, --custom;
}
";

const SCSS: &str = ".a {
	p1: a, -1px;
	p2: a,-webkit-x;
	p3: a , -webkit-x;
	p4: a, -$var;
	p5: a, -#{$x};
	p6: a, -webkit-x b;
	p7: -webkit-x, a;
	p8: a, -webkit-x(1);
	p9: a, '-x';
	p10: a, b -c;
	p11: a, - b;
	p12: a, -.5px;
	--p13: a, -webkit-x;
	p14: a, -_x;
}
$v: a, -webkit-x;
@include m(a, -webkit-x);
";

#[test]
fn signed_items_past_the_first_break_css_lists() {
    assert_matches_prettier("lists.css", CSS);
}

#[test]
fn signed_items_past_the_first_break_scss_lists() {
    assert_matches_prettier("lists.scss", SCSS);
}
