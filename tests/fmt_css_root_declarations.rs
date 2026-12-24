#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SOURCE: &str = "/* theme */
color-scheme:light;
--color-base-100: oklch(98% 0 0);
--size:  1px;


.a{color:red}
a:hover { color : blue }
@media print {
  a { b: c }
}
filter: alpha(opacity=50);
margin: 0 auto
";

#[test]
fn declarations_outside_a_rule_are_formatted() {
    for name in ["input.css", "input.scss", "input.less"] {
        assert_matches_prettier(name, SOURCE);
    }
}
