#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SOURCE: &str = r#"a {
  background: #ffffff url(/images/a-folder-with-a-long-name/another-folder/sprites.png) no-repeat -21px 1px;
  background: #ffffff url(/images/a-folder-with-a-long-name/another-folder/sprites.png) no-repeat -21px -1px;
  background: #ffffff url(/images/a-folder-with-a-long-name/another-folder/sprites.png) no-repeat 0 -1px;
  background: #ffffff url(/images/a-folder-with-a-long-name/another-folder/sprites.png) no-repeat 121px 1px;
  background: url("/images/a-folder-with-a-long-name/another-folder/sprites.png") no-repeat scroll -108px -1976px;
  background: url("/images/a-folder-with-a-long-name/another-folder/sprites.png") repeat-x scroll -5% -.5em;
  transition:
    background-color 200ms cubic-bezier(0.25, 0.46, 0.45, 0.94) -221.5ms ease-in-out,
    color 1s;
  mask:
    radial-gradient(2rem at 2rem 2rem, #0000 99%, #000000000000000000000000000000000000) -1rem -1rem;
  grid-area: first-name-of-a-line second-name-of-a-line third-name-of-a-line -1 -2 -3;
  margin: -1px -2px -3px -4px;
}
"#;

#[test]
fn negative_numbers_stay_beside_the_value_before_them() {
    assert_matches_prettier("input.css", SOURCE);
}
