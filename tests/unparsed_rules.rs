use std::path::Path;
use std::process::{Command, Output};

fn rasp(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env("RASP_CACHE_DIR", dir.join(".git/cache"))
        .env_remove("GITHUB_ACTIONS")
        .env_remove("RUSTC_WRAPPER")
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap()
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (name, text) in files {
        write(dir.path(), name, text);
    }
    dir
}

fn write(dir: &Path, name: &str, text: &str) {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn expect(dir: &Path, rules: &str, code: i32, part: &str) {
    write(dir, "rasp.toml", rules);
    for _ in 1..=2 {
        let output = rasp(dir, &["lint"]);
        let said = String::from_utf8_lossy(&output.stdout).into_owned()
            + &String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(code), "{rules}{said}");
        assert!(said.contains(part), "{rules}{said}");
        assert_eq!(said.contains("no problems"), code == 0, "{rules}{said}");
    }
}

const PACKAGE: (&str, &str) = (
    "Cargo.toml",
    "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
);

#[test]
fn an_error_that_stops_the_compiler_is_told_whatever_the_rules_say() {
    let dir = project(&[
        PACKAGE,
        ("src/lib.rs", "pub fn a() -> u8 {\n    \"b\"\n}\n"),
    ]);
    for rules in [
        "[rules]\n\"rustc/E0308\" = \"off\"\n",
        "[rules]\n\"rustc/E0308\" = \"warn\"\n",
        "[rules]\nrustc = \"off\"\n",
        "[rules]\nrustc = \"warn\"\n",
        "[[overrides]]\nfiles = [\"src/**\"]\n[overrides.rules]\n\"rustc/E0308\" = \"off\"\n",
        "",
    ] {
        expect(dir.path(), rules, 1, "rustc/E0308");
    }
    write(dir.path(), "src/lib.rs", "pub fn a( {\n");
    expect(
        dir.path(),
        "[rules]\n\"rustc/rustc\" = \"off\"\n",
        1,
        "rustc/rustc",
    );
}

#[test]
fn an_error_of_the_compiler_in_one_of_two_crates_is_told_without_its_rule() {
    let member = |name: &str| format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n");
    let dir = project(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"3\"\nmembers = [\"a\", \"b\"]\n",
        ),
        ("a/Cargo.toml", &member("a")),
        ("a/src/lib.rs", "mod c;\npub fn a() -> u8 {\n    \"b\"\n}\n"),
        ("a/src/c.rs", "pub fn c() {}\n"),
        ("b/Cargo.toml", &member("b")),
        ("b/src/lib.rs", "pub fn b() {}\n"),
    ]);
    expect(dir.path(), "[rules]\nrustc = \"off\"\n", 1, "a/src/lib.rs");
}

#[test]
fn a_lint_of_rustc_with_the_number_of_an_error_can_still_be_turned_off() {
    let text = "#![deny(unsafe_op_in_unsafe_fn)]\n/// # Safety\n/// None.\npub unsafe fn a(b: *const u8) -> u8 {\n    *b\n}\n";
    let dir = project(&[PACKAGE, ("src/lib.rs", text)]);
    expect(dir.path(), "", 1, "rustc/E0133");
    expect(dir.path(), "[rules]\n\"rustc/E0133\" = \"off\"\n", 0, "");
}

#[test]
fn a_file_that_a_linter_cannot_parse_is_told_whatever_the_rules_say() {
    for (name, text, rule, tool) in [
        ("a.go", "package a\n\nfunc A( {\n", "govet/compile", "govet"),
        (
            "a.proto",
            "syntax = \"proto3\";\nmessage {\n",
            "buf/COMPILE",
            "buf",
        ),
        ("a.tf", "locals {\n  a =\n", "tflint/error", "tflint"),
        ("a.rb", "def a(\n", "rubocop/Lint/Syntax", "rubocop"),
        ("a.php", "<?php\nfunction (\n", "mago/parse", "mago"),
        (
            "a.sh",
            "#!/bin/sh\nif true; then\necho\n",
            "shellcheck/SC1073",
            "shellcheck",
        ),
        ("a.kt", "val a = (\n", "ktlint/", "ktlint"),
        (
            "a.swift",
            "let a = (\n",
            "swiftlint/syntax_error",
            "swiftlint",
        ),
    ] {
        if name == "a.php" && !cfg!(feature = "php") {
            continue;
        }
        let dir = project(&[(name, text)]);
        let levels: &[&str] = if rule.ends_with('/') {
            &[]
        } else {
            &["off", "warn"]
        };
        expect(dir.path(), "", 1, rule);
        for level in levels {
            let rules = format!("[rules]\n\"{rule}\" = \"{level}\"\n");
            expect(dir.path(), &rules, 1, rule);
        }
        write(
            dir.path(),
            "rasp.toml",
            &format!("[rules]\n{tool} = \"off\"\n"),
        );
        let output = rasp(dir.path(), &["lint"]);
        let said = String::from_utf8_lossy(&output.stdout);
        assert_eq!(output.status.code(), Some(0), "{name}: {said}");
        assert!(said.contains("turned off in the config"), "{name}: {said}");
    }
}
