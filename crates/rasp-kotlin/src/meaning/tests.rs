use std::time::Duration;

use super::difference;
use crate::budget::{Budget, Limit, Limits};
use crate::parser::parse;

const CODE: &str = "change what the code in this file does";
const TEXT: &str = "change the text of a comment in this file";
const MOVED: &str = "move a comment of this file to other code";
const SUPPRESSES: &str = "change what this file suppresses";
const IMPORT: &str = "remove an import this file uses";

fn change(before: &str, after: &str) -> Option<&'static str> {
    let (first, second) = (parse(before, false), parse(after, false));
    assert!(!first.has_errors(), "not valid: {before}");
    assert!(!second.has_errors(), "not valid: {after}");
    difference(&first, &second, &mut Budget::default())
        .unwrap()
        .map(|change| change.what)
}

fn refused(reason: &str, pairs: &[(&str, &str)]) {
    for (before, after) in pairs {
        assert_eq!(change(before, before), None, "{before}");
        assert_eq!(
            change(before, after),
            Some(reason),
            "{before}\n----\n{after}"
        );
    }
}

fn accepted(pairs: &[(&str, &str)]) {
    for (before, after) in pairs {
        assert_eq!(change(before, after), None, "{before}\n----\n{after}");
    }
}

fn in_function(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    let wrap = |code: &str| format!("fun f() {{\n{code}\n}}\n");
    pairs
        .iter()
        .map(|(before, after)| (wrap(before), wrap(after)))
        .collect()
}

fn refused_in_function(reason: &str, pairs: &[(&str, &str)]) {
    let pairs = in_function(pairs);
    let pairs: Vec<(&str, &str)> = pairs.iter().map(|(a, b)| (&**a, &**b)).collect();
    refused(reason, &pairs);
}

fn accepted_in_function(pairs: &[(&str, &str)]) {
    let pairs = in_function(pairs);
    let pairs: Vec<(&str, &str)> = pairs.iter().map(|(a, b)| (&**a, &**b)).collect();
    accepted(&pairs);
}

#[test]
fn a_comment_stays_with_its_code() {
    refused(
        MOVED,
        &[
            (
                "val a /* x */ : Int /* y */ = 1\n",
                "val a: Int /* y */ = /* x */ 1\n",
            ),
            ("val a /* x */ by b\n", "val a by b /* x */\n"),
            (
                "// a\nval a = 1\n\n// b\nval b = 2\n",
                "// b\nval a = 1\n\n// a\nval b = 2\n",
            ),
            ("val a = 1 // x\nval b = 2\n", "val a = 1\nval b = 2 // x\n"),
            (
                "fun a() {\n    b() // x\n}\n\nfun c() {}\n",
                "fun a() {\n    b()\n}\n\n// x\nfun c() {}\n",
            ),
            (
                "class A {\n    val a = 1\n    // x\n}\n\nclass B\n",
                "class A {\n    val a = 1\n}\n// x\n\nclass B\n",
            ),
            (
                "@A // a\n@B // b\nfun f() = 1\n",
                "@B // a\n@A // b\nfun f() = 1\n",
            ),
            (
                "final /* f */ private /* p */ val a = 1\n",
                "private /* f */ final /* p */ val a = 1\n",
            ),
            (
                "import a.B // x\nimport a.C\n",
                "import a.B\nimport a.C // x\n",
            ),
            (
                "/** x */\nval a = 1\nval b = 2\n",
                "val a = 1\n\n/** x */\nval b = 2\n",
            ),
            ("val a = 1 /* a */ /* b */\n", "val a = 1 /* b */ /* a */\n"),
        ],
    );
    refused_in_function(
        MOVED,
        &[
            ("    g(a /* x */, b)", "    g(a, b /* x */)"),
            ("    g(a, /* x */ b)", "    g(a, b) /* x */"),
            ("    a { b() /* x */ }", "    a { b() } /* x */"),
            (
                "    when (a) {\n        1 -> b // x\n        2 -> c\n    }",
                "    when (a) {\n        1 -> b\n        2 -> c // x\n    }",
            ),
        ],
    );
}

