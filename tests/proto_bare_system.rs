#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::{Command, Output};

const BUF: &str = r#"#!/bin/sh
case "$1 $2" in
  -u*) echo different; exit 1 ;;
  format*) diff -u a b > /dev/null; [ $? = 1 ] || { echo no diff >&2; exit 1; } ;;
esac
case "$1 $2" in
  "format --write") for file in *.proto; do printf 'syntax = "proto3";\n' > "$file"; done ;;
  format*) printf 'syntax = "proto3";\n' ;;
  lint*) [ -z "$KEEPS_CACHE" ] || [ -z "$BUF_CACHE_DIR" ] || { echo moved >&2; exit 1; }; [ -n "$KEEPS_CACHE" ] || mkdir -p "${BUF_CACHE_DIR:-$HOME/.cache/buf}/v3" ;;
esac
"#;

const TOOLS: &str = "../tools";
const READ_ONLY: &str = "../home/tools";

fn write(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap_or_else(|error| panic!("{error}"));
}

fn rasp(root: &Path, path: &str, tools: &str, files: usize, args: &[&str]) -> Output {
    let buf = root.join("buf");
    write(&buf, BUF);
    std::fs::set_permissions(&buf, std::fs::Permissions::from_mode(0o755))
        .and_then(|()| std::fs::create_dir_all(root.join("project/.git")))
        .unwrap_or_else(|error| panic!("{error}"));
    for index in 0..files {
        write(
            &root.join(format!("project/{index}.proto")),
            "syntax  =  \"proto3\";\n",
        );
    }
    write(&root.join("home"), "not a folder");
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root.join("project"))
        .env("PATH", path)
        .env("HOME", root.join("home"))
        .env("RASP_BUF", &buf)
        .env("RASP_TOOLS_DIR", tools)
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

fn formats_without_a_diff_program(files: usize, tools: &str) {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let output = rasp(dir.path(), "/nonexistent", tools, files, &["fmt"]);
    assert!(output.status.success(), "{}", text(&output));
    for index in 0..files {
        let formatted = std::fs::read_to_string(dir.path().join(format!("project/{index}.proto")))
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(formatted, "syntax = \"proto3\";\n");
    }
}

#[test]
fn a_proto_file_is_formatted_without_a_diff_program() {
    formats_without_a_diff_program(1, TOOLS);
}

#[test]
fn many_proto_files_are_formatted_without_a_diff_program() {
    formats_without_a_diff_program(3, TOOLS);
}

#[test]
fn proto_files_are_formatted_when_the_tools_folder_is_read_only() {
    formats_without_a_diff_program(3, READ_ONLY);
}

#[test]
fn proto_files_are_linted_without_a_writable_home() {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let path = std::env::var("PATH").unwrap_or_else(|error| panic!("{error}"));
    let output = rasp(dir.path(), &path, READ_ONLY, 1, &["lint", "0.proto"]);
    assert!(output.status.success(), "{}", text(&output));
}

#[test]
fn a_cache_of_buf_that_is_there_is_kept() {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let root = dir.path();
    drop(rasp(root, "/usr/bin:/bin", TOOLS, 1, &["--version"]));
    let caches = root.join("caches");
    std::fs::create_dir_all(caches.join("buf"))
        .and_then(|()| {
            std::fs::set_permissions(caches.join("buf"), std::fs::Permissions::from_mode(0o555))
        })
        .unwrap_or_else(|error| panic!("{error}"));
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "0.proto"])
        .current_dir(root.join("project"))
        .env("KEEPS_CACHE", "1")
        .env("XDG_CACHE_HOME", &caches)
        .env("RASP_BUF", root.join("buf"))
        .env("RASP_TOOLS_DIR", TOOLS)
        .env("RASP_CACHE_DIR", root.join("cache"))
        .env_remove("BUF_CACHE_DIR")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(output.status.success(), "{}", text(&output));
}
