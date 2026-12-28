#![expect(clippy::unwrap_used, reason = "a helper stops at the first surprise")]

use std::collections::BTreeSet;

use rasp_kotlin::{Config, Finding, format, format_once, lint, lint_once};

fn config() -> Config {
    let properties = [
        ("ktlint_experimental", "enabled"),
        ("ktlint_standard_no-unused-imports", "enabled"),
    ];
    Config::from_properties(
        properties
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .into(),
    )
}

fn formatted(source: &str) -> String {
    let config = config();
    let text = format(source, "A.kt", &config).unwrap();
    assert_eq!(format(&text, "A.kt", &config).unwrap(), text);
    text
}

fn broken_by_ktlint(source: &str, kept: &str) -> String {
    let once = format_once(source, "A.kt", &config()).unwrap();
    assert!(!once.contains(kept), "{once}");
    let text = formatted(source);
    assert!(text.contains(kept), "{text}");
    assert_ne!(text, source);
    text
}

fn refused(source: &str, reason: &str) {
    let failure = format(source, "A.kt", &config()).unwrap_err();
    assert!(failure.message.ends_with(reason), "{}", failure.message);
}

const COMMENT: &str = "change the text of a comment in this file";
const SUPPRESSES: &str = "change what this file suppresses";

#[test]
fn the_reason_behind_a_directive_is_not_lost() {
    let note = "// ktlint-disable max-line-length because the link is long";
    let source = format!("fun  a() = 1 {note}\n");
    let raw = format_once(&source, "A.kt", &config()).unwrap();
    assert!(!raw.contains("because"), "{raw}");
    refused(&source, COMMENT);
    let (findings, _) = lint(&source, "A.kt", &config());
    assert!(
        findings
            .iter()
            .any(|finding| finding.message.contains("Replace with @Suppress"))
    );
    let text = formatted("fun a() = 1 // ktlint-disable max-line-length\n");
    assert!(
        text.contains("@Suppress(\"ktlint:standard:max-line-length\")"),
        "{text}"
    );
}

#[test]
fn a_return_from_an_outer_lambda_is_kept() {
    broken_by_ktlint(
        "val  a =\n    run {\n        each({ return@run 5 })\n        6\n    }\n",
        "return@run 5",
    );
    let text = formatted("val a =\n    run {\n        b()\n        return@run 5\n    }\n");
    assert!(!text.contains("return@run"), "{text}");
}

#[test]
fn an_import_an_operator_uses_is_kept() {
    let source = "package a\n\nimport b.hasNext\nimport b.next\nimport b.remAssign\nimport b.unused\n\nfun  f() {\n    for (x in c) {\n        x %= 2\n    }\n}\n";
    for name in ["b.hasNext", "b.next", "b.remAssign"] {
        broken_by_ktlint(source, name);
    }
    let text = formatted("package a\n\nimport b.next\nimport b.unused\n\nval c = 1\n");
    assert_eq!(text, "package a\n\nval c = 1\n");
}

#[test]
fn an_extension_named_like_a_static_call_keeps_its_import() {
    broken_by_ktlint(
        "package a\n\nimport b.C.d\n\nval  x = C.d(1)\nval y = z.d(1)\n",
        "import b.C.d",
    );
}

#[test]
fn tabs_inside_a_trimmed_string_are_kept() {
    let text = formatted(
        "fun f() {\n\tval  a =\n\t\t\"\"\"\n\t\t[\n\t\t\t1\n\t\t]\n\t\t\"\"\".trimIndent()\n}\n",
    );
    assert!(text.contains("\t1\n"), "{text}");
}

#[test]
fn a_constructor_inside_an_expected_class_is_kept() {
    broken_by_ktlint(
        "expect class A {\n    class B()\n\n    val  c: Int\n}\n",
        "class B()",
    );
}

#[test]
fn a_returned_value_stays_on_the_line_of_its_return() {
    let source =
        "fun f(a: Any): B {\n    c()\n    return (@Suppress(\"UNCHECKED_CAST\") (a as B))\n}\n";
    let text = format(source, "A.kt", &config());
    assert!(
        text.as_ref().is_err() || !text.as_ref().unwrap().contains("return\n"),
        "{text:?}"
    );
}

