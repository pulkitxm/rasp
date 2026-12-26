#![cfg(feature = "js")]

use std::path::Path;
use std::process::Command;

const CASES: &[(&str, &str, &str)] = &[
    (
        "variable.less",
        "// prettier-ignore\n@a:   1 // c\n;\n@b:   2;\n",
        "// prettier-ignore\n@a:   1 // c\n;\n@b: 2;\n",
    ),
    (
        "variable.scss",
        "// prettier-ignore\n$a:   1 // c\n;\n\n\n$b:   2;\n",
        "// prettier-ignore\n$a:   1 // c\n;\n\n$b: 2;\n",
    ),
    (
        "two-comments.scss",
        "// prettier-ignore\n$a:   1 // c\n  /* d */ // e\n  ; // f\n$b:   2;\n",
        "// prettier-ignore\n$a:   1 // c\n  /* d */ // e\n  ; // f\n$b: 2;\n",
    ),
    (
        "last-declaration.scss",
        ".a {\n  // prettier-ignore\n  b:   c // c\n  ;\n}\n",
        ".a {\n  // prettier-ignore\n  b:   c // c\n  ;\n}\n",
    ),
    (
        "file-end.scss",
        "/* prettier-ignore */\n@layer a,   b // c\n;",
        "/* prettier-ignore */\n@layer a,   b // c\n;\n",
    ),
    (
        "without-semicolon.scss",
        ".a {\n  // prettier-ignore\n  b:   c // c\n}\n.d {\n  e:   f;\n}\n",
        ".a {\n  // prettier-ignore\n  b:   c // c\n}\n.d {\n  e: f;\n}\n",
    ),
    (
        "block-comment.css",
        "a {\n  /* prettier-ignore */\n  b:   c /* c */ ;\n  d:   e;\n}\n",
        "a {\n  /* prettier-ignore */\n  b:   c /* c */ ;\n  d: e;\n}\n",
    ),
    (
        "windows.less",
        "// prettier-ignore\r\n@a:   1 // \u{e9}\r\n;\r\n@b:   2;\r\n",
        "// prettier-ignore\n@a:   1 // \u{e9}\n;\n@b: 2;\n",
    ),
    (
        "next-ignored.css",
        "/* prettier-ignore */\n.a   {b:c}\n\n/* prettier-ignore */\n.d   {e:f}\n",
        "/* prettier-ignore */\n.a   {b:c}\n\n/* prettier-ignore */\n.d   {e:f}\n",
    ),
    (
        "next-ignored.scss",
        "@include  m{a:b}\n// prettier-ignore\n$a:   1\n/* c */;\n// prettier-ignore\n@include  m{a:b}\n\n\n// d\n  // prettier-ignore\n$b:   2;\n",
        "@include m {\n  a: b;\n}\n// prettier-ignore\n$a:   1\n/* c */;\n// prettier-ignore\n@include  m{a:b}\n\n// d\n// prettier-ignore\n$b:   2;\n",
    ),
    (
        "next-ignored.less",
        "// prettier-ignore\n@d:   {a:b}\n  // c\n;\n// prettier-ignore\n@e:   1;\n",
        "// prettier-ignore\n@d:   {a:b}\n// c\n// prettier-ignore\n@e:   1;\n",
    ),
    (
        "comments-behind.css",
        "a {\n  /* prettier-ignore */\n  b:   c   /* c */\n}\n",
        "a {\n  /* prettier-ignore */\n  b:   c /* c */\n}\n",
    ),
    (
        "block.scss",
        ".a {\n  // prettier-ignore\n  @include  m{a:b} // c\n  ;\n}\n",
        ".a {\n  // prettier-ignore\n  @include  m{a:b} // c\n}\n",
    ),
    (
        "nested-properties.scss",
        "// prettier-ignore\nfont:   {family:a} // c\n;\n// prettier-ignore\n$b:   2;\n",
        "// prettier-ignore\nfont:   {family:a} // c\n// prettier-ignore\n$b:   2;\n",
    ),
];

fn format(folder: &Path) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--no-cache"])
        .current_dir(folder)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}

#[test]
fn an_ignored_statement_ends_behind_its_semicolon_and_keeps_no_later_comment() {
    let project = tempfile::tempdir().unwrap();
    for (name, source, _) in CASES {
        std::fs::write(project.path().join(name), source).unwrap();
    }
    for run in ["first", "second"] {
        format(project.path());
        for (name, _, expected) in CASES {
            assert_eq!(
                std::fs::read_to_string(project.path().join(name)).unwrap(),
                *expected,
                "{run} run of {name}"
            );
        }
    }
}