#[test]
fn a_comment_stays_in_its_braces_and_on_its_side_of_an_operator() {
    refused_in_function(
        MOVED,
        &[
            (
                "    if (a) {\n        b() // x\n    }\n    c()",
                "    if (a) {\n        b()\n    } // x\n    c()",
            ),
            (
                "    if (a) {\n        b()\n        // x\n    }\n    c()",
                "    if (a) {\n        b()\n    }\n    // x\n    c()",
            ),
            (
                "    if (a) {\n        b()\n    } else {\n        c()\n        // x\n    }\n    d()",
                "    if (a) {\n        b()\n    } else {\n        c()\n    }\n    // x\n    d()",
            ),
            (
                "    for (a in b) {\n        c()\n        // x\n    }\n    d()",
                "    for (a in b) {\n        c()\n    }\n    // x\n    d()",
            ),
            (
                "    while (a) {\n        c()\n    }\n    // x\n    d()",
                "    while (a) {\n        c()\n        // x\n    }\n    d()",
            ),
            (
                "    do {\n        c() /* x */\n    } while (a)",
                "    do {\n        c()\n    } /* x */ while (a)",
            ),
            (
                "    when (a) {\n        1 -> {\n            b()\n            // x\n        }\n        2 -> c\n    }",
                "    when (a) {\n        1 -> {\n            b()\n        }\n        // x\n        2 -> c\n    }",
            ),
            ("    val x = a /* c */ + b", "    val x = a + /* c */ b"),
            ("    a /* c */.b()", "    a./* c */b()"),
            ("    a /* c */?.b()", "    a?./* c */b()"),
            ("    a /* c */ = b", "    a = /* c */ b"),
            ("    val x: /* c */ A = b", "    val x /* c */: A = b"),
        ],
    );
    refused(
        MOVED,
        &[
            (
                "fun f() {\n    return a\n    // x\n}\n\nfun g() {}\n",
                "fun f() {\n    return a\n}\n\n// x\nfun g() {}\n",
            ),
            ("fun f() /* c */ = a\n", "fun f() = /* c */ a\n"),
        ],
    );
    accepted_in_function(&[
        (
            "    if (a) b() // x\n    c()",
            "    if (a) {\n        b() // x\n    }\n    c()",
        ),
        (
            "    if (a) {\n        b() // x\n    } else c()",
            "    if (a) {\n        b() // x\n    } else {\n        c()\n    }",
        ),
        (
            "    val x = a /* c */ &&\n        b",
            "    val x = a /* c */\n        && b",
        ),
        (
            "    val x = a && /* c */\n        b",
            "    val x = a /* c */\n        && b",
        ),
    ]);
    accepted(&[(
        "fun f() {\n    if (a) {\n        fun g(): Int {\n            // x\n            return 1\n        }\n    }\n}\n",
        "fun f() {\n    if (a) {\n        fun g(): Int =\n            // x\n            1\n    }\n}\n",
    )]);
}

#[test]
fn a_comment_is_not_lost_with_the_code_around_it() {
    refused(
        TEXT,
        &[
            (
                "fun f(): Int {\n    return /* x */ 1\n}\n",
                "fun f(): Int = 1\n",
            ),
            ("val a = b( /* x */ ) { c }\n", "val a = b { c }\n"),
            ("/** x */\nval a = 1\n", "/* x */\nval a = 1\n"),
            ("// a b\nval a = 1\n", "// ab\nval a = 1\n"),
            ("/* * x */\nval a = 1\n", "/* x */\nval a = 1\n"),
        ],
    );
}