#[test]
fn a_blank_line_at_the_end_of_a_trimmed_string_is_kept() {
    for lines in ["\n\n", "\n\n\n", "\n\n    \n"] {
        let source = format!("val  a =\n    \"\"\"\n    x{lines}\"\"\".trimIndent()\n");
        let blank = |text: &str| text.lines().filter(|line| line.trim().is_empty()).count();
        assert_eq!(blank(&formatted(&source)), blank(&source));
    }
}

#[test]
fn a_function_that_returns_a_value_of_unit_keeps_its_type() {
    let source = "open class A {\n    open fun a(): Unit {\n        return TODO(\"later\")\n    }\n\n    fun b(n: Int) {\n        return if (n == 0) Unit else b(n - 1)\n    }\n\n    val  c = 1\n}\n";
    let text = broken_by_ktlint(source, "return TODO(\"later\")");
    assert!(text.contains("return if (n == 0)"), "{text}");
    let text = formatted("fun a(): Int {\n    return 1\n}\n");
    assert_eq!(text, "fun a(): Int = 1\n");
}

#[test]
fn a_trimmed_string_with_a_value_keeps_its_indent() {
    let source = "fun a(b: String): String {\n    val  c = 1\n    return \"\"\"\n      class A {\n        $b\n      }\n    \"\"\".trimIndent()\n}\n";
    broken_by_ktlint(source, "      class A {\n        $b\n      }\n");
}

#[test]
fn the_rest_of_a_file_is_formatted_when_one_rule_breaks_it() {
    let text = formatted("val a = - -b\nval  c = 1\n");
    assert_eq!(text, "val a = - -b\nval c = 1\n");
    let text = formatted("val a = - -b\n\nfun c() {\n    return d()\n}\nval  e = 1\n");
    assert!(
        text.contains("- -b") && text.contains("return d()"),
        "{text}"
    );
    assert!(text.ends_with("val e = 1\n"), "{text}");
}

#[test]
fn directives_protect_their_code_as_in_ktlint() {
    let source = "/* ktlint-disable */\nval table = listOf(\n    1,   0,\n    0,   1)\n\nfun f(a: Int) {\n    if (a > 0) {\n        println(a+1) // ktlint-disable op-spacing\n    }\n}\n";
    let text = formatted(source);
    assert!(
        text.contains("1,   0,") && text.contains("println(a+1)"),
        "{text}"
    );
    let text = formatted(
        "fun f(a: Int) {\n    a.let { println(it+1) } // ktlint-disable op-spacing\n    val  b = 1\n}\n",
    );
    assert!(text.contains("println(it+1)"), "{text}");
}

#[test]
fn a_comment_inside_a_suppression_is_not_lost() {
    for source in [
        "@Suppress(\n    \"unused\", // used by reflection\n)\nfun a() = 1 // ktlint-disable max-line-length\n",
        "@Suppress(\"unused\" /* why */, \"b\")\nfun a() = 1 // ktlint-disable max-line-length\n",
        "fun f(a: Int) {\n    @Suppress(\"unused\" /* why */)\n    a +  // ktlint-disable op-spacing\n        1\n}\n",
    ] {
        refused(source, COMMENT);
        refused(&source.replace('\n', "\r\n"), COMMENT);
    }
    let source = "fun f(\n    @Suppress(\"unused\" /* why */) a: Int, // ktlint-disable max-line-length\n) = a\n";
    let text = formatted(source);
    assert!(
        text.contains("/* why */") && text.contains("ktlint:standard"),
        "{text}"
    );
}

#[test]
fn a_directive_without_a_replacement_is_not_lost() {
    for source in [
        "class A {\n    /* ktlint-disable paren-spacing */\n    val x = foo( 1)\n    /* ktlint-enable paren-spacing */\n    val y = foo( 1)\n}\n",
        "class A {\n    /* ktlint-disable */\n    val x = foo( 1)\n    /* ktlint-enable */\n    val y = foo( 1)\n}\n",
        "class A(\n    val b: Int = foo( 1), // ktlint-disable paren-spacing\n    val c: Int,\n)\n",
        "val a = foo(\n    bar( 1), // ktlint-disable paren-spacing\n    2,\n)\n",
    ] {
        refused(source, SUPPRESSES);
    }
}

#[test]
fn a_directive_without_a_replacement_stays_a_block_comment() {
    let source = "fun f(): Int { /* ktlint-disable paren-spacing */ return foo( 1) }\n";
    assert!(formatted(source).contains("/* ktlint-disable paren-spacing */"));
}

