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
        ("f(a < b, (x) => ", ")"),
        ("f(() => a < b, ", ")"),
        ("f(a < b, x | y, ", ")"),
        ("f(a < b, x, () => {}, ", ")"),
        ("f(a < b, [", "])"),
        ("f(a < b, { x, y: ", " })"),
        ("f(a < b, x & (", "))"),
        ("function* g() { yield a < b, ", "; }"),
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
        format!("f(i < items.length - 1, {long} > {other})"),
        format!("f(i < size(), {long} > {other})"),
        format!("f(a < b, size(), {long} > {other})"),
        format!("x = [a < b, size(), {long} > {other}]"),
        format!("f(a < b, {long}() > {other})"),
        format!("f(a < b, x as T, {long} > {other})"),
        format!("f(a < b, {long} > <T>{other})"),
        format!("f(a < b, {long} >> {other})"),
        format!("f(a < b, ...c, {long} > {other})"),
    ] {
        assert_matches_prettier("list.ts", &source);
    }
    assert_matches_prettier("list.js", &format!("f(a < b, {long} > {other})"));
}

#[test]
fn a_comparison_in_front_of_a_greater_than_sign_and_a_parenthesis_keeps_its_parentheses() {
    for (source, expected) in [
        ("f((a < b), c > (d || e));", "f((a < b), c > (d || e));"),
        ("new F((a < b), c > (d, e));", "new F((a < b), c > (d, e));"),
        (
            "x = [(a < b), c > (d ? 1 : 2)];",
            "x = [(a < b), c > (d ? 1 : 2)];",
        ),
        (
            "if ((a < b), c > (d || e)) f();",
            "if (((a < b), c > (d || e))) f();",
        ),
        ("f((a < b), c > `d`);", "f((a < b), c > `d`);"),
        ("f((a < b), c > /d/);", "f((a < b), c > /d/);"),
        ("f((a < b), c > (d || e).g);", "f((a < b), c > (d || e).g);"),
        ("f((a < b), c.d > (e || g));", "f((a < b), c.d > (e || g));"),
        (
            "f((a < b), { c }, d > (e || g));",
            "f((a < b), { c }, d > (e || g));",
        ),
        (
            "f((a < b), c > (d || e) && g);",
            "f((a < b), c > (d || e) && g);",
        ),
        (
            "f(x && (a < b), c > (d || e));",
            "f(x && (a < b), c > (d || e));",
        ),
        (
            "f((a < b), (x) => c > (d || e));",
            "f((a < b), (x) => c > (d || e));",
        ),
        (
            "f((a < b), (c < d), e > (g || h));",
            "f((a < b), (c < d), e > (g || h));",
        ),
        (
            "f((a < b), (c < d), e >> (g || h));",
            "f((a < b), c < d, e >> (g || h));",
        ),
        (
            "x = (a < b) < c >> (d || e);",
            "x = (a < b) < c >> (d || e);",
        ),
        ("f((a < b), [c > (d || e)]);", "f((a < b), [c > (d || e)]);"),
        (
            "f((a < b), [c(), d > (e || g)]);",
            "f((a < b), [c(), d > (e || g)]);",
        ),
        (
            "f((a < b), { c: d > (e || g) });",
            "f((a < b), { c: d > (e || g) });",
        ),
        (
            "f((a < b), c | (d > (e || g)));",
            "f((a < b), c | (d > (e || g)));",
        ),
        (
            "f((a < b), !(c > (d || e)));",
            "f((a < b), !(c > (d || e)));",
        ),
        (
            "f((a < b), [c < d], e > (g || h));",
            "f((a < b), [c < d], e > (g || h));",
        ),
        (
            "import((a < b), c > (d || e));",
            "import((a < b), c > (d || e));",
        ),
        (
            "f((a < b), a<b>, d > (e || g));",
            "f((a < b), a<b>, d > (e || g));",
        ),
        (
            "x = [(a < b), c | d, e > (g || h)];",
            "x = [(a < b), c | d, e > (g || h)];",
        ),
        (
            "f((a < b), c > (d || e).g++);",
            "f((a < b), c > (d || e).g++);",
        ),
        (
            "f((a < b), c > (d as any)++);",
            "f((a < b), c > (d as any)++);",
        ),
        (
            "f((a < typeof this.b), c > (d || e));",
            "f((a < typeof this.b), c > (d || e));",
        ),
        (
            "for (x = (a < b), c > (d || e); ;) {}",
            "for (x = (a < b), c > (d || e); ;) {}",
        ),
    ] {
        for name in ["list.ts", "list.tsx"] {
            let formatted = format(name, source);
            assert_eq!(formatted, format!("{expected}\n"));
            assert_eq!(format(name, &formatted), formatted);
        }
    }
}

