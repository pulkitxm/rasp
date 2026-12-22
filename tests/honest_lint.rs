#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

struct Project {
    root: PathBuf,
    _dir: tempfile::TempDir,
    cache: tempfile::TempDir,
}

struct Ran {
    code: Option<i32>,
    report: Value,
    text: String,
}

impl Ran {
    fn rules(&self) -> Vec<&str> {
        self.report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|found| found["rule"].as_str().unwrap())
            .collect()
    }

    fn skipped(&self) -> Vec<(&str, &str)> {
        self.report["skipped"]
            .as_array()
            .unwrap()
            .iter()
            .map(|file| {
                (
                    file["path"].as_str().unwrap(),
                    file["reason"].as_str().unwrap(),
                )
            })
            .collect()
    }

    fn failed(&self) -> Vec<&str> {
        self.report["failed"]
            .as_array()
            .unwrap()
            .iter()
            .map(|failure| failure["message"].as_str().unwrap())
            .collect()
    }
}

impl Project {
    fn new(files: &[(&str, &[u8])]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        for (name, bytes) in files {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
        Self {
            root,
            _dir: dir,
            cache: tempfile::tempdir().unwrap(),
        }
    }

    fn tool(&self, name: &str, body: &str) -> PathBuf {
        let path = self.cache.path().join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn lint(&self, tool: Option<(&str, &PathBuf)>) -> Ran {
        let first = self.once(tool);
        let second = self.once(tool);
        assert_eq!(first.code, second.code, "{}\n{}", first.text, second.text);
        for part in ["diagnostics", "failed", "skipped"] {
            assert_eq!(first.report[part], second.report[part]);
        }
        second
    }

    fn once(&self, tool: Option<(&str, &PathBuf)>) -> Ran {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        _ = command
            .args(["lint", "--output-format", "json"])
            .current_dir(&self.root)
            .env("RASP_CACHE_DIR", self.cache.path().join("cache"))
            .env_remove("GITHUB_ACTIONS")
            .env_remove("RUSTC_WRAPPER");
        if let Some((name, path)) = tool {
            _ = command.env(name, path);
        }
        let output = command.output().unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        Ran {
            code: output.status.code(),
            report: serde_json::from_slice(&output.stdout)
                .unwrap_or_else(|error| panic!("{error}: {text}")),
            text,
        }
    }
}

const FAKE_GO: &str = r#"case "$1" in
vet)
  case "$PWD" in
  */docs) echo 'go: warning: "./..." matched no packages' >&2; echo 'no packages to vet' >&2; exit 1;;
  */syntax) echo '# example.com/syntax' >&2; echo "vet: ./s.go:3:9: expected ')', found '{'" >&2; exit 1;;
  */crash) echo 'panic: out of range' >&2; exit 2;;
  */away) echo 'main.go:3:8: missing go.sum entry for module providing package example.com/dep; to add:' >&2; exit 1;;
  esac
  printf '{"example.com/app":{"printf":[{"posn":"%s/main.go:3:2","message":"bad call"}]}}\n' "$PWD";;
esac
exit 0"#;

fn modules(names: &[&str]) -> Project {
    let files: Vec<(String, String)> = names
        .iter()
        .flat_map(|name| {
            let source = if *name == "syntax" { "s.go" } else { "main.go" };
            [
                (
                    format!("{name}/go.mod"),
                    format!("module example.com/{name}\n\ngo 1.22\n"),
                ),
                (
                    format!("{name}/{source}"),
                    format!("package {name}\n\nfunc F() {{\n}}\n"),
                ),
            ]
        })
        .filter(|(path, _)| path != "docs/main.go")
        .collect();
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_bytes()))
        .collect();
    Project::new(&files)
}

#[test]
fn a_go_module_that_cannot_be_vetted_keeps_the_findings_of_the_others() {
    let project = modules(&["app", "docs", "syntax"]);
    let go = project.tool("go", FAKE_GO);
    let ran = project.lint(Some(("RASP_GO", &go)));
    assert_eq!(
        ran.rules(),
        ["govet/printf", "govet/compile"],
        "{}",
        ran.text
    );
    assert_eq!(ran.report["diagnostics"][1]["path"], "syntax/s.go");
    assert_eq!(ran.failed(), [""; 0], "{}", ran.text);
    assert_eq!(ran.code, Some(1), "{}", ran.text);

    let project = modules(&["app", "crash"]);
    let go = project.tool("go", FAKE_GO);
    let ran = project.lint(Some(("RASP_GO", &go)));
    assert_eq!(ran.rules(), ["govet/printf"], "{}", ran.text);
    assert_eq!(
        ran.failed(),
        ["go vet could not lint crash/go.mod: panic: out of range"],
        "{}",
        ran.text
    );
    assert_eq!(ran.code, Some(2), "{}", ran.text);
}

#[test]
fn a_go_module_without_its_downloads_is_skipped_and_named() {
    let project = modules(&["app", "away"]);
    let go = project.tool("go", FAKE_GO);
    let ran = project.lint(Some(("RASP_GO", &go)));
    assert_eq!(ran.rules(), ["govet/printf"], "{}", ran.text);
    assert_eq!(
        ran.skipped(),
        [("away/main.go", "waiting for `go mod download`")]
    );
    assert_eq!(ran.code, Some(1), "{}", ran.text);
    assert!(
        ran.text
            .contains("warning: go vet could not load the modules that away/go.mod needs"),
        "{}",
        ran.text
    );
}