#[test]
fn a_directive_that_stays_still_protects_its_code() {
    for (source, wanted) in [
        (
            "package a\n\nval a  = 1\n\n/* ktlint-disable no-multi-spaces */\n\nval b  = 1\n\n/* ktlint-enable no-multi-spaces */\n\nval c  = 1\n",
            "package a\n\nval a = 1\n\n/* ktlint-disable no-multi-spaces */\n\nval b  = 1\n\n/* ktlint-enable no-multi-spaces */\n\nval c = 1\n",
        ),
        (
            "package a\n\nval a  = 1\n\n/* ktlint-disable */\n\nval b  = 1\n\nfun c()  = 1\n",
            "package a\n\nval a = 1\n\n/* ktlint-disable */\n\nval b  = 1\n\nfun c()  = 1\n",
        ),
        (
            "package a\n\nimport b.C // ktlint-disable no-unused-imports\nimport  b.D // ktlint-disable no-multi-spaces no-unused-imports\n\nval  a = 1\n",
            "package a\n\nimport b.C // ktlint-disable no-unused-imports\nimport  b.D // ktlint-disable no-multi-spaces no-unused-imports\n\nval a = 1\n",
        ),
        (
            "package  a // ktlint-disable no-multi-spaces\n\nval  a = 1\n",
            "package  a // ktlint-disable no-multi-spaces\n\nval a = 1\n",
        ),
    ] {
        assert_eq!(formatted(source), wanted);
        assert_eq!(formatted(wanted), wanted);
        let (findings, failure) = lint(wanted, "A.kt", &config());
        assert!(failure.is_none());
        let mut of_spaces = findings
            .iter()
            .filter(|finding| finding.rule == "standard:no-multi-spaces")
            .peekable();
        assert!(of_spaces.peek().is_some(), "{findings:?}");
        assert!(of_spaces.all(|finding| !finding.fixable), "{findings:?}");
    }
}

#[test]
fn a_declaration_does_not_get_a_second_suppression() {
    for source in [
        "fun a(\n    b: Int = // ktlint-disable no-multi-spaces\n        1 + // ktlint-disable op-spacing\n            2,\n) = b\n",
        "@[Suppress(\"unused\") Deprecated(\"x\")]\nfun a() = 1 // ktlint-disable max-line-length\n",
        "class A {\n    @[Suppress(\"unused\") Deprecated(\"x\")]\n    fun a() = 1 // ktlint-disable max-line-length\n}\n",
        "@file:[Suppress(\"unused\") JvmName(\"x\")]\n/* ktlint-disable max-line-length */\n\nfun a() = 1\n",
    ] {
        refused(source, SUPPRESSES);
    }
}

#[test]
fn an_annotation_with_named_values_stays_valid() {
    let source =
        "@Suppress(names = arrayOf(\"unused\"))\nfun  b() = 1 // ktlint-disable max-line-length\n";
    assert!(format(source, "A.kt", &config()).is_err());
    for name in ["Suppress", "kotlin.Suppress"] {
        let source =
            format!("@{name}(\"unused\")\nfun a() = 1 // ktlint-disable max-line-length\n");
        let wanted = "@Suppress(\"ktlint:standard:max-line-length\", \"unused\")\nfun a() = 1\n";
        assert_eq!(formatted(&source), wanted);
    }
    let text = formatted(&source.replace("arrayOf(\"unused\")", "[\"unused\"]"));
    assert!(
        text.contains("@Suppress(\"ktlint:standard:max-line-length\", \"unused\")"),
        "{text}"
    );
}

#[test]
fn a_directive_on_an_argument_is_replaced_unless_it_has_a_reason() {
    let plain = "fun a() {\n    b(\n        c, // ktlint-disable max-line-length\n    )\n}\n";
    let text = formatted(plain);
    assert!(
        text.contains("@Suppress(\"ktlint:standard:max-line-length\")"),
        "{text}"
    );
    refused(
        &plain.replace("length\n", "length - see the ticket\n"),
        COMMENT,
    );
}

#[test]
fn a_comment_before_the_brace_of_a_class_does_not_swallow_it() {
    let text = formatted("class A : B() // Why\n{\n    val c  = 1\n}\n");
    assert_eq!(text, "class A : B() { // Why\n    val c = 1\n}\n");
}

