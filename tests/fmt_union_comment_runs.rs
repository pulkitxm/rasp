#![cfg(feature = "js")]

#[path = "support/prettier_options.rs"]
mod prettier_options;

use prettier_options::{assert_formats_to, assert_matches_prettier};

const SOURCE: &str = "type A = // c
 /* d
 e */ A | B;
type B = (// c
 /* d
 e */ A | B)[];
type C = X & (// c
 /*
  * d
  */ A | B);
type D = X & (/* a */
 /* b */
 A | B);
type F = X | (/* a */
 /* b */
 A | B);
type G = (/* a */
 /* b */
 A | B) | X;
type H = // c
 /* d
 e */ /* f */ A | B;
type I = X & (// c
 /* d */ A | B);
type K = X & (
 /*
  * d
  */ A | B);
type L = X & (/*
  * d
  */ A | B);
type M = X & (/* a */
 /*
  * d
  */ A | B);
type O = X & (
 /** @see
  * d
  */ /* e */ A | B);
";

#[test]
fn a_run_of_comments_before_a_union_stays_together() {
    assert_matches_prettier("input.ts", SOURCE);
}

#[test]
fn a_block_comment_in_the_parentheses_of_a_later_member_stays_there() {
    assert_formats_to(
        "input.ts",
        "type T = X | (// c\n /* d */ A | B);\n",
        "type T =\n  | X // c\n  | (/* d */ A | B);\n",
    );
}

#[test]
fn a_comment_of_several_lines_stays_behind_the_bar_of_a_later_member() {
    assert_formats_to(
        "input.ts",
        "type T = X | (\n /*\n  * d\n  */ A | B);\n",
        "type T =\n  | X\n  | /*\n     * d\n     */ (A | B);\n",
    );
    assert_formats_to(
        "input.ts",
        "type T = X |\n /*\n  * d\n  */ A;\n",
        "type T =\n  | X\n  | /*\n     * d\n     */ A;\n",
    );
}
