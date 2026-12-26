#![cfg(feature = "js")]

use std::process::Command;

const REFUSED: &[(&str, &str)] = &[
    ("a.css", ".-1 { a: b }\n"),
    ("a.css", ".-{ a: b }\n"),
    ("a.css", "a:hover .-5 b { a: b }\n"),
    ("a.css", "a { .-1; }\n"),
    ("a.css", ".a:not(.-1) { a: b }\n"),
    ("a.css", "@supports selector(.-1) { a { b: c } }\n"),
    ("a.less", ".-1 { a: b }\n"),
    ("a.less", "a { b: .-1 }\n"),
    ("a.less", "a { .-1(); }\n"),
    ("a.less", ".-@{b} { a: b }\n"),
    ("a.scss", ".-1 { a: b }\n"),
    ("a.css", ":\u{e9}.-\n"),
    ("a.css", ":e.-;"),
    ("a.css", "a:is(.-) { b: c }"),
    ("a.css", "a{b:c.-;d:e .-{}}"),
    ("a.scss", ":child():nth-child(+-{"),
];

const FORMATTED: &[(&str, &str, &str)] = &[
    (
        "a.css",
        "a:nth-child(+-n){b:c}",
        "a:nth-child(+-n) {\n  b: c;\n}\n",
    ),
    (
        "a.css",
        "/* :nth-child(+-1) */a{b:\":nth-child(+-1)\"}",
        "/* :nth-child(+-1) */\na {\n  b: \":nth-child(+-1)\";\n}\n",
    ),
    (
        "a.scss",
        "a{width:1px\\9;@include foo(+-$x)}",
        "a {\n  width: 1px\\9;\n  @include foo(+-$x);\n}\n",
    ),
    (
        "a.scss",
        "a:hover .a\\.b{@include foo(+-1px)}",
        "a:hover .a\\.b {\n  @include foo(+-1px);\n}\n",
    ),
    (
        "a.scss",
        "a{b:\"\\201c\";@if (+-$x){c:d}}",
        "a {\n  b: \"\\201c\";\n  @if (+-$x) {\n    c: d;\n  }\n}\n",
    ),
    (
        "a.scss",
        ":/**/nth-child(+-1){b:c}",
        ":/**/nth-child(+-1) {\n  b: c;\n}\n",
    ),
    (
        "a.scss",
        "a:nth-child(/*/*/+-1){b:c}",
        "a:nth-child(/*/*/+-1) {\n  b: c;\n}\n",
    ),
    (
        "a.scss",
        "/*/\"*/a /deep/ b{c:d}",
        "/*/\"*/\na /deep/ b {\n  c: d;\n}\n",
    ),
    (
        "a.css",
        "a{@include nth-child(+-1)}",
        "a {\n  @include nth-child(+-1);\n}\n",
    ),
    (
        "a.css",
        "a:nth-child(+-1){b:c}",
        "a:nth-child(+-1) {\n  b: c;\n}\n",
    ),
    (
        "a.less",
        "a:nth-child(+-1){b:c}",
        "a:nth-child(+-1) {\n  b: c;\n}\n",
    ),
    (
        "a.scss",
        "a{@include nth-child(+-$x);b:nth-child(+-1px)}",
        "a {\n  @include nth-child(+-$x);\n  b: nth-child(+-1px);\n}\n",
    ),
    (
        "a.css",
        "a:nth\\-child(+-1){b:c}",
        "a:nth\\-child(+-1) {\n  b: c;\n}\n",
    ),
    (
        "a.css",
        "a:\\6e th-col(+-1){b:c}",
        "a:\\6e th-col(+-1) {\n  b: c;\n}\n",
    ),
    (
        "a.scss",
        "a:nth-child(+-#{$n}){b:c}",
        "a:nth-child(+-#{$n}) {\n  b: c;\n}\n",
    ),
    (
        "a.css",
        "a{b:url(x/*.png)}a:nth-child(+-1){b:c}",
        "a {\n  b: url(x/*.png);\n}\na:nth-child(+-1) {\n  b: c;\n}\n",
    ),
    (
        "a.scss",
        "a{b:\"#{'\"'}\"}a:nth-child(+-1){b:c}",
        "a {\n  b: \"#{'\"'}\";\n}\na:nth-child(+-1) {\n  b: c;\n}\n",
    ),
    (
        "a.scss",
        "// a:nth-child(+-1)\na{b:c}",
        "// a:nth-child(+-1)\na {\n  b: c;\n}\n",
    ),
    ("a.css", ".-a{b:c}", ".-a {\n  b: c;\n}\n"),
    ("a.css", ".--1{b:c}", ".--1 {\n  b: c;\n}\n"),
    ("a.css", ".-\\61 b{b:c}", ".-\\61 b {\n  b: c;\n}\n"),
    ("a.css", ".mt-\\.-1{b:c}", ".mt-\\.-1 {\n  b: c;\n}\n"),
    (
        "a.css",
        "/* .-1 { */a{b:\".-1 {\"}",
        "/* .-1 { */\na {\n  b: \".-1 {\";\n}\n",
    ),
    (
        "a.css",
        "a{b:url(c.-1.png)}",
        "a {\n  b: url(c.-1.png);\n}\n",
    ),
    (
        "a.css",
        "a{b:url( \"c.-1.png\")}",
        "a {\n  b: url(\"c.-1.png\");\n}\n",
    ),
    (
        "a.less",
        "// .-1 {\na{b:url(c.-1.png)}",
        "// .-1 {\na {\n  b: url(c.-1.png);\n}\n",
    ),
    (
        "a.css",
        "a{b:c.-;d:e .-1 .-;*f:g1.-}",
        "a {\n  b: c.-;\n  d: e .-1 .-;\n  *f: g1.-;\n}\n",
    ),
    (
        "a.css",
        "a{b:1.-2;c:-3.-4 d.-5;e:--6.-7;f:g|8.-,h&9.-}",
        "a {\n  b: 1.-2;\n  c: -3.-4 d.-5;\n  e: --6.-7;\n  f: g|8.-, h&9.-;\n}\n",
    ),
    (
        "a.css",
        "@page{b:c.-/**/;--x:.-}",
        "@page {\n  b: c.- /**/;\n  --x: .-;\n}\n",
    ),
];