#[test]
fn a_type_of_the_project_with_the_name_unit_is_kept() {
    let source = "class Unit(val n: Int)\n\nfun a(): Unit { return Unit(3) }\n\nval  b = 1\n";
    let text = formatted(source);
    assert!(
        text.contains("): Unit") && text.contains("val b = 1"),
        "{text}"
    );
    let source = "fun a(b: String): Unit {\n    val c = Unit(b)\n    return c\n}\n\nval  d = 1\n";
    let text = formatted(source);
    assert!(
        text.contains("): Unit {") && text.contains("val d = 1"),
        "{text}"
    );
    let text = formatted("fun a(): Unit {\n    b { return@b 1 }\n    return\n}\n");
    assert!(text.contains("fun a() {"), "{text}");
}

#[test]
fn a_to_string_call_stays_unless_the_value_is_never_null() {
    let own = "private fun A?.toString(): String = \"none\"\n\n";
    let code = "val b = \"${c.toString()}\"\nval  d = 1\n";
    let text = formatted(&(own.to_owned() + code));
    assert!(
        text.contains("${c.toString()}") && text.contains("val d = 1"),
        "{text}"
    );
    let text = formatted(&("import a.toString\n\n".to_owned() + code));
    assert!(
        text.contains("${c.toString()}") && text.contains("val d = 1"),
        "{text}"
    );
    broken_by_ktlint(code, "${c.toString()}");
    let text = formatted("val b = \"${c!!.toString()} ${(c is D).toString()}\"\n");
    assert_eq!(text, "val b = \"${c!!} ${(c is D)}\"\n");
}

#[test]
fn an_empty_class_before_a_parenthesis_keeps_its_body() {
    let text =
        formatted("fun a() {\n    class B {}\n    (1 + 2).let { c(it) }\n    val  d = 1\n}\n");
    assert!(
        text.contains("class B {}") && text.contains("val d = 1"),
        "{text}"
    );
}

#[test]
fn strings_with_the_same_value_are_accepted() {
    for string in ["\n\n\"\"\".trimIndent()", "\n  a\n\"\"\".trimIndent( )"] {
        let text = formatted(&format!("val a =\n    \"\"\"{string}\nval  b = 1\n"));
        assert!(text.contains("val b = 1"), "{text}");
    }
}

#[test]
fn a_comment_beside_a_to_string_call_is_kept() {
    for value in ["b /* why */.toString()", "b. /* why */ toString()"] {
        let source = format!("val a = \"${{{value}}} c\"\nval  d = 1\n");
        let text = formatted(&source);
        assert!(
            text.contains("/* why */") && text.contains("val d = 1"),
            "{text}"
        );
    }
}

#[test]
fn branches_that_a_semicolon_separates_are_formatted_at_once() {
    for branches in [
        "1 -> println(\"p\"); else -> {}",
        "1 -> a = 3; 2 -> { b() }; else -> {}",
        "1 -> if (a) b() else c(); else -> {}",
    ] {
        let text = formatted(&format!("fun f(x: Int) {{ when (x) {{ {branches} }} }}\n"));
        assert_eq!(text.matches("->").count(), branches.matches("->").count());
    }
    let crash = "fun f(x: Int) { when (x) { 1 -> c(); 4 -> b() /* v */; /* w */ 5 -> {} } }\n";
    let failure = format(crash, "A.kt", &config()).unwrap_err();
    assert_eq!(failure.rule, Some("standard:when-entry-bracing"));
    let with_bar = crash.to_owned() + "\nval a = b || c\n";
    let failure = format(&with_bar, "A.kt", &config()).unwrap_err();
    assert_eq!(failure.rule, Some("standard:when-entry-bracing"));
}

#[test]
fn a_brace_below_a_comment_does_not_stop_the_other_rules() {
    let text = formatted("class X(val a: Int) // x\n{\n    val  b = 1\n}\n");
    assert!(
        text.contains("val b = 1") && text.contains("// x"),
        "{text}"
    );
    let text = formatted("fun f(): Int // x\n{\n    val  b = 1\n    return b\n}\n");
    assert!(
        text.contains("val b = 1") && text.contains("// x"),
        "{text}"
    );
    let text = formatted("fun f() // x\n    = 1\n");
    assert_eq!(text, "fun f() =\n    // x\n    1\n");
    let text = formatted("class L { ; }\nval  b = 1 /* * x */\n");
    assert!(text.contains("val b = 1") && text.contains("* x"), "{text}");
}

