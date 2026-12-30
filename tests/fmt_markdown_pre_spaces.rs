#![cfg(feature = "js")]

use std::process::Command;

fn formatted(source: &str) -> String {
    let project = tempfile::tempdir().unwrap();
    let path = project.path().join("a.md");
    std::fs::write(&path, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--no-cache", "a.md"])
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
fn a_pre_inside_a_line_shows_its_spaces() {
    let table = "\
| Name | Type                                                  |
| ---- | ----------------------------------------------------- |
| a    | <pre>object({<br>    a  = b<br>    bc = d<br>})</pre> |
";
    for source in [
        "A <pre>a   b</pre> c.\n",
        "A <PRE class=\"x\">a   b</PRE> c.\n",
        table,
    ] {
        assert_eq!(formatted(source), source, "{source:?}");
    }
}

#[test]
fn spaces_behind_a_pre_and_in_other_tags_are_joined() {
    for (source, expected) in [
        ("A <pre>a</pre> b   c.\n", "A <pre>a</pre> b c.\n"),
        ("A <prefix>a   b</prefix>.\n", "A <prefix>a b</prefix>.\n"),
        ("A <b>a   b</b>.\n", "A <b>a b</b>.\n"),
    ] {
        assert_eq!(formatted(source), expected, "{source:?}");
    }
}
