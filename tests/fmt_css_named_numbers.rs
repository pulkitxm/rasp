#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SOURCE: &str = "\
a {
  filter: alpha(opacity=20.0);
  filter: alpha(opacity=.50, style=01.0);
  filter: alpha(opacity = 1.0);
  b: f(a=1.50PX) f(a=#FFF) f(a=1E3) f(a=-.50) f(a= 1.0) f(.50=a);
  c: f(a=1.0%) f(a=u(1.0)) f(a=b=1.0);
}
";

#[test]
fn a_number_behind_a_name_and_an_equals_sign_stays_as_written() {
    for name in ["a.css", "a.scss", "a.less"] {
        assert_matches_prettier(name, SOURCE);
    }
}
