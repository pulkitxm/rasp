#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SOURCE: &str = "
::view-transition-old(the-navigation-of-the-administration),::view-transition-new(the-navigation) { a: b }
.a::view-transition-group(the-navigation-of-the-administration-with-a-name-that-is-long) { a: b }
::slotted(.a) { a: b }
.a::part( tab active ) { a: b }
::slotted(.the-first-class-of-the-slotted-element.the-second-class-of-the-slotted-element) { a: b }
";

#[test]
fn a_long_argument_of_a_pseudo_element_takes_its_own_line() {
    for name in ["a.css", "a.scss", "a.less"] {
        assert_matches_prettier(name, SOURCE);
    }
}