#[test]
fn the_comment_of_an_unused_import_is_kept() {
    let source = "import b.q // needed by the plugin\n\nval  a = 1\n";
    assert_eq!(formatted(source), source.replace("val  a", "val a"));
    assert_eq!(formatted("import b.q\n\nval a = 1\n"), "val a = 1\n");
}

#[test]
fn a_result_that_is_not_valid_kotlin_is_refused() {
    let source = "fun f() {\n    if (a) b else;\n    if (a) { b\n    } else;\n}\n";
    let properties = [
        ("ktlint_code_style", "android_studio"),
        ("max_line_length", "60"),
        ("indent_size", "2"),
    ];
    let config = Config::from_properties(
        properties
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .into(),
    );
    let failure = format(source, "A.kt", &config).unwrap_err();
    assert!(
        failure.message.ends_with("code that is not valid Kotlin"),
        "{}",
        failure.message
    );
}

#[test]
fn a_finding_that_is_not_safe_to_fix_is_still_reported() {
    for source in [
        "val a = \"${b.toString()}\"\n",
        "val a =\n    \"\"\"\n      $b\n        c\n    \"\"\".trimIndent()\n",
    ] {
        let once = lint_once(source, "A.kt", &config()).0;
        let findings = lint(source, "A.kt", &config()).0;
        let places = |findings: &[Finding]| -> BTreeSet<(usize, usize, &str)> {
            findings
                .iter()
                .map(|finding| (finding.line, finding.column, finding.rule))
                .collect()
        };
        assert!(!findings.is_empty(), "{source}");
        assert_eq!(places(&findings), places(&once), "{source}");
        assert!(once.iter().all(|finding| finding.fixable), "{once:?}");
        assert!(
            findings.iter().all(|finding| !finding.fixable),
            "{findings:?}"
        );
        assert_eq!(formatted(source), source);
        assert_eq!(lint(source, "A.kt", &config()).0, findings);
    }
    let fixable = lint("val a = \"${b!!.toString()}\"\n", "A.kt", &config()).0;
    assert!(fixable.iter().all(|finding| finding.fixable));
    assert_eq!(fixable.len(), 1);
}

#[test]
fn a_comma_in_a_doc_comment_does_not_stop_the_other_rules() {
    for comment in ["Parts are split at `,` or `;`.", "A , or a (,) splits."] {
        let source = format!("/** {comment} */\nval  a = f(1,2)\n");
        let text = broken_by_ktlint(&source, comment);
        assert!(text.ends_with("\nval a = f(1, 2)\n"), "{text}");
        let findings = lint(&source, "A.kt", &config()).0;
        assert_eq!(
            findings.len(),
            lint_once(&source, "A.kt", &config()).0.len()
        );
        let in_comment = findings.iter().filter(|finding| finding.line == 1);
        assert!(in_comment.into_iter().all(|finding| !finding.fixable));
        assert!(
            findings
                .iter()
                .filter(|finding| finding.line == 2)
                .all(|finding| finding.fixable)
        );
    }
}

#[test]
fn a_rule_that_moves_a_comment_to_other_code_is_left_out() {
    let source = "class A {\n    override protected // c\n    open fun a() {}\n    val  d = 1\n}\n";
    let once = format_once(source, "A.kt", &config()).unwrap();
    assert!(once.contains("protected open // c"), "{once}");
    let text = formatted(source);
    assert!(text.contains("override protected // c"), "{text}");
    assert!(text.contains("val d = 1"), "{text}");
}

#[test]
fn an_entry_of_an_enum_loses_its_empty_body_only() {
    let text = formatted("enum class A {\n    B {},\n    C { },\n    ;\n\n    val  a = 1\n}\n");
    assert!(text.contains("val a = 1"), "{text}");
}

fn formatted_by_default(source: &str) -> String {
    let text = format(source, "A.kt", &Config::default()).unwrap();
    assert_eq!(
        format(&text, "A.kt", &Config::default()).unwrap(),
        text,
        "{source}"
    );
    text
}

