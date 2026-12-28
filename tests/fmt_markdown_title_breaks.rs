#![cfg(feature = "js")]

use std::io::Write as _;
use std::process::{Command, Stdio};

fn formatted(source: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--stdin-filepath", "input.md"])
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(source.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn an_escaped_line_break_in_a_title_opens_no_block() {
    let source = "\
[prompt]: /1 \"main&#10;> \"
[next]: /2

[next] ![prompt] [inline](/3 \"a&#10;&#10;# b\")
";
    assert_eq!(formatted(source), source);
}

#[test]
fn a_written_line_break_in_a_title_stays_one() {
    let source = "[a](/1 \"one\ntwo\")\n\n[b]: /2 \"three\nfour\"\n";
    assert_eq!(formatted(source), source);
    let windows = source.replace('\n', "\r\n");
    assert_eq!(formatted(&windows).replace("\r\n", "\n"), source);
}
