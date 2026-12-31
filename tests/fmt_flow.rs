#![cfg(feature = "js")]

use std::path::Path;
use std::process::Command;

const REFUSED: &[(&str, &str)] = &[
    (
        "exact.js",
        "/**\n * @flow strict-local\n * @format\n */\n\ntype A = {| a:string |};\n",
    ),
    ("loose.js", "// @flow\ntype A = ?B & C;\n"),
    ("noflow.js", "// @noflow\nconst a = (b:any);\n"),
    (
        "shebang.js",
        "#!/usr/bin/env node\n/* @flow */\nopaque type A = string;\n",
    ),
    (
        "second-comment.jsx",
        "// Copyright\n\n/**\n * @flow\n */\ntype A = { +a:string };\n",
    ),
];

const FORMATTED: &[(&str, &str, &str)] = &[
    (
        "later.js",
        "// header\nconst a  =  1;\n// see @flow for types\nconst b  =  2;\n",
        "// header\nconst a = 1;\n// see @flow for types\nconst b = 2;\n",
    ),
    (
        "flowtype.js",
        "// @flowtype\nconst a  =  1;\n",
        "// @flowtype\nconst a = 1;\n",
    ),
    (
        "typed.ts",
        "// @flow\nconst a  =  foo<T>(1);\n",
        "// @flow\nconst a = foo<T>(1);\n",
    ),
    (
        "plain.js",
        "// @flow\nconst a  =  {'b': 1, '2': 3};\nconst c = <div>{a}</div>\n",
        "// @flow\nconst a = { b: 1, \"2\": 3 };\nconst c = <div>{a}</div>;\n",
    ),
    (
        "promise.js",
        "/**\n * @flow strict-local\n */\n\nasync function check() {\n  return await new Promise<boolean>(resolve => {\n    resolve(true);\n  });\n}\n",
        "/**\n * @flow strict-local\n */\n\nasync function check() {\n  return await new Promise<boolean>((resolve) => {\n    resolve(true);\n  });\n}\n",
    ),
    (
        "types.js",
        include_str!("fixtures/flow/types.js"),
        include_str!("fixtures/flow/types.expected.js"),
    ),
];

fn write(root: &Path, name: &str, text: &str) {
    std::fs::write(root.join(name), text).unwrap_or_else(|error| panic!("{error}"));
}

fn read(root: &Path, name: &str) -> String {
    std::fs::read_to_string(root.join(name)).unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn files_with_a_flow_pragma_in_the_header_are_refused_and_left_untouched() {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap_or_else(|error| panic!("{error}"));
    for (name, text) in REFUSED {
        write(root, name, text);
    }
    for (name, text, _) in FORMATTED {
        write(root, name, text);
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "."])
        .current_dir(root)
        .env("NO_COLOR", "1")
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.status.code(), Some(2), "{text}");
    for (name, original) in REFUSED {
        assert!(
            text.lines()
                .any(|line| line.contains(name) && line.contains("Flow is only partly supported")),
            "{name}:\n{text}"
        );
        assert_eq!(read(root, name), *original, "{name}");
    }
    assert!(
        text.contains("noflow.js  Flow is only partly supported"),
        "{text}"
    );
    let again = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--check", "plain.js", "promise.js", "types.js"])
        .current_dir(root)
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(again.status.code(), Some(0), "{again:?}");
    for (name, _, expected) in FORMATTED {
        assert_eq!(read(root, name), *expected, "{name}:\n{text}");
    }
}
