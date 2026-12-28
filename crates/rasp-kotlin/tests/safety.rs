#![expect(clippy::unwrap_used, reason = "a helper stops at the first surprise")]

use rasp_kotlin::{Config, format, format_once, lint, lint_once};

fn config(properties: &[(&str, &str)]) -> Config {
    Config::from_properties(
        properties
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
    )
}

fn refused(source: &str, properties: &[(&str, &str)]) {
    let config = config(properties);
    assert_ne!(format_once(source, "A.kt", &config).unwrap(), source);
    assert!(format(source, "A.kt", &config).is_err());
}

#[test]
fn an_annotation_is_not_dropped() {
    let source = "@[Z(\"x\")Y]\nclass A\n\nval  b = 1\n";
    let config = config(&[("ktlint_experimental", "enabled")]);
    let once = format_once(source, "A.kt", &config).unwrap();
    assert!(!once.contains("@[Z(\"x\")Y]"), "{once}");
    let text = format(source, "A.kt", &config).unwrap();
    assert_eq!(text, "@[Z(\"x\")Y]\nclass A\n\nval b = 1\n");
}

#[test]
fn a_joined_import_is_left_apart() {
    let source = "package a\n\nimport b.B\nimport b.C;class X : B()\n";
    let config = config(&[
        ("ktlint_standard", "disabled"),
        ("ktlint_standard_no-unused-imports", "enabled"),
    ]);
    assert!(
        format_once(source, "A.kt", &config)
            .unwrap()
            .contains("Bclass")
    );
    assert_eq!(format(source, "A.kt", &config).unwrap(), source);
}

#[test]
fn rules_that_undo_each_other_still_give_one_result() {
    let config = config(&[("max_line_length", "55")]);
    let source = "fun a() {\n    items.forEach { (name: String, second: List<Pair<Long, Long>>) ->\n        println()\n    }\n}\n";
    let first = format_once(source, "A.kt", &config).unwrap();
    let second = format_once(&first, "A.kt", &config).unwrap();
    assert_ne!(first, second);
    assert_eq!(format_once(&second, "A.kt", &config).unwrap(), first);
    let settled = format(source, "A.kt", &config).unwrap();
    assert_eq!(format(&settled, "A.kt", &config).unwrap(), settled);
}

#[test]
fn an_invalid_file_is_refused_with_its_position() {
    let error = format("fun main( {\n", "A.kt", &config(&[])).unwrap_err();
    assert_eq!((error.line, error.column), (1, 10));
}

#[test]
fn an_invalid_indent_size_is_refused() {
    for value in ["0", "-1", "abc"] {
        let error = format("val a=1\n", "A.kt", &config(&[("indent_size", value)])).unwrap_err();
        assert!(error.message.contains(value), "{}", error.message);
    }
    for value in ["tab", "unset", "2"] {
        assert_eq!(
            format("val a=1\n", "A.kt", &config(&[("indent_size", value)])).unwrap(),
            "val a = 1\n"
        );
    }
}

#[test]
fn an_operator_and_a_margin_at_the_start_of_a_line_are_kept() {
    let config = config(&[("ktlint_experimental", "enabled")]);
    for source in [
        "fun f(x: Int) =\n    when (x) {\n        1 -> a\n            || b\n        2 -> {\n            true\n        }\n        else -> false\n    }\n",
        "fun f(x: Int) =\n    when (x) {\n        1 -> \"\"\"\n            |line\n            \"\"\".trimIndent()\n        2 -> {\n            \"a\"\n        }\n        else -> \"b\"\n    }\n",
    ] {
        let bars = |text: &str| text.matches('|').count();
        let once = format_once(source, "A.kt", &config).unwrap();
        assert!(bars(&once) < bars(source), "{once}");
        let kept = format(source, "A.kt", &config).unwrap();
        assert_eq!(bars(&kept), bars(source), "{kept}");
        assert_eq!(format(&kept, "A.kt", &config).unwrap(), kept);
    }
}

#[test]
fn a_comment_before_a_catch_keeps_its_line() {
    let source = "fun f() {\n    try {\n        g()\n    }\n    // Why\n    catch (e: Exception) {\n        h()\n    }\n}\n";
    assert_eq!(format(source, "A.kt", &config(&[])).unwrap(), source);
}

#[test]
fn a_comment_does_not_swallow_an_expression_body() {
    let config = config(&[]);
    let source = "fun f() // Why\n    = 1\n";
    let raw = format_once(source, "A.kt", &config).unwrap();
    assert!(raw.contains("// Why ="), "{raw}");
    let wanted = "fun f() =\n    // Why\n    1\n";
    assert_eq!(format(source, "A.kt", &config).unwrap(), wanted);
    assert_eq!(format(wanted, "A.kt", &config).unwrap(), wanted);
}