#[test]
fn a_go_file_outside_a_module_with_a_syntax_error_is_a_finding() {
    let project = Project::new(&[("a.go", b"package a\n\nfunc F( {\n")]);
    let ran = project.lint(None);
    assert_eq!(ran.rules(), ["govet/compile"], "{}", ran.text);
    assert_eq!(ran.code, Some(1), "{}", ran.text);
}

#[test]
fn a_rust_file_outside_a_package_is_counted() {
    let project = Project::new(&[("a.rs", b"fn main() { let x = ; }\n")]);
    let cargo = project.tool("cargo", "exit 0");
    let ran = project.lint(Some(("RASP_CARGO", &cargo)));
    assert_eq!(
        ran.skipped(),
        [("a.rs", "outside a cargo package, so not linted")]
    );
    assert_eq!(ran.report["filesChecked"], 0, "{}", ran.text);
    assert_eq!(ran.code, Some(0), "{}", ran.text);
}

#[test]
fn crates_that_are_not_downloaded_skip_and_a_broken_build_script_fails() {
    let files: &[(&str, &[u8])] = &[
        ("Cargo.toml", b"[package]\nname = \"a\"\n"),
        ("src/main.rs", b"fn main() {}\n"),
    ];
    let project = Project::new(files);
    let cargo = |error: &str| {
        format!(
            "case \"$1\" in\nlocate-project) echo \"$PWD/Cargo.toml\"; exit 0;;\nesac\necho '{error}' >&2\nexit 101"
        )
    };
    let offline = project.tool(
        "offline",
        &cargo("error: no matching package named `x` found\nhelp: you may wish to retry without `--offline`"),
    );
    let ran = project.lint(Some(("RASP_CARGO", &offline)));
    assert_eq!(
        ran.skipped(),
        [("src/main.rs", "waiting for `cargo fetch`")]
    );
    assert_eq!(ran.code, Some(0), "{}", ran.text);
    let broken = project.tool(
        "broken",
        &cargo("error: failed to run custom build command for `a v0.1.0`"),
    );
    let ran = project.lint(Some(("RASP_CARGO", &broken)));
    assert_eq!(
        ran.failed(),
        [
            "clippy could not lint Cargo.toml: error: failed to run custom build command for `a v0.1.0`"
        ],
        "{}",
        ran.text
    );
    assert_eq!(ran.code, Some(2), "{}", ran.text);
}

#[test]
fn a_format_in_the_hadolint_config_does_not_hide_its_findings() {
    let project = Project::new(&[("Dockerfile", b"FROM debian:12\nRUN cd /tmp && echo hi\n")]);
    let found = r#"[{"code":"DL3003","column":1,"file":"Dockerfile","level":"warning","line":2,"message":"Use WORKDIR"}]"#;
    let hadolint = project.tool(
        "hadolint",
        &format!("echo 'Dockerfile:2 DL3003 warning: Use WORKDIR'\necho '{found}'\nexit 1"),
    );
    let ran = project.lint(Some(("RASP_HADOLINT", &hadolint)));
    assert_eq!(ran.rules(), ["hadolint/DL3003"], "{}", ran.text);
    assert_eq!(ran.failed(), [""; 0], "{}", ran.text);
}

#[test]
fn a_linter_that_misbehaves_never_passes() {
    for (what, body) in [
        ("a crash", "kill -SEGV $$"),
        ("a kill", "kill -KILL $$"),
        ("nothing at all", "exit 0"),
        ("half of its report", "printf '[{\"code\":\"DL3'\nexit 1"),
        ("an odd exit code", "echo boom >&2\nexit 77"),
    ] {
        let project = Project::new(&[("Dockerfile", b"FROM debian:12\n")]);
        let hadolint = project.tool("hadolint", body);
        let ran = project.lint(Some(("RASP_HADOLINT", &hadolint)));
        assert_eq!(ran.code, Some(2), "{what}: {}", ran.text);
        assert_eq!(ran.failed().len(), 1, "{what}: {}", ran.text);
        assert!(ran.failed()[0].contains("hadolint"), "{what}: {}", ran.text);
        assert_eq!(ran.report["summary"]["complete"], false, "{what}");
        assert!(!ran.text.contains("no problems"), "{what}: {}", ran.text);
    }
}

#[test]
fn text_that_a_linter_cannot_decode_is_counted() {
    let utf16: Vec<u8> = "# a\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let project = Project::new(&[("a.md", &utf16), ("b.php", b"<?php echo \"\xe9t\xe9\";\n")]);
    let ran = project.lint(None);
    assert_eq!(
        ran.skipped(),
        [("a.md", "not UTF-8 text"), ("b.php", "not UTF-8 text")]
    );
    assert_eq!(ran.code, Some(0), "{}", ran.text);
}

#[cfg(feature = "sql")]
#[test]
fn sql_that_sqruff_reads_only_in_part_is_named() {
    let project = Project::new(&[("a.sql", b"SELEC a FORM b;\n")]);
    let ran = project.lint(None);
    assert_eq!(ran.skipped().len(), 1, "{}", ran.text);
    assert!(ran.skipped()[0].1.starts_with("is not ANSI SQL (1:"));
    assert_eq!(ran.code, Some(0), "{}", ran.text);
    let project = Project::new(&[("a.sql", b"select from where ((;\n")]);
    let ran = project.lint(None);
    assert_eq!(ran.failed().len(), 1, "{}", ran.text);
    assert_eq!(ran.code, Some(2), "{}", ran.text);
}