#[test]
fn a_directive_inside_a_returned_value_is_replaced_as_in_ktlint() {
    for source in [
        "fun f(): String {\n    return foo(\n        \"a very long string\" // ktlint-disable max-line-length\n    )\n}\n",
        "fun f(): String {\n    return foo\n        .bar() // ktlint-disable max-line-length\n        .baz()\n}\n",
        "fun f(): Int {\n    return when (a) {\n        1 -> 2 // ktlint-disable max-line-length\n        else -> 3\n    }\n}\n",
        "val a =\n    run {\n        c()\n        return@run foo(\n            b // ktlint-disable max-line-length\n        )\n    }\n",
    ] {
        let text = formatted_by_default(source);
        assert_eq!(
            text,
            format_once(source, "A.kt", &Config::default()).unwrap()
        );
        assert!(
            text.contains("@Suppress(\"ktlint:standard:max-line-length\")\n"),
            "{text}"
        );
    }
}

#[test]
fn a_comment_at_the_end_of_an_item_stays_there() {
    let raw = "\"\"\"\n        a\n    \"\"\".trimIndent()";
    for (source, kept) in [
        (
            format!("class A {{\n    val s = {raw} // about s\n    val t = 1\n}}\n"),
            ".trimIndent() // about s\n    val t = 1\n",
        ),
        (
            format!("fun f() {{\n    val s = {raw} // NOSONAR\n    bar()\n}}\n"),
            ".trimIndent() // NOSONAR\n    bar()\n",
        ),
        (
            format!("class A(\n    a: String = {raw}, // seven\n    b: Int\n)\n"),
            ".trimIndent(), // seven\n    b: Int,\n",
        ),
        (
            format!("val x = foo(\n    a = {raw}, // eight\n    b = 1\n)\n"),
            ".trimIndent(), // eight\n        b = 1,\n",
        ),
        (
            "fun f() {\n    val r = 1; /* j */\n    val u = 2\n}\n".to_owned(),
            "    val r = 1 // j\n    val u = 2\n",
        ),
    ] {
        let text = formatted_by_default(&source);
        assert!(text.contains(kept), "{text}");
        let places = |findings: Vec<Finding>| -> BTreeSet<(usize, usize, &str)> {
            findings
                .iter()
                .map(|finding| (finding.line, finding.column, finding.rule))
                .collect()
        };
        let config = Config::default();
        assert_eq!(
            places(lint(&source, "A.kt", &config).0),
            places(lint_once(&source, "A.kt", &config).0)
        );
    }
}

#[test]
fn a_comment_before_an_item_on_one_line_stays_with_it() {
    let source = "val a = foo(bar, /* first = */ false, /* second = */\n    true)\n";
    assert!(
        format_once(source, "A.kt", &Config::default())
            .unwrap()
            .contains("bar, // first =\n")
    );
    assert_eq!(
        formatted_by_default(source),
        "val a =\n    foo(\n        bar,\n        // first =\n        false, // second =\n        true,\n    )\n"
    );
}

#[test]
fn a_comment_on_a_super_type_stays_with_it() {
    let body = "{\n    val a = 1\n}\n";
    for (list, kept) in [
        ("\n    B,\n    /* c */ C()", "B,\n    // c\n    C() {"),
        ("B, /* c */ C()", "B,\n    // c\n    C() {"),
        ("/* b */ B, C()", ": // b\n    B,\n    C() {"),
        ("B /* b */, C()", "B /* b */,\n    C() {"),
        ("B, C() /* c */", "B,\n    C() /* c */ {"),
    ] {
        let source = format!("class A : {list} {body}");
        let text = formatted_by_default(&source);
        assert!(text.contains(kept), "{text}");
        let findings = lint(&source, "A.kt", &Config::default()).0;
        let order = findings
            .iter()
            .find(|finding| finding.message == "Super type call must be first super type")
            .unwrap();
        assert!(!order.fixable, "{source}");
    }
    let text = formatted_by_default(&format!("class A : B, C() // c\n{body}"));
    assert!(text.contains("B,\n    C() { // c\n"), "{text}");
    let text = formatted_by_default(&format!(
        "class A<T> : B, C()\n    // about C\n    where T : X {body}"
    ));
    assert!(text.contains("B,\n    C()\n    // about C\n"), "{text}");
    let source = format!("class A : B, C() {body}");
    assert!(formatted_by_default(&source).contains("C(),\n    B {"));
}