#[test]
fn harmless_moves_are_accepted() {
    let config = config(&[]);
    for (source, wanted) in [
        (
            "class A(\n    val a: Int,\n) : I, B(a)\n",
            "class A(\n    val a: Int,\n) : B(a),\n    I\n",
        ),
        (
            "fun f(a: Any) {\n    val b = @Suppress(\"A\") a as Int\n}\n",
            "fun f(a: Any) {\n    val b =\n        @Suppress(\"A\")\n        a as Int\n}\n",
        ),
    ] {
        assert_eq!(format(source, "A.kt", &config).unwrap(), wanted);
    }
}

#[test]
fn an_invalid_count_is_refused_when_its_rule_runs() {
    let name =
        "ktlint_function_signature_rule_force_multiline_when_parameter_count_greater_or_equal_than";
    let error = format("val a=1\n", "A.kt", &config(&[(name, "many")])).unwrap_err();
    assert!(error.message.contains(name) && error.message.contains("many"));
    let disabled = [
        (name, "many"),
        ("ktlint_standard_function-signature", "disabled"),
    ];
    assert_eq!(
        format("val a=1\n", "A.kt", &config(&disabled)).unwrap(),
        "val a = 1\n"
    );
}

#[test]
fn a_repeated_finding_is_given_once() {
    let source = "val a =\n    \"\"\"\n  b\n  c\n  d\n    \"\"\".trimIndent()\n";
    let config = config(&[]);
    let (repeated, _) = lint_once(source, "A.kt", &config);
    let (found, failure) = lint(source, "A.kt", &config);
    assert!(failure.is_none() && repeated.len() > found.len());
    for finding in repeated {
        assert_eq!(found.iter().filter(|other| **other == finding).count(), 1);
    }
}

#[test]
fn a_file_of_blank_lines_stays_blank() {
    for path in ["A.kt", "a.kts"] {
        let text = format(" \n\n\n", path, &config(&[])).unwrap();
        assert!(text.trim().is_empty() && !text.contains(' '), "{text:?}");
    }
}

#[test]
fn a_semicolon_before_an_accessor_goes_when_the_accessor_moves_down() {
    let config = config(&[]);
    let formatted = |source: &str| format(source, "A.kt", &config).unwrap();
    let accessor = "var a = 1\n    private set\n";
    assert_eq!(formatted("var a = 1; private set\n"), accessor);
    assert_eq!(formatted("var a = 1 ; private set\n"), accessor);
    let both = "var a: Int = 1\n    get() = field\n    set(value) {}\n";
    assert_eq!(
        formatted("var a: Int = 1; get() = field; set(value) {}\n"),
        both
    );
    let text = "val a = \"\"\"\n    var b = 1; private set\n    \"\"\"\n";
    assert_eq!(formatted(text), text);
}

#[test]
fn the_semicolon_of_an_empty_else_is_not_dropped() {
    refused("fun a() {\n    if (b) c() else; d()\n}\n", &[]);
}

#[test]
fn a_body_that_is_only_a_comment_is_formatted() {
    for wrapping in ["default", "multiline", "always"] {
        let config = config(&[(
            "ktlint_function_signature_body_expression_wrapping",
            wrapping,
        )]);
        drop(format("fun a(){return/**/1}b(){}", "a.kts", &config).unwrap());
    }
}

#[test]
fn a_directive_before_catch_is_formatted_in_one_run() {
    let source = "fun f() {\n    try {} // ktlint-disable max-line-length\n    catch (e: X) { //\n    }\n}\n";
    let once = format(source, "A.kt", &config(&[])).unwrap();
    assert!(once.contains("@Suppress"), "{once}");
    assert_eq!(format(&once, "A.kt", &config(&[])).unwrap(), once);
}

#[test]
fn a_comment_stays_beside_its_argument_behind_text_of_any_width() {
    let source = "// \u{e9}\u{20ac}\u{1f600}\nfun f() {\n    foo(A, /* b\u{20ac} = */ false,\n        \"\u{1f600}\", /* c = */ 1)\n}\n";
    let wanted = "// \u{e9}\u{20ac}\u{1f600}\nfun f() {\n    foo(\n        A,\n        // b\u{20ac} =\n        false,\n        \"\u{1f600}\",\n        // c =\n        1,\n    )\n}\n";
    let windows = |text: &str| text.replace('\n', "\r\n");
    for (source, wanted, end_of_line) in [
        (source.to_owned(), wanted.to_owned(), "lf"),
        (windows(source), windows(wanted), "crlf"),
        (windows(source), windows(wanted), "cr"),
        (
            format!("\u{feff}{source}"),
            format!("\u{feff}{wanted}"),
            "lf",
        ),
        (
            format!("\u{feff}{}", windows(source)),
            format!("\u{feff}{}", windows(wanted)),
            "crlf",
        ),
    ] {
        let config = config(&[("end_of_line", end_of_line)]);
        assert_eq!(format(&source, "A.kt", &config).unwrap(), wanted);
    }
}

#[test]
fn a_list_on_the_only_line_after_a_blank_one_is_measured_as_in_ktlint() {
    let source = format!("\nclass A(b: B, c: C) : D({})", "e, ".repeat(60) + "f");
    let has = |source: &str| {
        let (findings, _) = lint_once(source, "A.kt", &config(&[]));
        let rule = "standard:parameter-list-wrapping";
        findings.iter().any(|finding| finding.rule == rule)
    };
    assert!(!has(&source));
    assert!(!has(&format!("{source}\n")));
    assert!(has(&format!("{source}\nval a = 1\n")));
}