#[test]
fn a_comment_may_pass_punctuation() {
    accepted(&[
        ("val a // x\n    : Int = 1\n", "val a: Int = // x\n    1\n"),
        (
            "val a // x\n    : A</* y */ B>\n",
            "val a: A</* y */ B> // x\n",
        ),
        ("val a // x\n    = 1\n", "val a = // x\n    1\n"),
        (
            "class A // x\n{\n    val a = 1\n}\n",
            "class A { // x\n    val a = 1\n}\n",
        ),
        ("fun f() // x\n    = 1\n", "fun f() =\n    // x\n    1\n"),
        (
            "fun f(\n    a: Int // x\n) = a\n",
            "fun f(\n    a: Int, // x\n) = a\n",
        ),
        (
            "fun f(\n    a: Int // x\n    , b: Int\n) = a\n",
            "fun f(\n    a: Int, // x\n    b: Int\n) = a\n",
        ),
        ("@A\n// x\nclass B\n", "// x\n@A\nclass B\n"),
        (
            "import a.C // c\nimport a.B // b\n",
            "import a.B // b\nimport a.C // c\n",
        ),
        ("/** x*/\nval a = 1\n", "/**\n * x\n */\nval a = 1\n"),
        ("//x\nval a = 1\n", "// x\nval a = 1\n"),
        (
            "fun f(): Int {\n    // x\n    return 1\n}\n",
            "fun f(): Int =\n    // x\n    1\n",
        ),
    ]);
    accepted_in_function(&[
        (
            "    val a = b // x\n        && c",
            "    val a = b && // x\n        c",
        ),
        ("    a. // x\n        b()", "    a // x\n        .b()"),
        (
            "    if (a) // x\n        b()",
            "    if (a) { // x\n        b()\n    }",
        ),
    ]);
}

#[test]
fn a_suppression_stays_with_its_code() {
    let rule = "@Suppress(\"ktlint:standard:op-spacing\")";
    let moved = format!("fun a() = 1\n\n{rule}\nfun b() = 1\n");
    let kept = format!("{rule}\nfun a() = 1\n\nfun b() = 1\n");
    let both = format!("{rule}\nfun a() = 1\n\n{rule}\nfun b() = 1\n");
    let file = format!(
        "{}\n\nfun a() = 1\n\nfun b() = 1\n",
        rule.replace('@', "@file:")
    );
    let line = "fun a() = 1 // ktlint-disable op-spacing\n\nfun b() = 1\n";
    let lines =
        "fun a() = 1 // ktlint-disable op-spacing\n\nfun b() = 1 // ktlint-disable op-spacing\n";
    let other = line.replace("op-spacing", "paren-spacing");
    let top = format!(
        "/* ktlint-disable op-spacing */\n{}",
        "fun a() = 1\n\nfun b() = 1\n"
    );
    let unnamed = kept.replacen("= 1", "= 1 // ktlint-disable", 1);
    let everything = kept.replace("ktlint:standard:op-spacing", "ktlint");
    refused(
        SUPPRESSES,
        &[
            (line, &moved),
            (line, "fun a() = 1\n\nfun b() = 1\n"),
            (
                line,
                "fun a() = 1\n\nfun b() = 1 // ktlint-disable op-spacing\n",
            ),
            (line, &both),
            (lines, &kept),
            (lines, &moved),
            (&other, &kept),
            (&kept, &moved),
            (&both, &kept),
            (&kept, &both),
            (&kept, &file),
            (&file, &kept),
            (&top, &kept),
            ("fun a() = 1\n\nfun b() = 1\n", &kept),
            (&kept, &everything),
        ],
    );
    accepted(&[
        (line, &kept),
        (lines, &both),
        (lines, &file),
        (&top, &file),
        (&unnamed, &everything),
        (
            "@A\n/* ktlint-disable op-spacing */ // x\nfun a() = 1\n",
            "@file:Suppress(\"ktlint:standard:op-spacing\")\n\n// x\n@A\nfun a() = 1\n",
        ),
    ]);
}

#[test]
fn a_directive_may_become_an_annotation_around_its_line() {
    let rule = "@Suppress(\"ktlint:standard:op-spacing\")";
    let block = "class A {\n    /* ktlint-disable op-spacing */\n    val a = 1\n    val b = 2\n    /* ktlint-enable op-spacing */\n    val c = 3\n}\n";
    let plain = "class A {\n    val a = 1\n    val b = 2\n    val c = 3\n}\n";
    let on = |code: &str| plain.replace(code, &format!("{rule}\n    {code}"));
    refused(SUPPRESSES, &[(block, &on("val a")), (block, &on("val c"))]);
    accepted(&[(block, &format!("{rule}\n{plain}"))]);
    let line = "    a(\n        b, // ktlint-disable op-spacing\n        c,\n    )";
    let around = format!("    {rule}\n    a(\n        b,\n        c,\n    )");
    let next = format!("    a(\n        b,\n        {rule}\n        c,\n    )");
    refused_in_function(SUPPRESSES, &[(line, &next)]);
    accepted_in_function(&[(line, &around)]);
}

