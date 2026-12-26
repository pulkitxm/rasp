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
fn comments_before_a_later_member_print_above_its_bar() {
    assert_matches_prettier(
        "input.ts",
        "type T = X | (// c\n /* d */ A | B);\ntype U = X | (\n /*\n  * d\n  */ A | B);\ntype V = X |\n /*\n  * d\n  */ A;\n",
    );
}

#[test]
fn a_comment_of_several_lines_behind_the_last_member_breaks_the_union() {
    assert_formats_to(
        "input.ts",
        "type T = ((A | B) /* c\n d */)[];\n",
        "type T = (\n  | A\n  | B /* c\n d */\n)[];\n",
    );
}

#[test]
fn a_comment_in_the_parentheses_of_a_later_member_stays_there() {
    for source in [
        "type T = Q |\n/* k */ (/* j */ B | C);\n",
        "type T = Q | // k\n/* i */ (/* j */ B | C);\n",
        "type T = [(A | B) /* c */ ?];\n",
    ] {
        assert_matches_prettier("input.ts", source);
    }
}
