#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SOURCE: &str = ".ui {
  font-family: Arial, Helvetica, sans-serif /*{font}*/;
  transition: opacity 1s, color 2s /* both */;
  margin: 1px 2px /* sides */;
  color: red /* plain */;
  background: url(a.png) no-repeat, linear-gradient(red, blue) /* two */ ;
}
";

#[test]
fn a_comment_behind_a_list_breaks_it() {
    for name in ["a.css", "a.scss", "a.less"] {
        assert_matches_prettier(name, SOURCE);
    }
}