#[test]
fn a_directive_for_part_of_a_file_does_not_silence_the_whole_file() {
    let code = "import b.B\nimport a.A\n\nval x = 1\n\nfun f() {\n    g()\n}\n";
    let file = |rules: &str| format!("@file:Suppress(\"{rules}\")\n\n{code}");
    let named = "ktlint:standard:no-wildcard-imports";
    let one_line = |rules: &str| code.replacen("b.B", &format!("b.B // ktlint-disable{rules}"), 1);
    let unclosed_below = one_line("").replace("    g()", "    /* ktlint-disable */\n    g()");
    let imports_only = format!(
        "/* ktlint-disable */\n{}",
        code.replacen("a.A\n", "a.A\n/* ktlint-enable */\n", 1)
    );
    refused(
        SUPPRESSES,
        &[
            (&one_line(""), &file("ktlint")),
            (&one_line(" no-wildcard-imports"), &file(named)),
            (&unclosed_below, &file("ktlint")),
            (&imports_only, &file("ktlint")),
        ],
    );
    accepted(&[
        (&format!("/* ktlint-disable */\n{code}"), &file("ktlint")),
        (
            &format!("/* ktlint-disable */\n{code}/* ktlint-enable */\n"),
            &file("ktlint"),
        ),
        (
            &format!("/* ktlint-disable no-wildcard-imports */\n{code}"),
            &file(named),
        ),
        (
            &format!("// ktlint-disable no-wildcard-imports\n{code}"),
            &file(named),
        ),
    ]);
}

#[test]
fn a_suppressed_warning_stays_with_its_expression() {
    refused_in_function(
        SUPPRESSES,
        &[
            (
                "    @Suppress(\"A\") a()\n    b()",
                "    a()\n    @Suppress(\"A\") b()",
            ),
            (
                "    @Suppress(\"A\") a()\n    @Suppress(\"B\") b()",
                "    @Suppress(\"B\") a()\n    @Suppress(\"A\") b()",
            ),
            (
                "    @Suppress(\"A\")\n    a + b",
                "    @Suppress(\"A\") a + b",
            ),
            ("    @Suppress(\"A\") a()", "    a()"),
        ],
    );
    accepted_in_function(&[(
        "    val b = @Suppress(\"A\") a as B",
        "    val b =\n        @Suppress(\"A\")\n        a as B",
    )]);
}

#[test]
fn a_line_break_that_splits_a_statement_is_seen() {
    refused_in_function(
        CODE,
        &[
            ("    a\n    -1", "    a - 1"),
            ("    val b = a +\n        1", "    val b = a\n        +1"),
            ("    return\n    1", "    return 1"),
            ("    return 1", "    return\n    1"),
            ("    a; (b)", "    a (b)"),
            ("    a()\n    (b)", "    a()(b)"),
            ("    a()\n    [b]", "    a()[b]"),
            ("    a(); { b }", "    a() { b }"),
            ("    val b = a\n    { c }", "    val b = a { c }"),
            ("    if (a) ; b()", "    if (a) b()"),
            ("    if (a) {}\n    b()", "    if (a)\n    b()"),
            ("    if (a) b() else ; c()", "    if (a) b() else c()"),
            ("    while (a) ; b()", "    while (a) b()"),
            ("    for (a in b) {}\n    c()", "    for (a in b) c()"),
            ("    do {} while (a)", "    do { b } while (a)"),
            ("    a\n    ?: b", "    a ?: c"),
            ("    val b = c\n    ++a", "    val b = c++\n    a"),
            ("    a = b\n    !c", "    a = b\n    c"),
            ("    throw a\n    b()", "    throw a.b()"),
            ("    x@ a()", "    a()"),
            ("    break\n    a", "    break@a"),
        ],
    );
    accepted_in_function(&[
        ("    a\n        .b()", "    a.b()"),
        ("    a();\n    b();", "    a()\n    b()"),
        ("    if (a) b() else c()", "    if (a) { b() } else { c() }"),
    ]);
}

