#![cfg(feature = "js")]

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};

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
    for (args, code) in [(&["fmt", "--check"][..], 2), (&["fmt"], 0)] {
        let output = rasp(root, args);
        let shown = String::from_utf8_lossy(&output.stdout).into_owned()
            + &String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(code), "{args:?} {shown}");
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
fn a_graphql_file_of_only_comments_counts_as_skipped_and_fails_a_check() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join("seed.gql"), "# a\n").unwrap();
    let output = rasp(root, &["fmt", "--check", "--output-format", "json"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let skipped = &report["skipped"][0];
    assert_eq!(skipped["path"], "seed.gql", "{report}");
    assert_eq!(skipped["reason"], "holds only comments", "{report}");
    let output = rasp(root, &["fmt", "--check", "--strict"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
}

#[test]
fn a_graphql_file_of_only_comments_comes_back_unchanged_through_stdin() {
    let dir = tempfile::tempdir().unwrap();
    let text = "# a\r\n\r\n\r\n  # b";
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--stdin-filename", "seed.gql", "-"])
        .current_dir(dir.path())
        .env("RASP_NO_CACHE", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), text);
    let told = String::from_utf8_lossy(&output.stderr);
    assert!(told.contains("seed.gql holds only comments"), "{told}");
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
fn a_graphql_file_with_more_than_comments_that_does_not_parse_still_fails() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for text in ["# a\nquery {\n", "# a\n\u{a0}\n", "# a\n\u{c}\n"] {
        std::fs::write(root.join("open.gql"), text).unwrap();
        let output = rasp(root, &["fmt", "--check"]);
        assert_eq!(output.status.code(), Some(2), "{text:?} {output:?}");
        assert_eq!(
            std::fs::read_to_string(root.join("open.gql")).unwrap(),
            text
        );
    }
}
