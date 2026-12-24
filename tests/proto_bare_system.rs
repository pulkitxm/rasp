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
  lint*)
    [ -n "$HOME$BUF_CACHE_DIR" ] || { echo the cache would be in the project >&2; exit 1; }
    [ -n "$HOME" ] || exit 0
    [ -z "$KEEPS_CACHE" ] || [ "${BUF_CACHE_DIR:-$KEEPS_CACHE}" = "$KEEPS_CACHE" ] || { echo moved >&2; exit 1; }
    [ -n "$KEEPS_CACHE" ] || mkdir -p "${BUF_CACHE_DIR:-$HOME/.cache/buf}/v3" ;;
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
    write(
        &root.join("project/buf.yaml"),
        "version: v2\nlint:\n  except:\n    - PACKAGE_DEFINED\nplugins:\n  - plugin: buf-plugin-own\n",
    );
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

fn lint(root: &Path, change: impl FnOnce(&mut Command)) -> Output {
    drop(rasp(root, "/usr/bin:/bin", TOOLS, 1, &["--version"]));
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(["lint", "0.proto"])
        .current_dir(root.join("project"))
        .env("RASP_BUF", root.join("buf"))
        .env("RASP_TOOLS_DIR", TOOLS)
        .env("RASP_CACHE_DIR", root.join("cache"))
        .env_remove("XDG_CACHE_HOME")
        .env_remove("BUF_CACHE_DIR")
        .env_remove("GITHUB_ACTIONS");
    change(&mut command);
    command.output().unwrap_or_else(|error| panic!("{error}"))
}

fn set_mode(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
        .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn a_cache_of_buf_that_is_there_is_kept() {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let caches = dir.path().join("caches");
    let cache = caches.join("buf");
    std::fs::create_dir_all(cache.join("v3")).unwrap_or_else(|error| panic!("{error}"));
    set_mode(&cache, 0o555);
    let output = lint(dir.path(), |command| {
        _ = command
            .env("KEEPS_CACHE", &cache)
            .env("XDG_CACHE_HOME", &caches);
    });
    set_mode(&cache, 0o755);
    assert!(output.status.success(), "{}", text(&output));
}

#[test]
fn an_empty_cache_of_buf_that_cannot_be_written_is_replaced() {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let caches = dir.path().join("caches");
    let cache = caches.join("buf");
    std::fs::create_dir_all(&cache).unwrap_or_else(|error| panic!("{error}"));
    set_mode(&cache, 0o555);
    for set in [None, Some("")] {
        let output = lint(dir.path(), |command| {
            _ = command.env("XDG_CACHE_HOME", &caches);
            if let Some(value) = set {
                _ = command.env("BUF_CACHE_DIR", value);
            }
        });
        assert!(output.status.success(), "{set:?}: {}", text(&output));
    }
}

#[test]
fn buf_keeps_its_cache_out_of_the_project_when_home_is_not_set() {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let output = lint(dir.path(), |command| {
        _ = command.env_remove("HOME");
    });
    assert!(output.status.success(), "{}", text(&output));
}