#[test]
fn a_missing_branch_is_an_empty_one() {
    accepted_in_function(&[
        ("if (a) else { b() }", "if (a) {\n} else {\nb()\n}"),
        (
            "if (a) else if (c) { b() }",
            "if (a) {\n} else if (c) {\nb()\n}",
        ),
        (
            "if (a) { b() } else if (c) else { d() }",
            "if (a) {\nb()\n} else if (c) {\n} else {\nd()\n}",
        ),
    ]);
    refused_in_function(
        CODE,
        &[
            ("if (a) else { b() }", "if (a) { b() } else { }"),
            ("if (a) else { b() }", "if (a) { b() }"),
        ],
    );
}

#[test]
fn an_empty_block_is_not_a_lambda_or_nothing() {
    refused(
        CODE,
        &[
            (
                "fun f() = when (a) { 1 -> {}\nelse -> {} }\n",
                "fun f() = when (a) { 1 -> { {} }\nelse -> {} }\n",
            ),
            (
                "fun f() = when (a) { 1 if b -> c\nelse -> d }\n",
                "fun f() = when (a) { 1 -> c\nelse -> d }\n",
            ),
            ("fun f() {}\n", "fun f() = {}\n"),
            ("fun f() { a }\n", "fun f() = a\n"),
            ("val a = { }\n", "val a = { {} }\n"),
            (
                "enum class A { B; val c = 1 }\n",
                "enum class A { B, C; val c = 1 }\n",
            ),
            (
                "interface A { fun f(): Unit }\n",
                "interface A { fun f() }\n",
            ),
            ("val a = b.c { d }\n", "val a = b.c({ d })\n"),
        ],
    );
}

#[test]
fn the_value_of_a_string_is_kept() {
    let quotes = "\"\"\"";
    let raw =
        |content: &str, call: &str| format!("const val a = {quotes}{content}{quotes}{call}\n");
    let trimmed = |content: &str| raw(content, ".trimIndent()");
    let margin = |content: &str, prefix: &str| raw(content, &format!(".trimMargin({prefix})"));
    for (before, after) in [
        (raw("\n  a\n", ""), raw("\n    a\n", "")),
        (raw("a\tb", ""), raw("a    b", "")),
        (trimmed("\n  a\n    b\n"), trimmed("\n  a\n  b\n")),
        (trimmed("\n\ta\n\t\tb\n"), trimmed("\n\ta\n\t    b\n")),
        (trimmed("\n  a\n  b"), trimmed("\n  a\n  b\n\n")),
        (trimmed("\n  a\u{85}\n"), trimmed("\n  a\n")),
        (trimmed("\n  \u{85}a\n"), trimmed("\n  a\n")),
        (trimmed("\n  $b\n    c\n"), trimmed("\n$b\n  c\n")),
        (margin("\n  |a\n", ""), margin("\n  a\n", "")),
        (
            margin("\n  #a\n  |b\n", "\"#\""),
            margin("\n  #a\n    |b\n", "\"#\""),
        ),
        (margin("\n  |a\n", "b"), margin("\n    |a\n", "b")),
        (raw("$b", ""), raw("${'$'}b", "")),
        (
            "val a = $$\"$b $$c\"\n".to_owned(),
            "val a = \"$b $$c\"\n".to_owned(),
        ),
        (
            "val a = $$\"$$b\"\n".to_owned(),
            "val a = $$$\"$$b\"\n".to_owned(),
        ),
        (
            "val a = \"\\n\"\n".to_owned(),
            raw("\\n", "").replace("const ", ""),
        ),
        ("val a = 'a'\n".to_owned(), "val a = \"a\"\n".to_owned()),
        ("val a = '\\u0020'\n".to_owned(), "val a = ' '\n".to_owned()),
        ("val `a b` = 1\n".to_owned(), "val `a  b` = 1\n".to_owned()),
        ("val a = 1L\n".to_owned(), "val a = 1\n".to_owned()),
    ] {
        refused(CODE, &[(&before, &after)]);
    }
    for (before, after) in [
        (
            trimmed("\n  a\n    b\n  "),
            trimmed("\n      a\n        b\n      "),
        ),
        (
            trimmed("\n  a\r\n  b\n").replace("\r\n", "\n"),
            trimmed("\n a\n b\n"),
        ),
        (margin("\n  |a\n", ""), margin("\n      |a\n    ", "")),
        (margin("\n  #a\n", "\"#\""), margin("\n #a\n", "\"#\"")),
        (
            "val a = \"${b}\"\n".to_owned(),
            "val a = \"$b\"\n".to_owned(),
        ),
    ] {
        accepted(&[(&before, &after)]);
    }
}

