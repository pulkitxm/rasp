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
fn an_ignored_statement_keeps_the_semicolon_behind_a_line_comment() {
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