#[test]
fn a_comment_between_annotations_or_modifiers_stays() {
    for source in [
        "@A\n// b\n@B\nclass C\n",
        "@A // a\n// b\n@B\nclass C\n",
        "final /* f */ public class C\n",
    ] {
        assert_ne!(
            format_once(source, "A.kt", &Config::default()).unwrap(),
            source
        );
        assert_eq!(formatted_by_default(source), source);
        let findings = lint(source, "A.kt", &Config::default()).0;
        assert!(findings.iter().any(|finding| !finding.fixable), "{source}");
    }
    assert_eq!(
        formatted_by_default("@A\n// c\nclass C\n"),
        "// c\n@A\nclass C\n"
    );
}

#[test]
fn the_reason_behind_a_directive_on_its_own_line_does_not_join_an_annotation() {
    let text =
        formatted_by_default("@A\n/* ktlint-disable op-spacing */ // reason\ninternal class C\n");
    assert!(text.contains("// reason\n"), "{text}");
    assert!(text.contains("@A\ninternal class C\n"), "{text}");
}

#[test]
fn a_comment_before_an_import_stays_with_it() {
    assert_eq!(
        formatted("import a.b; /* why c */ import a.c\nval x = b + c\n"),
        "import a.b\n// why c\nimport a.c\n\nval x = b + c\n"
    );
    let script = "#!/usr/bin/kotlin\nimport a.b\nimport a.c\nval x = 1\n";
    let text = format(script, "a.kts", &config()).unwrap();
    assert_eq!(text, "#!/usr/bin/kotlin\nval x = 1\n");
    let text = formatted("package a; /* i */ import b.c; /* d */ import b.d\n\nval x = c + d\n");
    assert!(
        text.contains("// i\nimport b.c\n// d\nimport b.d\n"),
        "{text}"
    );
    for source in [
        "// why c\nimport a.c\nimport a.b\n\nval x = b + c\n",
        "// why b\nimport a.b\nimport a.c\n\nval x = c\n",
    ] {
        assert_ne!(format_once(source, "A.kt", &config()).unwrap(), source);
        assert_eq!(formatted(source), source);
    }
    assert_eq!(
        formatted(
            "// license\nimport a.b\n\nimport a.d\nimport a.c\nimport a.e\n\nval x = b + c + d + e\n"
        ),
        "// license\nimport a.b\nimport a.c\nimport a.d\nimport a.e\n\nval x = b + c + d + e\n"
    );
    assert_eq!(
        formatted("package a\nimport a.b // why b\n\nval x = b\n"),
        "package a\n\nimport a.b // why b\n\nval x = b\n"
    );
    assert_eq!(
        formatted("// license\n\nimport a.c\nimport a.b\n\nval x = b + c\n"),
        "// license\n\nimport a.b\nimport a.c\n\nval x = b + c\n"
    );
}

#[test]
fn a_comment_that_gets_its_own_line_gets_the_indent_of_that_line() {
    assert_eq!(
        formatted("fun f() {\n    foo(\n        a, /* x\n        y */ b,\n    )\n}\n"),
        "fun f() {\n    foo(\n        a,\n        /* x\n        y */\n        b,\n    )\n}\n"
    );
}

#[test]
fn a_comment_below_a_list_of_annotations_moves_above_all_of_them() {
    for (source, start) in [
        (
            "@Foo\n@[Bar Baz]\n// c\nclass A {\n    val  a = 1\n}\n",
            "// c\n@Foo\n",
        ),
        (
            "class A {\n    @Foo\n    @field:[Bar Baz]\n    // c\n    val  a = 1\n}\n",
            "class A {\n    // c\n    @Foo\n",
        ),
    ] {
        let text = formatted_by_default(source);
        assert!(text.starts_with(start), "{text}");
        assert!(text.contains("val a = 1"), "{text}");
    }
}

#[test]
fn a_comment_of_the_next_class_does_not_hold_the_super_types() {
    for comment in [
        "\n\n/** Docs of D. */",
        "\n\n// about D",
        " /** Docs of D. */",
    ] {
        let text = formatted_by_default(&format!("class A : B, C(){comment}\nclass D\n"));
        assert!(text.contains("C(),\n    B\n"), "{text}");
    }
    let source = "class A :\n    B,\n    C()\n// about A\n{\n}\n";
    assert_eq!(formatted_by_default(source), source);
    for source in [
        "class A : B, C() /** x */\n",
        "class A : B, C() // x\n{\n}\n",
    ] {
        let text = formatted_by_default(source);
        assert!(text.starts_with("class A :\n    B,\n    C() /"), "{text}");
        assert!(!text.contains('{'), "{text}");
    }
    let config = Config::from_properties(
        [(
            "ktlint_standard_class-signature".to_owned(),
            "disabled".to_owned(),
        )]
        .into(),
    );
    for comment in ["\n\n/** Docs of D. */", " // about A"] {
        let source = format!("class A : B, C() {{\n}}{comment}\nclass D\n");
        let text = format(&source, "A.kt", &config).unwrap();
        assert!(!text.contains('{'), "{text}");
        assert_eq!(format(&text, "A.kt", &config).unwrap(), text);
    }
}

