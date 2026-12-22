#![cfg(feature = "js")]

use std::path::Path;
use std::process::Command;

const NAME: &str = "guide.md";

const CASES: &[(&str, &str, &str)] = &[
    ("{}", "::: a\n> b\n\n:::\n", "::: a\n\n> b\n\n:::\n"),
    (
        "{}",
        "::: a\n```js\nb();\n```\n:::\n",
        "::: a\n\n```js\nb();\n```\n\n:::\n",
    ),
    (
        "{}",
        "::: a\n- b\n- c\n\n:::\n",
        "::: a\n\n- b\n- c\n\n:::\n",
    ),
    ("{}", "::: a\n1. b\n\n:::\n", "::: a\n\n1. b\n\n:::\n"),
    ("{}", "::: a\n# B\n:::\n", "::: a\n\n# B\n\n:::\n"),
    (
        "{}",
        "::: a\n| b   |\n| --- |\n| c   |\n\n:::\n",
        "::: a\n\n| b   |\n| --- |\n| c   |\n\n:::\n",
    ),
    ("{}", "::: a\n***\n:::\n", "::: a\n\n---\n\n:::\n"),
    ("{}", "::: a\nText.\n:::\n", "::: a\nText.\n:::\n"),
    ("{}", "::: a\n\nText.\n\n:::\n", "::: a\n\nText.\n\n:::\n"),
    ("{}", "::: a\n<p>b</p>\n\n:::\n", "::: a\n<p>b</p>\n\n:::\n"),
    (
        "{}",
        "::: a\n$$\nb\n$$\n:::\n",
        "::: a\n\n$$\nb\n$$\n\n:::\n",
    ),
    (
        "{}",
        "::: a\n\n:::: b\nText.\n\n```js\nc();\n```\n::::\n\n:::\n",
        "::: a\n\n:::: b\nText.\n\n```js\nc();\n```\n\n::::\n\n:::\n",
    ),
];

const KEPT: &[(&str, &str)] = &[
    ("{}", "::: a\n\n> b\n:::\n"),
    ("{}", "::: a\n2. b\n\n:::\n"),
    ("{}", "::: a\n    b\n:::\n"),
];

fn rasp(root: &Path) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--no-cache", NAME])
        .current_dir(root)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    std::fs::read_to_string(root.join(NAME)).unwrap()
}

fn assert_formats(config: &str, source: &str, expected: &str) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join(".prettierrc"), config).unwrap();
    std::fs::write(root.join(NAME), source).unwrap();
    assert_eq!(rasp(root), expected, "{source}");
    assert_eq!(rasp(root), expected, "second run of {source}");
}

#[test]
fn a_block_next_to_a_directive_line_gets_an_empty_line() {
    for (config, source, expected) in CASES {
        assert_formats(config, source, expected);
    }
}

#[test]
fn a_block_next_to_a_directive_line_gets_an_empty_line_only_where_the_meaning_stays() {
    for (config, source) in KEPT {
        assert_formats(config, source, source);
    }
}
