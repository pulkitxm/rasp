#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;

fn write(root: &Path, name: &str, text: &str) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn project(root: &Path) -> PathBuf {
    let project = root.join("a project");
    let manifest = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n";
    write(&project, "Cargo.toml", manifest);
    write(&project, "src/lib.rs", "pub fn f() {}\n");
    write(&project, ".gitignore", "target\nCargo.lock\n");
    let status = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&project)
        .status()
        .unwrap();
    assert!(status.success());
    project
}

fn cargo_that_says(root: &Path, stdout: &[String], stderr: &[&str]) -> PathBuf {
    let found = Command::new("sh")
        .args(["-c", "command -v cargo"])
        .output()
        .unwrap();
    let cargo = String::from_utf8(found.stdout).unwrap().trim().to_owned();
    std::fs::write(root.join("stdout"), stdout.concat()).unwrap();
    std::fs::write(root.join("stderr"), stderr.concat()).unwrap();
    let (wrapper, script) = (root.join("cargo that says"), root.join("script"));
    let here = root.display();
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\ncase \"$1\" in clippy) cat \"{here}/stdout\"; cat \"{here}/stderr\" >&2; exit 101 ;; esac\nexec \"{cargo}\" \"$@\"\n"
        ),
    )
    .unwrap();
    let installed = Command::new("install")
        .args(["-m", "755"])
        .args([&script, &wrapper])
        .status();
    assert!(installed.unwrap().success());
    wrapper
}

fn failures(root: &Path, project: &Path, stdout: &[String], stderr: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json"])
        .current_dir(project)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env("RASP_CARGO", cargo_that_says(root, stdout, stderr))
        .env_remove("GITHUB_ACTIONS")
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(output.status.code(), Some(2), "{report}");
    report["failed"].to_string()
}

fn finished() -> String {
    "{\"reason\":\"build-finished\",\"success\":false}\n".to_owned()
}

#[test]
fn of_two_build_scripts_that_fail_the_same_one_is_named_whichever_ends_first() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let project = project(&root);
    let first = "error: failed to run custom build command for `alpha-sys v0.1.0`\n\nCaused by:\n  process didn't exit successfully: `build-script-build` (exit status: 1)\n  --- stderr\n  alpha is gone\n";
    let second = first.replace("alpha", "beta");
    let stdout = [finished()];
    let one = failures(&root, &project, &stdout, &[first, &second]);
    let other = failures(&root, &project, &stdout, &[&second, first]);
    assert!(one.contains("`alpha-sys v0.1.0`: alpha is gone"), "{one}");
    assert_eq!(one, other);
}

#[test]
fn of_two_crates_that_crash_the_compiler_the_same_one_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let project = project(&root);
    let first = "error: could not compile `alpha` (lib)\n\nCaused by:\n  process didn't exit successfully: `rustc alpha` (signal: 9, SIGKILL: kill)\n";
    let second = first.replace("alpha", "beta");
    let stdout = [finished()];
    let one = failures(&root, &project, &stdout, &[first, &second]);
    let other = failures(&root, &project, &stdout, &[&second, first]);
    assert!(one.contains("`alpha`"), "{one}");
    assert_eq!(one, other);
}

#[test]
fn of_two_dependencies_with_an_error_the_same_one_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let project = project(&root);
    let error = |name: &str| {
        let folder = root.join(name);
        let source = folder.join("src/lib.rs");
        let event = serde_json::json!({
            "reason": "compiler-message",
            "package_id": format!("registry+https://example.com/index#{name}@0.1.0"),
            "manifest_path": folder.join("Cargo.toml"),
            "target": { "src_path": source },
            "message": {
                "message": format!("{name} is out of date"),
                "code": { "code": "E0308" },
                "level": "error",
                "spans": [{
                    "file_name": source,
                    "is_primary": true,
                    "line_start": 3,
                    "line_end": 3,
                    "column_start": 5,
                    "column_end": 6,
                    "expansion": null,
                }],
                "children": [],
                "rendered": null,
            },
        });
        format!("{event}\n")
    };
    let said =
        |name: &str| format!("error: could not compile `{name}` (lib) due to 1 previous error\n");
    let (alpha, beta) = (said("alpha"), said("beta"));
    let one = [error("alpha"), error("beta"), finished()];
    let one = failures(&root, &project, &one, &[&alpha, &beta]);
    let other = [error("beta"), error("alpha"), finished()];
    let other = failures(&root, &project, &other, &[&beta, &alpha]);
    assert!(one.contains("alpha is out of date"), "{one}");
    assert_eq!(one, other);
}
