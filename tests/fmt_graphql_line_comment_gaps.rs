#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SOURCE: &str = "type A {
  a: Int # one

  b: Int # two
  # three

  c: Int

  # four
  d: Int

  e: Int
}

enum B {
  C # one

  D
}

query {
  a # one

  b(x: 1 # two

    y: 2)
  c(x: 1, # three

    y: [1, # four

      2])
}
type D {
  a: Int
} # five

type E {
  a: Int
}
";

#[test]
fn a_comment_at_the_end_of_a_line_takes_the_empty_line_below_it() {
    assert_matches_prettier("a.graphql", SOURCE);
}
