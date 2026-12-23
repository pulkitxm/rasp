#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::{Command, Output};

const BUF: &str = r#"#!/bin/sh
case "$1" in
  -u) echo different; exit 1 ;;
  format) diff -u a b > /dev/null; [ $? = 1 ] || exit 1; printf 'syntax = "proto3";\n' ;;
  lint) mkdir -p "${BUF_CACHE_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/buf}/v3" ;;
esac
"#;

fn rasp(root: &Path, path: &str, args: &[&str]) -> Output {
    let buf = root.join("buf");
    std::fs::write(&buf, BUF)
        .and_then(|()| std::fs::set_permissions(&buf, std::fs::Permissions::from_mode(0o755)))
        .and_then(|()| std::fs::create_dir_all(root.join("project/.git")))
        .and_then(|()| std::fs::write(root.join("project/a.proto"), "syntax  =  \"proto3\";\n"))
        .and_then(|()| std::fs::write(root.join("home"), "not a folder"))
        .unwrap_or_else(|error| panic!("{error}"));
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root.join("project"))
        .env("PATH", path)
        .env("HOME", root.join("home"))
        .env("RASP_BUF", &buf)
        .env("RASP_TOOLS_DIR", root.join("tools"))
        .env("RASP_CACHE_DIR", root.join("cache"))
        .env("NO_COLOR", "1")
        .env_remove("XDG_CACHE_HOME")
        .env_remove("BUF_CACHE_DIR")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap_or_else(|error| panic!("{error}"))
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[test]
fn proto_files_are_formatted_without_a_diff_program() {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let output = rasp(dir.path(), "/nonexistent", &["fmt", "a.proto"]);
    assert!(output.status.success(), "{}", text(&output));
    let formatted = std::fs::read_to_string(dir.path().join("project/a.proto"))
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(formatted, "syntax = \"proto3\";\n");
}

#[test]
fn proto_files_are_linted_without_a_writable_home() {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let path = std::env::var("PATH").unwrap_or_else(|error| panic!("{error}"));
    let output = rasp(dir.path(), &path, &["lint", "a.proto"]);
    assert!(output.status.success(), "{}", text(&output));
}