fn rasp(name: &str, source: &str) -> (Option<i32>, String, String) {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let file = dir.path().join(name);
    let sound = dir.path().join("sound.css");
    std::fs::write(&file, source).unwrap_or_else(|error| panic!("{error}"));
    std::fs::write(&sound, "a{b:c;}").unwrap_or_else(|error| panic!("{error}"));
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "."])
        .current_dir(dir.path())
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    let read = |path| std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{error}"));
    (output.status.code(), read(&file), read(&sound))
}

#[test]
fn a_class_name_that_cannot_be_read_fails_its_file_only() {
    for (name, source) in REFUSED {
        assert_eq!(
            rasp(name, source),
            (
                Some(2),
                (*source).to_owned(),
                "a {\n  b: c;\n}\n".to_owned()
            ),
            "{name}: {source}"
        );
    }
}

#[test]
fn hyphens_that_are_no_class_name_are_formatted() {
    for (name, source, formatted) in FORMATTED {
        let (code, text, _) = rasp(name, source);
        assert_eq!(
            (code, text.as_str()),
            (Some(0), *formatted),
            "{name}: {source}"
        );
    }
}

#[test]
fn a_class_name_behind_a_url_that_cannot_be_read_is_no_crash() {
    for (name, source, expected) in [
        ("a.css", "a{@m url({ab.-,)--x;b:c}", None),
        ("a.less", "a{.url(.-1)}", None),
        ("a.less", "#url(.-)", None),
        ("a.less", "a{b:$url(.-1)}", None),
        ("a.less", "a{url(.-1))}", None),
        ("a.less", "a\\{url(.-)", Some("a\\{url(.-);\n")),
        (
            "a.less",
            "a{b:\\26 url(.-)}",
            Some("a {\n  b: \\26 url(.-);\n}\n"),
        ),
        (
            "a.less",
            "@media url(.-1){}",
            Some("@media url(.-1) {\n}\n"),
        ),
        (
            "a.less",
            "a{b:c(`\"`.-1);d:\"e\"}",
            Some("a {\n  b: c(`\"`.-1);\n  d: \"e\";\n}\n"),
        ),
    ] {
        let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
        let file = dir.path().join(name);
        std::fs::write(&file, source).unwrap_or_else(|error| panic!("{error}"));
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", name])
            .current_dir(dir.path())
            .output()
            .unwrap_or_else(|error| panic!("{error}"));
        let said = String::from_utf8_lossy(&[output.stdout, output.stderr].concat()).into_owned();
        assert!(!said.contains("crashed"), "{source}: {said}");
        let text = std::fs::read_to_string(&file).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(text, expected.unwrap_or(source), "{said}");
        let code = if expected.is_some() { 0 } else { 2 };
        assert_eq!(output.status.code(), Some(code), "{source}: {said}");
        assert_eq!(
            said.contains("Syntax error"),
            expected.is_none(),
            "{source}: {said}"
        );
    }
}
