#![cfg(feature = "js")]

use std::path::Path;
use std::process::{Command, Output};

fn rasp(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap()
}

#[test]
fn a_graphql_file_of_only_comments_is_left_alone_with_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    let files = [
        (
            "seed.gql",
            "# mutation {\n#   a: add(id: 1)\n\n#   b: add(id: 2)\n# ",
        ),
        ("windows.graphql", "#one\r\n\r\n  # two\r\n"),
        ("mark.graphqls", "\u{feff}# \u{e9}\n"),
    ];
    for (name, text) in files {
        std::fs::write(root.join(name), text).unwrap();
    }
    for args in [&["fmt", "--check"][..], &["fmt"]] {
        let output = rasp(root, args);
        let shown = String::from_utf8_lossy(&output.stdout).into_owned()
            + &String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "{args:?} {shown}");
        for (name, text) in files {
            assert!(
                shown.contains(&format!(
                    "{name} holds only comments, so it was left unformatted"
                )),
                "{shown}"
            );
            assert_eq!(std::fs::read_to_string(root.join(name)).unwrap(), text);
        }
    }
}

#[test]
fn a_graphql_file_of_only_comments_is_named_as_skipped_and_fails_a_strict_run() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join("seed.gql"), "# a\n").unwrap();
    let output = rasp(root, &["fmt", "--check", "--output-format", "json"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["skipped"][0]["path"], "seed.gql", "{report}");
    assert_eq!(report["skipped"][0]["reason"], "holds only comments");
    let strict = rasp(root, &["fmt", "--check", "--strict"]);
    assert_eq!(strict.status.code(), Some(2), "{strict:?}");
}

#[test]
fn a_graphql_file_of_only_comments_is_formatted_as_biome_does() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join("biome.json"), "{ \"root\": true }\n").unwrap();
    std::fs::write(root.join("seed.gql"), "# a\n\n\n\n  # b   \n").unwrap();
    let output = rasp(root, &["fmt"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let text = std::fs::read_to_string(root.join("seed.gql")).unwrap();
    assert_eq!(text, "# a\n\n# b\n");
}

#[test]
fn a_definition_after_a_comment_that_a_carriage_return_ends_is_formatted() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join("old.graphql"), "# a\rtype Q { a: Int }\r").unwrap();
    let output = rasp(root, &["fmt"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let text = std::fs::read_to_string(root.join("old.graphql")).unwrap();
    assert_eq!(text, "# a\ntype Q {\n  a: Int\n}\n");
}

#[test]
fn a_space_that_graphql_does_not_know_before_a_comment_still_fails() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for text in ["# a\n\u{3000}# b\n", "\u{a0}# a\n"] {
        std::fs::write(root.join("wide.graphql"), text).unwrap();
        for args in [&["fmt", "--check"][..], &["fmt"]] {
            let output = rasp(root, args);
            assert_eq!(output.status.code(), Some(2), "{text:?} {output:?}");
        }
        let kept = std::fs::read_to_string(root.join("wide.graphql")).unwrap();
        assert_eq!(kept, text);
    }
}

#[test]
fn a_graphql_file_that_ends_too_early_still_fails() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    let text = "# a\nquery {\n";
    std::fs::write(root.join("open.gql"), text).unwrap();
    let output = rasp(root, &["fmt", "--check"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert_eq!(
        std::fs::read_to_string(root.join("open.gql")).unwrap(),
        text
    );
}
