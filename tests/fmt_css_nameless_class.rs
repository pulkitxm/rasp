#![cfg(feature = "js")]

use std::process::Command;

fn format_as(name: &str, source: &str) -> (Option<i32>, String, String) {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    std::fs::create_dir_all(dir.path().join(".git")).unwrap_or_else(|error| panic!("{error}"));
    let path = dir.path().join(name);
    std::fs::write(&path, source).unwrap_or_else(|error| panic!("{error}"));
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("fmt")
        .current_dir(dir.path())
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    let after = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{error}"));
    let messages = [output.stdout, output.stderr].concat();
    (
        output.status.code(),
        after,
        String::from_utf8_lossy(&messages).into_owned(),
    )
}

fn assert_refused(name: &str, source: &str) {
    let (code, after, messages) = format_as(name, source);
    assert_eq!(code, Some(2), "{source:?}: {messages}");
    assert!(messages.contains("Syntax error"), "{source:?}: {messages}");
    assert_eq!(after, source);
}

fn assert_formats_once(name: &str, source: &str, expected: &str) {
    let (code, after, messages) = format_as(name, source);
    assert_eq!(code, Some(0), "{source:?}: {messages}");
    assert_eq!(after, expected);
    assert_eq!(format_as(name, expected).1, expected);
}

#[test]
fn a_class_without_a_name_is_a_syntax_error() {
    for source in [
        ":red.- ",
        ":/**/red.- ",
        "a::before.-1{}",
        "é:é.-\r\n{}",
        "\u{feff}a:b .-\n{}\n",
        "a{@m url(;.-1\\;b:c}",
    ] {
        assert_refused("input.css", source);
    }
    for source in [
        "a{.url(.-1)}",
        "#url(.-)",
        "a{b:$url(.-1)}",
        "a{url(.-1))}",
        "a\\{url(.-)",
        "a{b:\\26 url(.-)}",
        "a{b:c.-\\",
        "@media url(.-1){}",
        "a{b:c(`\"`.-1);d:\"e\"}",
    ] {
        assert_refused("input.less", source);
    }
}

#[test]
fn a_value_keeps_a_dot_before_a_lone_hyphen() {
    for (value, expected) in [
        ("auto .-5px", "auto .-5px"),
        ("c .- d", "c .- d"),
        ("calc(1px*.-5)", "calc(1px * .-5)"),
        ("-5px .-5px", "-5px .-5px"),
        ("calc(100% - 1.-5px)", "calc(100% - 1.-5px)"),
        ("c&1.-", "c&1.-"),
        ("é.-1", "é.-1"),
        ("\\(1.-2", "\\(1.-2"),
        ("\\26 1.-2", "\\26 1.-2"),
        ("src-url(a.-1)", "src-url(a.-1)"),
        (
            "url(\"x.-1\") .-1 \".-2\" url(z.-4)",
            "url(\"x.-1\") .-1 \".-2\" url(z.-4)",
        ),
    ] {
        assert_formats_once(
            "input.css",
            &format!("a{{b:{value}}}"),
            &format!("a {{\n  b: {expected};\n}}\n"),
        );
    }
    assert_formats_once(
        "input.css",
        "a{\r\n--v:v1.-2;c:d}",
        "a {\n  --v: v1.-2;\n  c: d;\n}\n",
    );
}

#[test]
fn names_strings_and_urls_with_a_dot_and_a_hyphen_still_format() {
    let source =
        "a:hover.-b,\na::before.-é {\n  content: \".-\";\n  c: url(a.-) url(5.-3 1.-2);\n}\n";
    assert_formats_once("input.css", source, source);
    let source = "@supports (b: url(a b.-1)) {\n  a {\n    b: c;\n  }\n}\n";
    assert_formats_once("input.css", source, source);
    let source = "a {\n  b: url(5.-3 1.-2);\n  c: `\".-\"`;\n}\n";
    assert_formats_once("input.less", source, source);
}

#[test]
fn an_at_rule_keeps_a_broken_url() {
    for name in ["input.css", "input.less"] {
        assert_formats_once(name, "@m url(b.-1(c));", "@m url(b.-1(c));\n");
        assert_formats_once(name, "@m url(a .-é .-1", "@m url(a .-é .-1;\n");
    }
    let source = "@import url(a;b.-1.css);\n@namespace a url(b.-é.-2);\n";
    assert_formats_once("input.css", source, source);
    assert_refused("input.css", "a{@m url({ab.-,)--x;b:c}");
    for source in ["@m url(b.-1\"\n", "@m url(.-\"\"@{ab"] {
        assert_refused("input.less", source);
    }
}
