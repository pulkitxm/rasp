#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

#[test]
fn a_script_with_a_capital_extension_is_read() {
    for name in ["a.JS", "A.Js", "a.MJS", "a.JSX"] {
        assert_matches_prettier(name, "let  a = { b:1 }\n");
    }
    for name in ["a.TS", "a.D.TS", "a.MTS", "a.TSX"] {
        assert_matches_prettier(name, "declare  let a : { b:number }\n");
    }
}
