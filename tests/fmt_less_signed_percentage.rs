#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::{assert_matches_prettier, format_stdin};
use std::path::Path;

const SOURCE: &str = "a { m: (2+10%); n: (2px+10%); o: (@a+10%); p: (2-10%); }
.b { m: ((1+2%)*3); n: (2+10%) !important; o: f((2+10%), 1); p: (@a+10%) solid; }
@c: (2+10%);
.e { m: (~\"a\"+10%); n: (@a[@b]+10%); }
.d(@e: (50%-10%)) { width: @e }
a { m: (2 + 10%); n: 2+10%; o: (10%+2); p: (+10%); q: (2+ 10%); r: (2*10%); }
";

#[test]
fn a_percentage_glued_behind_a_sign_is_formatted() {
    assert_matches_prettier("a.less", SOURCE);
}

#[test]
fn windows_line_endings_and_a_mark_are_kept() {
    assert_matches_prettier("a.less", "a {\r\n  m: (2+10%);\r\n}\r\n");
    assert_matches_prettier("a.less", "\u{feff}a {\r\n  m: (2+10%)\r\n}");
}

#[test]
fn an_exponent_is_no_signed_percentage() {
    let rasp = Path::new(env!("CARGO_BIN_EXE_rasp"));
    let output = format_stdin(rasp, &["fmt"], "a.less", "a { m: (1e+10%+3%); }\n");
    assert!(!output.status.success());
}
