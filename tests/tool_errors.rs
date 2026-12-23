#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::process::{Command, Output};

const SECRET: &str = "S3cretTokenValue";

fn lint(stderr: &str, args: &[&str]) -> Output {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for (path, text) in [
        (
            "Cargo.toml",
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        ("src/lib.rs", "pub const ONE: u8 = 1;\n"),
        ("stderr.txt", stderr),
        (
            "cargo",
            "#!/bin/sh\nif [ \"$1\" = locate-project ]; then echo \"$PWD/Cargo.toml\"; exit; fi\ncat \"$STDERR\" >&2\nexit 101\n",
        ),
    ] {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    std::fs::set_permissions(root.join("cargo"), std::fs::Permissions::from_mode(0o755)).unwrap();
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("lint")
        .args(args)
        .current_dir(root)
        .env("RASP_CARGO", root.join("cargo"))
        .env("STDERR", root.join("stderr.txt"))
        .env("RASP_CACHE_DIR", root.join(".rasp-cache"))
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn said(output: &Output, code: i32) -> String {
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.status.code(), Some(code), "{said}");
    said
}

#[test]
fn credentials_in_a_tool_error_never_reach_a_report() {
    let token = ["ghp", "_", &"a1".repeat(18)].concat();
    let stderr = format!(
        "error: failed to get `x` as a dependency of package `demo v0.1.0`\n\nCaused by:\n  failed to load source for dependency `x`\n\nCaused by:\n  unable to update https://oauth2:{SECRET}@host.example/x.git\n\nCaused by:\n  failed to fetch https://host.example/x?access_token={SECRET}&page=2 with {token}\n"
    );
    for (args, code) in [
        (&[][..], 0),
        (&["--format", "json"], 0),
        (&["--format", "github"], 0),
        (&["--verbose"], 0),
        (&["--format", "json", "--verbose"], 0),
        (&["src/lib.rs"], 2),
        (&["src/lib.rs", "--format", "json"], 2),
    ] {
        let said = said(&lint(&stderr, args), code);
        if code == 2 || args.contains(&"json") {
            assert!(said.contains("host.example/x.git"), "{args:?}: {said}");
        }
        assert!(!said.contains(SECRET), "{args:?}: {said}");
        assert!(!said.contains(&token), "{args:?}: {said}");
    }
}

#[test]
fn a_long_tool_error_keeps_every_cause() {
    let causes: Vec<String> = (0..5)
        .map(|n| format!("cause-{n} {}", "e\u{301}".repeat(200)))
        .collect();
    let stderr = format!(
        "error: cannot build\n\nCaused by:\n  {}\n",
        causes.join("\n\nCaused by:\n  ")
    );
    let output = lint(&stderr, &["--format", "json"]);
    drop(said(&output, 0));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["summary"]["complete"], false, "{report}");
    let message = report["failed"][0]["message"].as_str().unwrap();
    for n in 0..5 {
        assert!(message.contains(&format!("cause-{n} ")), "{message}");
    }
    assert!(!message.contains("e..."), "{message}");
}

#[test]
fn a_manifest_that_cargo_cannot_load_is_named_and_fails_the_run() {
    for (files, unloaded) in [
        (
            &[
                ("Cargo.toml", "[package\nname = \"demo\"\n"),
                ("src/lib.rs", "pub const ONE: u8 = 1;\n"),
            ][..],
            "Cargo.toml",
        ),
        (
            &[
                (
                    "Cargo.toml",
                    "[workspace]\nmembers = []\nresolver = \"3\"\n",
                ),
                (
                    "b/Cargo.toml",
                    "[package]\nname = \"b\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                ),
                ("b/src/lib.rs", "pub const ONE: u8 = 1;\n"),
            ],
            "b/Cargo.toml",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let path = dir.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let source = files.last().unwrap().0;
        let run = |args: &[&str]| {
            Command::new(env!("CARGO_BIN_EXE_rasp"))
                .args(["lint", "--format", "json"])
                .args(args)
                .current_dir(dir.path())
                .env("RASP_CACHE_DIR", dir.path().join(".rasp-cache"))
                .env_remove("RASP_CARGO")
                .env_remove("GITHUB_ACTIONS")
                .output()
                .unwrap()
        };
        drop(said(&run(&[source]), 2));
        let output = run(&[]);
        let shown = said(&output, 0);
        assert!(
            shown.contains(&format!("warning: clippy could not lint {unloaded}")),
            "{shown}"
        );
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["summary"]["complete"], false, "{report}");
        let message = report["failed"][0]["message"].as_str().unwrap();
        assert!(
            message.starts_with(&format!("clippy could not lint {unloaded}: error")),
            "{message}"
        );
    }
}

fn program(root: &std::path::Path, name: &str, script: &str) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn rasp(root: &std::path::Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(args)
        .current_dir(root)
        .env("RASP_CACHE_DIR", root.join(".rasp-cache"))
        .env_remove("GITHUB_ACTIONS");
    command
}

fn everything(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[test]
fn a_formatter_error_is_redacted_in_every_format() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    program(
        root,
        "bin/node",
        &format!(
            "#!/bin/sh\necho 'Error: cannot reach https://oauth2:{SECRET}@host.example/x' >&2\nexit 1\n"
        ),
    );
    std::fs::write(root.join("a.js"), "const a  =  1;\n").unwrap();
    std::fs::write(root.join("prettier.config.js"), "throw 1;\n").unwrap();
    let path = format!(
        "{}:{}",
        root.join("bin").display(),
        std::env::var("PATH").unwrap()
    );
    for args in [
        &["fmt", "--check"][..],
        &["fmt", "--check", "--output-format", "json"],
        &["fmt", "--check", "--output-format", "sarif"],
        &["fmt", "--check", "--output-format", "junit"],
        &["fmt", "--stdin-filepath", "a.js"],
    ] {
        let source = std::fs::File::open(root.join("a.js")).unwrap();
        let output = rasp(root, args)
            .env("PATH", &path)
            .stdin(source)
            .output()
            .unwrap();
        let shown = everything(&output);
        assert!(shown.contains("host.example"), "{args:?}: {shown}");
        assert!(!shown.contains(SECRET), "{args:?}: {shown}");
    }
}

#[test]
fn a_file_that_a_linter_names_as_unchecked_is_redacted() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    program(
        root,
        "cargo",
        &format!(
            "#!/bin/sh\necho 'error: fetch https://oauth2:{SECRET}@host.example/x' >&2\nexit 101\n"
        ),
    );
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("Cargo.toml"), "[package]\nname = \"demo\"\n").unwrap();
    std::fs::write(root.join("src/lib.rs"), "pub const ONE: u8 = 1;\n").unwrap();
    for args in [&["lint"][..], &["lint", "--format", "json"]] {
        let output = rasp(root, args)
            .env("RASP_CARGO", root.join("cargo"))
            .output()
            .unwrap();
        let shown = everything(&output);
        assert!(
            shown.contains(
                "warning: clippy could not lint Cargo.toml: error: fetch https://***@host.example/x"
            ),
            "{args:?}: {shown}"
        );
        assert!(!shown.contains(SECRET), "{args:?}: {shown}");
    }
}

