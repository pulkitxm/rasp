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
