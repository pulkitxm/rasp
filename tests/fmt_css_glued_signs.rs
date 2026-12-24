#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const CSS: &str = "a {
  background: url(a.png)-10px 0;
  margin: var(--size)-10px;
  aspect-ratio: 16./ 9;
}
";

const SCSS: &str = r#"a {
  margin: abs($size)-50%;
  margin: ($size)-50%;
  margin: abs($size)-abs($gap);
  margin: "a"-50%;
  margin: (abs($size)-50%) auto;
  margin: 2-50%*$size;
  margin: abs($size)-50%*2px;
  margin: abs($size)--$gap;
  margin: ($size)--2 "a"--$gap;
  margin: $size-"a";
}
"#;

const LESS: &str = r#"a {
  margin: (@size)-50%;
  margin: abs(@size)-abs(@gap);
  margin: @sizes[@large]-50%;
  margin: percentage(0.5)-5% auto;
  margin: abs(@size)-1px;
  margin: abs(@size)-@gap;
  margin: 50%-abs(@size);
  margin: (@size)-50%*2;
  background: url("a.png")-10px 0;
  margin: @size-@gap;
  margin: @size--@gap;
}
"#;

#[test]
fn glued_signs_stay_glued_in_css() {
    assert_matches_prettier("input.css", CSS);
}

#[test]
fn glued_signs_stay_glued_in_scss() {
    assert_matches_prettier("input.scss", SCSS);
}

#[test]
fn glued_signs_stay_glued_in_less() {
    assert_matches_prettier("input.less", LESS);
}
