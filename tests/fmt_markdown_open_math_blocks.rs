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
fn a_formula_that_closes_behind_its_last_line_gains_no_fence() {
    let source = "a\n\n$$x = 1 \\\\\ny = 2$$\n\nb\n";
    assert_eq!(formatted(source), source);
    assert_eq!(formatted(&format!("{source}\n\n")), source);
    let item = "- a\n\n  $$x\n  y$$\n\nb\n";
    assert_eq!(formatted(item), item);
    assert_eq!(formatted("a\n\n$$\n"), "a\n\n$$\n");
}

#[test]
fn a_closed_formula_keeps_its_fences() {
    let source = "$$\nx = 1\n\n$$\n\n- $$ a\n  b\n  $$\n\n$$\n$$\n";
    assert_eq!(formatted(source), source);
}