#[test]
fn a_comment_behind_the_line_above_does_not_hold_an_import() {
    assert_eq!(
        formatted("import a.A // why A\nimport a.Unused\nimport b.D\n\nval x = A + D\n"),
        "import a.A // why A\nimport b.D\n\nval x = A + D\n"
    );
    assert_eq!(
        formatted("package p // about p\n\nimport b.C\nimport a.D\n\nval x = C + D\n"),
        "package p // about p\n\nimport a.D\nimport b.C\n\nval x = C + D\n"
    );
}

#[test]
fn the_import_of_a_property_that_a_destructuring_reads_is_kept() {
    let source = "package p\n\nimport x.name\n\nfun f(p: P) {\n    (val name) = p\n}\n";
    assert_eq!(
        rasp_kotlin::format(source, "A.kt", &Config::default()).as_deref(),
        Ok(source)
    );
}

#[test]
fn an_empty_line_at_the_end_of_a_raw_string_stays() {
    let source = "fun a(): String = \"\"\"\nHi\n\n\"\"\".trimIndent()\n\nval  x=1\n";
    let text = broken_by_ktlint(source, "Hi\n\n    \"\"\".trimIndent()\n");
    assert!(text.ends_with("val x = 1\n"), "{text}");
    let value = "fun a(): String = \"\"\"\n${b()}\n\n\"\"\".trimIndent()\n\nval  x=1\n";
    let text = broken_by_ktlint(value, "${b()}\n\n    \"\"\".trimIndent()\n");
    assert!(text.ends_with("val x = 1\n"), "{text}");
    let config = config();
    assert_eq!(
        lint(source, "A.kt", &config).0,
        lint_once(source, "A.kt", &config).0
    );
}

#[test]
fn a_function_without_a_type_keeps_its_body_and_the_others_change() {
    let kept = "fun A.e(): Unit {\n    return f()\n}\n\nfun c() {\n    return d()\n}\n\nfun j(): Any {\n    return@j 1\n}\n";
    let block = |name: &str, value: u8| format!("fun {name}(): Int {{\n    return {value}\n}}\n\n");
    let source = format!("{}{}{kept}", block("a", 1), block("A.b", 2));
    assert_eq!(
        formatted(&source),
        format!("fun a(): Int = 1\n\nfun A.b(): Int = 2\n\n{kept}")
    );
    let (findings, failure) = lint(&source, "A.kt", &config());
    assert!(failure.is_none());
    let bodies = findings
        .iter()
        .filter(|finding| finding.rule.ends_with("function-expression-body"));
    let fixable: Vec<bool> = bodies.map(|finding| finding.fixable).collect();
    assert_eq!(fixable, [true, true, false, false, false]);
}

#[test]
fn a_directive_between_a_literal_and_a_word_leaves_a_space() {
    let inside =
        |entry: &str| format!("fun a(b: Boolean) =\n    when {{\n        {entry}\n    }}\n");
    for literal in ["0x4L", "1.5", "'c'", "\"d\""] {
        for space in ["", " "] {
            let source = inside(&format!(
                "b -> {literal}{space}/* ktlint-enable */else -> {literal}"
            ));
            let once = format_once(&source, "A.kt", &config()).unwrap();
            assert!(once.contains(&format!("{literal}else")), "{once}");
            let text = formatted(&source);
            assert!(
                text.contains(&format!("b -> {literal} else -> {literal}")),
                "{text}"
            );
        }
    }
    let text = formatted("val a = b to/* ktlint-enable */\"c\"\n");
    assert_eq!(text, "val a = b to \"c\"\n");
    let text = formatted("val a = b(/* ktlint-enable */1)\n");
    assert_eq!(text, "val a = b(1)\n");
}
