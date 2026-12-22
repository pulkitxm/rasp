use rasp_kotlin::{Config, format, format_once, lint};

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

#[test]
fn the_reason_behind_a_directive_is_kept() {
    let note = "// ktlint-disable max-line-length because the link is long";
    let source = format!("fun  a() = 1 {note}\n");
    broken_by_ktlint(&source, note);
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
    let source = "expect class A {\n    class B()\n}\n";
    let once = format_once(source, "A.kt", &config()).unwrap();
    if once != source {
        assert!(format(source, "A.kt", &config()).is_err());
    }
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