#[test]
fn only_a_value_that_is_never_null_loses_its_to_string() {
    let template = |code: &str| format!("val a = \"${{{code}}}\"\n");
    for value in [
        "b", "b.c", "b()", "this", "null", "(b as C)", "(b)", "b[0]", "(b ?: c)", "b.c()", "-b",
    ] {
        let call = template(&format!("{value}.toString()"));
        refused(CODE, &[(&call, &template(value))]);
    }
    for value in [
        "1",
        "1.5f",
        "'c'",
        "true",
        "\"b\"",
        "b!!",
        "(b == c)",
        "(b is C)",
        "(b ?: \"c\")",
        "B::class",
        "(b && c)",
    ] {
        let call = template(&format!("{value}.toString()"));
        accepted(&[(&call, &template(value))]);
    }
    let call = template("super.toString()");
    refused(CODE, &[(&call, &template("b"))]);
}

#[test]
fn an_import_with_a_star_is_kept() {
    refused(
        IMPORT,
        &[
            (
                "import a.*\nimport b.*\n\nval a = 1\n",
                "import a.*\n\nval a = 1\n",
            ),
            (
                "import a.next\n\nval a = b { for (c in d) {} }\n",
                "val a = b { for (c in d) {} }\n",
            ),
        ],
    );
    accepted(&[
        (
            "import a.*\nimport `a`.*\n\nval a = 1\n",
            "import a.*\n\nval a = 1\n",
        ),
        ("import a.B\n\nval a = 1\n", "val a = 1\n"),
    ]);
}

#[test]
fn a_constructor_or_a_list_of_an_annotation_stays() {
    refused(
        CODE,
        &[
            (
                "expect object A {\n    class B()\n}\n",
                "expect object A {\n    class B\n}\n",
            ),
            ("@A(1) @A(2)\nval a = 1\n", "@A(2) @A(1)\nval a = 1\n"),
            (
                "class A() {\n    constructor(a: Int) : this()\n}\n",
                "class A {\n    constructor(a: Int) : this()\n}\n",
            ),
            ("class A( /* x */ )\n", "class A\n"),
            ("class A : B by c, D by e\n", "class A : D by e, B by c\n"),
        ],
    );
}

#[test]
fn the_limits_hold_for_the_comparison() {
    let source = "val a = 1 // b\n".repeat(2000);
    let tree = parse(&source, false);
    let mut late = Budget::new(Limits {
        time: Some(Duration::ZERO),
        memory: None,
    });
    assert_eq!(difference(&tree, &tree, &mut late), Err(Limit::Time));
    let mut small = Budget::new(Limits {
        time: None,
        memory: Some(tree.memory() * 2 + 100_000),
    });
    assert_eq!(difference(&tree, &tree, &mut small), Err(Limit::Memory));
}

const SUPPRESS: &str = "@Suppress(\"ktlint:standard:max-line-length\")";

#[test]
fn a_suppressed_return_is_the_same_return() {
    let on = |code: &str| code.replace("//#", "// ktlint-disable max-line-length");
    for (before, after) in [
        (
            "    return foo(\n        1, //#\n    )",
            "    #\n    return foo(\n        1,\n    )",
        ),
        (
            "    a()\n    return foo\n        .bar() //#\n        .baz()",
            "    a()\n    #\n    return foo\n        .bar()\n        .baz()",
        ),
        (
            "    run {\n        return@run foo(\n            1, //#\n        )\n    }",
            "    run {\n        #\n        return@run foo(\n            1,\n        )\n    }",
        ),
        (
            "    throw foo(\n        1, //#\n    )",
            "    #\n    throw foo(\n        1,\n    )",
        ),
    ] {
        accepted_in_function(&[(&on(before), &after.replace('#', SUPPRESS))]);
    }
    refused_in_function(CODE, &[("    return 1", "    @A\n    return 1")]);
}

