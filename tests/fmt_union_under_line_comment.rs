#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SOURCE: &str = "type A = //
  /**/ D | E;
type B = //
  /* c */ Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa | Bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb;
type C =
  // é
  /* c */ Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa | Bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb;
type D = // c
  /* d */ /* e */ Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa | Bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb;
type E = // c
  /* d */ { a: string } | null;
type F = // c
  /* d */ | A | B;
type G = // c
  /* d */ (A | B);
type H = // c
  /* d */
  A | B;
type I = // c
  /* d */ | A;
type J = // c
  /* d */ (A | B) | C;
type K = // c
  /* d */ A & B;
type L = // c
  /* d */ (A | B)[];
type M = A | (
  // c
  /* d */ B | C);
type P = A | ( // c
  /* d */ B | C);
type Q = A | (// c
  /* d */ B | C) | D;
type N = A & ( // c
  /* d */ B | C);
type O = A & (
  // c
  /* d */ B | C);
";

#[test]
fn a_block_comment_under_a_line_comment_leads_the_first_member() {
    assert_matches_prettier("input.ts", SOURCE);
}

#[test]
fn it_does_with_windows_line_endings() {
    let endings = SOURCE.trim_end().replace('\n', "\r\n");
    assert_matches_prettier("input.ts", &endings);
}
