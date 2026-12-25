#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

fn format(name: &str, source: &str) -> String {
    let rasp = std::path::Path::new(env!("CARGO_BIN_EXE_rasp"));
    let output = prettier::format_stdin(rasp, &["fmt"], name, source);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{source}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn a_greater_than_sign_that_could_end_type_arguments_ends_no_line() {
    let formatted = format(
        "found.ts",
        include_str!("fixtures/fuzz/greater-than-sign-before-an-object-in-a-sequence.ts"),
    );
    assert_eq!(
        formatted,
        "/**/ (Omit < ImageAttributes,\n  \"\" > {\n      dark,\n    });\n"
    );
    assert_eq!(format("found.ts", &formatted), formatted);
    let long = "c".repeat(40);
    let other = "d".repeat(40);
    for (before, after) in [
        ("f(a < b, ", ")"),
        ("f(a.b < c, d, ", ")"),
        ("f(x && a < b, ", ")"),
        ("f(a < b, ", " && e)"),
        ("new F(a < b, ", ")"),
        ("x = [a < b, ", "]"),
        ("x = (a < b, ", ")"),
    ] {
        let formatted = format("list.ts", &format!("{before}{long} > {other}{after}"));
        assert!(
            formatted.contains(&format!("{long} > {other}")),
            "{formatted}"
        );
        assert_eq!(format("list.ts", &formatted), formatted);
    }
}

#[test]
fn a_greater_than_sign_that_ends_no_type_arguments_ends_its_line() {
    let long = "c".repeat(40);
    let other = "d".repeat(40);
    for source in [
        format!("f(a, {long} > {other})"),
        format!("f(a < b, e > g, {long} > {other})"),
        format!("f({long} > {other}, a < b)"),
        format!("f(a < b, {long} >= {other})"),
        format!("f(a < b, {long} > -{other})"),
        format!("f((a < b), g({long} > {other}))"),
        format!("x = {long} > {other}"),
    ] {
        assert_matches_prettier("list.ts", &source);
    }
    assert_matches_prettier("list.js", &format!("f(a < b, {long} > {other})"));
}