#[test]
fn a_directive_that_covers_part_of_a_file_is_not_moved_to_the_whole_file() {
    let config = config(&[]);
    for source in [
        "import a.A\nimport b.B // ktlint-disable no-multi-spaces\n\nval x = A(B)\n",
        "import a.A\nimport b.B // ktlint-disable\n\nfun f() {\n    /* ktlint-disable */\n    g(A, B)\n}\n",
        "/* ktlint-disable */\nimport a.A\nimport b.B\n/* ktlint-enable */\n\nval x = A(B)\n",
    ] {
        let formatted = format(source, "A.kt", &config).unwrap();
        assert!(!formatted.contains("@file:"), "{formatted}");
        let (findings, failure) = lint(&formatted, "A.kt", &config);
        assert!(failure.is_none(), "{failure:?}");
        assert!(
            findings
                .iter()
                .any(|finding| finding.rule == "internal:ktlint-suppression"),
            "{findings:?}"
        );
    }
    let kept = "import a.A\nimport b.B // ktlint-disable no-multi-spaces\n\nval x = A(B)\n";
    let spaced = kept.replace("val x", "val  x");
    assert_eq!(format(&spaced, "A.kt", &config).unwrap(), kept);
    for whole in [
        "/* ktlint-disable */\nval  x = 1\n/* ktlint-enable */\n",
        "// ktlint-disable\npackage a\n\nval  x = 1\n",
    ] {
        let formatted = format(whole, "A.kt", &config).unwrap();
        assert!(
            formatted.contains("@file:Suppress(\"ktlint\")") && formatted.contains("val  x"),
            "{formatted}"
        );
    }
}

#[test]
fn a_file_named_only_by_its_extension_still_has_its_name_checked() {
    let (findings, failure) = lint("val x = 1\n", ".kt", &config(&[]));
    assert!(failure.is_none(), "{failure:?}");
    assert!(
        findings
            .iter()
            .any(|finding| finding.rule == "standard:filename"),
        "{findings:?}"
    );
}

#[test]
fn a_block_comment_with_a_directive_is_reported_but_not_rewritten() {
    let config = config(&[]);
    let source = "fun f() {\n    /* ktlint-disable no-multi-spaces */\n    g(A,  B)\n    /* ktlint-enable no-multi-spaces */\n    /* why */\n    g(A, B)\n}\n";
    let (findings, failure) = lint(source, "A.kt", &config);
    assert!(failure.is_none(), "{failure:?}");
    let found: Vec<(usize, bool)> = findings
        .iter()
        .filter(|finding| finding.rule == "standard:no-single-line-block-comment")
        .map(|finding| (finding.line, finding.fixable))
        .collect();
    assert_eq!(found, [(2, false), (4, false), (5, true)]);
    let formatted = format(source, "A.kt", &config).unwrap();
    assert!(!formatted.contains("// ktlint-"), "{formatted}");
    assert!(formatted.contains("// why"), "{formatted}");
}

#[test]
fn a_rule_that_crashes_as_in_ktlint_is_named_and_the_others_still_run() {
    let experimental = config(&[("ktlint_experimental", "enabled")]);
    let message = |rule: &str| format!("Internal Error (rule 'standard:{rule}')");
    for source in [
        "@file:A@file:[Y]\n\nval  a = 1\n",
        "class A {\n    @set:[B] @get:A var  a = 1\n}\n",
    ] {
        let (findings, failure) = lint(source, "A.kt", &experimental);
        assert!(!findings.is_empty(), "{source}");
        let rule = message("annotation-ordering");
        assert!(failure.unwrap().message.starts_with(&rule), "{source}");
        let failure = format(source, "A.kt", &experimental).unwrap_err();
        assert!(failure.message.starts_with(&rule), "{source}");
    }
    let source = "class Options(/**/size:Size=Size.ORIGINAL./***/val diskCacheKey:String)";
    let (findings, failure) = lint(source, "A.kt", &config(&[]));
    assert!(!findings.is_empty() && failure.is_none(), "{failure:?}");
    let failure = format(source, "A.kt", &config(&[])).unwrap_err();
    let rule = message("chain-method-continuation");
    assert!(failure.message.starts_with(&rule), "{}", failure.message);
    let source = "` `(){}\n";
    let ignored = config(&[("ktlint_ignore_back_ticked_identifier", "true")]);
    let (findings, failure) = lint(source, "a.kts", &ignored);
    assert!(!findings.is_empty(), "{source}");
    let rule = message("max-line-length");
    assert!(failure.unwrap().message.starts_with(&rule));
    let failure = format(source, "a.kts", &ignored).unwrap_err();
    assert!(failure.message.starts_with(&rule), "{}", failure.message);
    let (_, failure) = lint(source, "a.kts", &config(&[]));
    assert!(failure.is_none(), "{failure:?}");
}
