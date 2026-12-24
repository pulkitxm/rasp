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
type E = (/* a */
 /* b */
 A | B) & X;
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
type J = (// c
 /* d */ A | B) & X;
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
