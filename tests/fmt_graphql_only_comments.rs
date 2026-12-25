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
        ("old_mac.gql", "# one\r\r# two\r"),
        ("mark.graphqls", "\u{feff}# \u{e9}t\u{e9}\n"),
    ];
    for (name, text) in files {
        std::fs::write(root.join(name), text).unwrap();
    }
    for biome in [false, true] {
        if biome {
            std::fs::write(root.join("biome.json"), "{ \"root\": true }\n").unwrap();
        }
        for args in [&["fmt", "--check"][..], &["fmt"]] {
            let output = rasp(root, args);
            let shown = String::from_utf8_lossy(&output.stdout).into_owned()
                + &String::from_utf8_lossy(&output.stderr);
            assert_eq!(output.status.code(), Some(0), "{biome} {args:?} {shown}");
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
}

#[test]
fn code_after_a_comment_that_ends_with_a_carriage_return_is_formatted() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join("old_mac.gql"), "# note\rquery   {a}\r").unwrap();
    let output = rasp(root, &["fmt"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let text = std::fs::read_to_string(root.join("old_mac.gql")).unwrap();
    assert!(text.contains("query {"), "{text:?}");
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