#[test]
fn a_comment_at_the_end_of_an_item_does_not_go_above_the_next_item() {
    refused(
        MOVED,
        &[
            (
                "val a = 1 // x\nval b = 2\n",
                "val a = 1\n// x\nval b = 2\n",
            ),
            (
                "val a = 1; /* x */\nval b = 2\n",
                "val a = 1\n// x\nval b = 2\n",
            ),
            ("val a = 1 // x\n", "val a = 1\n// x\n"),
            (
                "val a = 1\n// x\nval b = 2\n",
                "val a = 1 // x\nval b = 2\n",
            ),
            (
                "val a = 1; /* x */ val b = 2\n",
                "val a = 1 // x\nval b = 2\n",
            ),
            (
                "enum class A {\n    B, // x\n    C,\n}\n",
                "enum class A {\n    B,\n    // x\n    C,\n}\n",
            ),
            (
                "class A(\n    a: Int, // x\n    b: Int,\n)\n",
                "class A(\n    a: Int,\n    // x\n    b: Int,\n)\n",
            ),
        ],
    );
    refused_in_function(
        MOVED,
        &[
            (
                "    a(\n        b = 1, // x\n        c = 2,\n    )",
                "    a(\n        b = 1,\n        // x\n        c = 2,\n    )",
            ),
            (
                "    a(b, /* x */ c)",
                "    a(\n        b, // x\n        c,\n    )",
            ),
            ("    a() // x\n    b()", "    a()\n    // x\n    b()"),
            ("    a() // x", "    a()\n    // x"),
            (
                "    when (a) {\n        1 -> b // x\n        2 -> c\n    }",
                "    when (a) {\n        1 -> b\n        // x\n        2 -> c\n    }",
            ),
            (
                "    a.b { c() // x\n    }",
                "    a.b {\n        c()\n        // x\n    }",
            ),
        ],
    );
}

#[test]
fn a_comment_that_is_not_at_the_end_of_an_item_may_get_its_own_line() {
    accepted(&[
        (
            "class A { // x\n    val a = 1\n}\n",
            "class A {\n    // x\n    val a = 1\n}\n",
        ),
        (
            "val a = 1; /* x */ val b = 2\n",
            "val a = 1\n// x\nval b = 2\n",
        ),
        ("/* x */ val b = 2\n", "// x\nval b = 2\n"),
        (
            "val a = 1 /* x */; val b = 2\n",
            "val a = 1 // x\nval b = 2\n",
        ),
        (
            "val a = 1 /** x */\nval b = 2\n",
            "val a = 1\n\n/** x */\nval b = 2\n",
        ),
        (
            "class A(\n    a: Int\n    , // x\n    b: Int\n)\n",
            "class A(\n    a: Int,\n    // x\n    b: Int\n)\n",
        ),
    ]);
    accepted_in_function(&[
        (
            "    a( // x\n        b,\n    )",
            "    a(\n        // x\n        b,\n    )",
        ),
        (
            "    if (a) // x\n        b()",
            "    if (a) {\n        // x\n        b()\n    }",
        ),
        (
            "    a(b, /* x */ c)",
            "    a(\n        b,\n        // x\n        c,\n    )",
        ),
        (
            "    a(b\n        // x\n        , c)",
            "    a(\n        b,\n        // x\n        c,\n    )",
        ),
    ]);
}

#[test]
fn a_super_type_does_not_pass_a_comment() {
    refused(
        MOVED,
        &[
            ("class A : B, C() /* x */\n", "class A : C(), B /* x */\n"),
            (
                "class A : /* b */ B, C() {\n}\n",
                "class A : // b\n    C(),\n    B {\n}\n",
            ),
            (
                "class A : B, C() // x\n{\n}\n",
                "class A : C(), B { // x\n}\n",
            ),
        ],
    );
    refused(
        CODE,
        &[
            (
                "class A :\n    B,\n    /* c */ C() {\n}\n",
                "class A :\n    C(),\n    B {\n    // c\n}\n",
            ),
            (
                "class A : B, /* c */ C() {\n}\n",
                "class A :\n    C(),\n    B /* c */ {\n}\n",
            ),
        ],
    );
    accepted(&[
        ("class A : B, C()\n", "class A :\n    C(),\n    B\n"),
        (
            "class A : B, /* c */ C()\n",
            "class A :\n    B,\n    // c\n    C()\n",
        ),
    ]);
}