#[test]
fn a_comparison_in_a_list_without_type_arguments_loses_its_parentheses() {
    for source in [
        "f((a < b), c > d);",
        "f((a < b), c >= (d || e));",
        "f((a < b), c() > (d || e));",
        "f((a < b.length - 1), c > (d || e));",
        "f((a < b), c(), d > (e || g));",
        "f((a < b) && c, d > (e || g));",
        "f((a < b), c >> (d || e));",
        "f((a < b), ...c, d > (e || g));",
        "f((a++ < b), c > (d || e));",
        "f(c > (d || e), (a < b));",
        "f((a < b));",
        "f((a < b[i + 1]), c > (d || e));",
        "f((a < `${b + 1}`), c > (d || e));",
        "f([a < b], c > (d || e));",
        "f({ a: a < b, c: c > (d || e) });",
        "x = [(a < b), c(), d > (e || g)];",
    ] {
        assert_matches_prettier("list.ts", source);
    }
    assert_matches_prettier("list.js", "f((a < b), c > (d || e));");
}

#[test]
fn a_shift_behind_two_less_than_signs_ends_no_line() {
    let other = "d".repeat(80);
    let formatted = format("chain.ts", &format!("x = a < b < c >> {other};"));
    assert!(formatted.contains(&format!("c >> {other};")), "{formatted}");
    assert_eq!(format("chain.ts", &formatted), formatted);
}

#[test]
fn a_comparison_behind_yield_keeps_its_parentheses() {
    let formatted = format(
        "yield.ts",
        "function* g() { f(yield (a < b), c > (d || e)); }",
    );
    assert_eq!(
        formatted,
        "function* g() {\n  f(yield (a < b), c > (d || e));\n}\n"
    );
    assert_eq!(format("yield.ts", &formatted), formatted);
}

#[test]
fn a_long_chain_between_two_comparisons_does_not_overflow_the_stack() {
    let chain = vec!["x"; 200_000].join(" | ");
    let formatted = format("chain.ts", &format!("f(a < b, {chain}, c > d);"));
    assert!(formatted.ends_with("  c > d,\n);\n"));
}

#[test]
fn a_comment_that_ends_the_line_behind_a_greater_than_sign_keeps_the_parentheses() {
    for (source, expected) in [
        (
            include_str!("fixtures/fuzz/comments-before-a-greater-than-sign-in-a-sequence.ts"),
            "/**/ ((Omit < ImageAttributes),\n  \"\" > //\n    //\n    {});\n",
        ),
        (
            "f((a < b), c > // x\n d);\n",
            "f(\n  (a < b),\n  c > // x\n    d,\n);\n",
        ),
        (
            "f(a < b, c\n/* x */// y\n > d);\n",
            "f(\n  (a < b),\n  c >\n    /* x */ // y\n    d,\n);\n",
        ),
        (
            "f(a < b, c // x\n > d);\n",
            "f(\n  a < b,\n  c > d, // x\n);\n",
        ),
        (
            "f(a < b, c > // x\n -d);\n",
            "f(\n  a < b,\n  c > // x\n    -d,\n);\n",
        ),
    ] {
        assert_eq!(format("list.ts", source), expected);
        assert_eq!(format("list.ts", expected), expected);
    }
}