#[test]
fn a_manifest_that_cannot_load_is_named_even_when_another_workspace_fails() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    program(
        root,
        "cargo",
        "#!/bin/sh\nif [ \"$1\" = locate-project ]; then case \"$*\" in */a/Cargo.toml) echo 'error: a is broken' >&2; exit 101;; esac; echo \"$PWD/b/Cargo.toml\"; exit; fi\necho 'error: b does not build' >&2\nexit 101\n",
    );
    for package in ["a", "b"] {
        std::fs::create_dir_all(root.join(package).join("src")).unwrap();
        std::fs::write(root.join(package).join("Cargo.toml"), "[package]\n").unwrap();
        std::fs::write(
            root.join(package).join("src/lib.rs"),
            "pub const A: u8 = 1;\n",
        )
        .unwrap();
    }
    let output = rasp(root, &["lint"])
        .env("RASP_CARGO", root.join("cargo"))
        .output()
        .unwrap();
    let shown = everything(&output);
    assert!(
        shown.contains("clippy could not lint a/Cargo.toml: error: a is broken"),
        "{shown}"
    );
    assert!(
        shown.contains("clippy could not lint b/Cargo.toml"),
        "{shown}"
    );
}

#[test]
fn an_engine_that_doctor_could_not_run_is_redacted() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    program(
        root,
        "swiftlint",
        &format!(
            "#!/bin/sh\necho 'error: fetch https://oauth2:{SECRET}@host.example/x' >&2\nexit 70\n"
        ),
    );
    std::fs::write(root.join("a.swift"), "let one = 1\n").unwrap();
    let output = rasp(root, &["doctor", "--json-out", "report.json", "."])
        .env("RASP_SWIFTLINT", root.join("swiftlint"))
        .output()
        .unwrap();
    let report = std::fs::read_to_string(root.join("report.json")).unwrap();
    let shown = format!("{}{report}", everything(&output));
    assert!(shown.contains("host.example"), "{shown}");
    assert!(!shown.contains(SECRET), "{shown}");
}