#[test]
fn a_comment_does_not_go_into_the_body_below_it() {
    refused(
        MOVED,
        &[
            (
                "class A : B()\n// x\n{\n    val a = 1\n}\n",
                "class A : B() {\n    // x\n    val a = 1\n}\n",
            ),
            (
                "class A : B() /* x */ {\n    val a = 1\n}\n",
                "class A : B() {\n    // x\n    val a = 1\n}\n",
            ),
            (
                "class A : B() {\n    // x\n    val a = 1\n}\n",
                "class A : B() /* x */ {\n    val a = 1\n}\n",
            ),
        ],
    );
}

#[test]
fn a_comment_stays_with_its_annotation_or_modifier() {
    refused(
        MOVED,
        &[
            ("@A\n// b\n@B\nfun f() = 1\n", "// b\n@A\n@B\nfun f() = 1\n"),
            ("@B\n// a\n@A\nfun f() = 1\n", "@A\n// a\n@B\nfun f() = 1\n"),
            ("@B @A // a\nfun f() = 1\n", "@A @B // a\nfun f() = 1\n"),
            (
                "final /* f */ public val a = 1\n",
                "public /* f */ final val a = 1\n",
            ),
            (
                "final public /* p */ val a = 1\n",
                "public final /* p */ val a = 1\n",
            ),
            ("@A // x\nfun f() = 1\n", "@A\n// x\nfun f() = 1\n"),
        ],
    );
    accepted(&[
        (
            "@B /* b */ @A /* a */\nfun f() = 1\n",
            "@A /* a */ @B /* b */\nfun f() = 1\n",
        ),
        (
            "@A\n// x\nfinal public val a = 1\n",
            "// x\n@A\npublic final val a = 1\n",
        ),
    ]);
}

#[test]
fn a_comment_stays_with_its_import() {
    refused(
        MOVED,
        &[
            (
                "// b\nimport a.B\nimport a.A\n",
                "// b\nimport a.A\nimport a.B\n",
            ),
            (
                "import a.A\n// b\nimport a.B\n",
                "// b\nimport a.A\nimport a.B\n",
            ),
            (
                "import a.A; /* b */ import a.B\n",
                "import a.A // b\nimport a.B\n",
            ),
            (
                "@file:X\n\nimport a.A // x\nimport a.B\n",
                "@file:X\n\nimport a.A\nimport a.B // x\n",
            ),
        ],
    );
    accepted(&[
        (
            "import a.A; /* b */ import a.B\n",
            "import a.A\n// b\nimport a.B\n",
        ),
        (
            "package a; /* i */ import b.C; /* d */ import b.D\n",
            "package a\n\n// i\nimport b.C\n// d\nimport b.D\n",
        ),
        (
            "/* license */\n\nimport a.B\nimport a.A\n",
            "// license\n\nimport a.A\nimport a.B\n",
        ),
    ]);
}

#[test]
fn a_literal_does_not_touch_a_word() {
    let entry = |code: &str| format!("val a = when {{ b -> {code} -> 2 }}\n");
    for literal in ["1L", "0x4L", "1.5f", "'c'", "\"d\"", "\"\"\"d\"\"\""] {
        let glued = entry(&format!("{literal}else"));
        let apart = entry(&format!("{literal} else"));
        refused(CODE, &[(&apart, &glued)]);
        accepted(&[(&glued, &apart), (&glued, &glued)]);
    }
    refused(
        CODE,
        &[
            ("val a = b to \"c\"\n", "val a = b to\"c\"\n"),
            ("val a = b to 'c'\n", "val a = b to'c'\n"),
            (
                "val a = `b` to \"${1 to 2}\"\n",
                "val a = `b` to \"${1to 2}\"\n",
            ),
        ],
    );
    accepted(&[("val a = b + \"$c\" + 1\n", "val a = b+\"${c}\"+1\n")]);
}
