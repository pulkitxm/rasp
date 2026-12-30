#![cfg(feature = "js")]

use std::process::Command;

fn formatted(source: &str) -> String {
    let project = tempfile::tempdir().unwrap();
    let path = project.path().join("a.yml");
    std::fs::write(&path, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--no-cache", "a.yml"])
        .current_dir(project.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    std::fs::read_to_string(&path).unwrap()
}

#[test]
fn comments_at_the_end_of_brackets_keep_the_empty_line_between_them() {
    for (source, expected) in [
        (
            "v: [\n  1,\n  # b\n\n\n  # c\n  # d\n\n]\n",
            "v: [\n    1,\n    # b\n\n    # c\n    # d\n  ]\n",
        ),
        (
            "v: {\n  a: 1,\n  # b\n\n  # c\n}\n",
            "v: {\n    a: 1,\n    # b\n\n    # c\n  }\n",
        ),
        (
            "v: [\n  1 # a\n\n  # b\n]\n",
            "v: [\n    1, # a\n\n    # b\n  ]\n",
        ),
        (
            "v: {\n  a: 1, # a\n\n  # b\n}\n",
            "v: {\n    a: 1, # a\n\n    # b\n  }\n",
        ),
    ] {
        assert_eq!(formatted(source), expected, "{source:?}");
        assert_eq!(formatted(expected), expected, "second run");
    }
}

#[test]
fn a_comment_behind_a_document_marker_keeps_the_empty_line_below_it() {
    for (source, expected) in [
        ("a: 1\n\n--- # c\n\n\nb: 1\n", "a: 1\n\n--- # c\n\nb: 1\n"),
        (
            "a: 1\n--- # c\n\n# d\nb: 1\n",
            "a: 1\n--- # c\n\n# d\nb: 1\n",
        ),
        ("a: 1\n--- # c\n\ntext\n", "a: 1\n--- # c\n\ntext\n"),
        ("a: 1\n--- # c\nb: 1\n", "a: 1\n--- # c\nb: 1\n"),
        ("a: 1\n---\n\nb: 1\n", "a: 1\n---\nb: 1\n"),
    ] {
        assert_eq!(formatted(source), expected, "{source:?}");
        assert_eq!(formatted(expected), expected, "second run");
    }
}
