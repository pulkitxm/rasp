#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SOURCE: &str = "jobs:
  a:
    run: | # ignore[template-injection] values resolve only from fixed matrices and steps
      x
    plain: > # ignore[template-injection] values resolve only from fixed matrices and steps
      y
    strip: |- # ignore[template-injection] values resolve only from fixed matrices and steps
      z
    tagged: !!str | # ignore[template-injection] values resolve only from fixed matrices and steps
      z
    short: | # why
      w
  steps:
    - run: | # ignore[template-injection] values resolve only from fixed matrices and steps
        x
    - | # ignore[template-injection] values resolve only from fixed matrices and steps
      y
";

#[test]
fn a_long_comment_after_a_block_marker_moves_the_block() {
    assert_matches_prettier("input.yaml", SOURCE);
}
