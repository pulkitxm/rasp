#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

const WARNS: &str = "pub fn size(text: &String) -> usize {\n    text.len()\n}\n";

fn write(root: &Path, name: &str, text: &str) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn package(root: &Path, folder: &str, name: &str, modules: usize, rest: &str) {
    write(
        root,
        &format!("{folder}/Cargo.toml"),
        &format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n{rest}"),
    );
    let names: Vec<String> = (0..modules)
        .map(|at| format!("pub mod part{at};\n"))
        .collect();
    write(root, &format!("{folder}/src/lib.rs"), &names.concat());
    for at in 0..modules {
        write(root, &format!("{folder}/src/part{at}.rs"), WARNS);
    }
}

fn cargo_that_logs(root: &Path, first: &str) -> PathBuf {
    let found = Command::new("sh")
        .args(["-c", "command -v cargo"])
        .output()
        .unwrap();
    let cargo = String::from_utf8(found.stdout).unwrap().trim().to_owned();
    let wrapper = root.join("cargo that logs");
    std::fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\n{first}\necho \"$*\" >> \"{}\"\nexec \"{cargo}\" \"$@\"\n",
            root.join("calls.log").display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    wrapper
}

#[test]
fn cargo_is_asked_once_for_each_workspace_and_not_for_each_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let project = root.join("a project");
    write(
        &project,
        "Cargo.toml",
        "[workspace]\nmembers = [\"one\", \"two\"]\nresolver = \"2\"\n",
    );
    package(&project, "one", "one", 12, "");
    package(&project, "two", "two", 12, "");
    package(&project, "tools/apart", "apart", 12, "\n[workspace]\n");
    write(&project, ".gitignore", "target\nCargo.lock\n");
    write(&project, "loose.rs", "fn main() {}\n");
    _ = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&project)
        .status()
        .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--format", "json"])
        .current_dir(&project)
        .env_remove("GITHUB_ACTIONS")
        .env_remove("CARGO_TARGET_DIR")
        .env("RASP_CARGO", cargo_that_logs(&root, ""))
        .env("RASP_CACHE_DIR", root.join("cache"))
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    for folder in ["one", "two", "tools/apart"] {
        for at in 0..12 {
            let path = format!("\"{folder}/src/part{at}.rs\"");
            assert!(stdout.contains(&path), "{path} {stdout}{stderr}");
        }
    }
    let calls = std::fs::read_to_string(root.join("calls.log")).unwrap();
    let asked = |manifest: &str| {
        let manifest = root.join(manifest).display().to_string();
        calls
            .lines()
            .filter(|call| call.starts_with("metadata") && call.ends_with(&manifest))
            .count()
    };
    assert_eq!(asked("a project/Cargo.toml"), 1, "{calls}");
    assert_eq!(asked("a project/tools/apart/Cargo.toml"), 1, "{calls}");
    let total = calls
        .lines()
        .filter(|call| call.starts_with("metadata"))
        .count();
    assert_eq!(total, 2, "{calls}");
    let clippy = calls
        .lines()
        .filter(|call| call.starts_with("clippy"))
        .count();
    assert_eq!(clippy, 2, "{calls}");
}

#[test]
fn a_workspace_that_cargo_cannot_read_is_named_and_the_others_are_linted() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let project = root.join("project");
    for name in ["one", "two", "three"] {
        package(&project, name, name, 1, "\n[workspace]\n");
    }
    write(&project, ".gitignore", "target\nCargo.lock\n");
    let fails = "case \"$*\" in metadata*/two/Cargo.toml) echo 'no lock' >&2; exit 101 ;; esac";
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--format", "json"])
        .current_dir(&project)
        .env_remove("GITHUB_ACTIONS")
        .env_remove("CARGO_TARGET_DIR")
        .env("RASP_CARGO", cargo_that_logs(&root, fails))
        .env("RASP_CACHE_DIR", root.join("cache"))
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let found = report["diagnostics"].to_string();
    for (name, is_linted) in [("one", true), ("two", false), ("three", true)] {
        let path = format!("\"{name}/src/part0.rs\"");
        assert_eq!(found.contains(&path), is_linted, "{path} {report}");
    }
    let failed = report["failed"].to_string();
    assert!(failed.contains("two"), "{report}");
    assert!(failed.contains("no lock"), "{report}");
    assert_eq!(report["summary"]["complete"], false, "{report}");
    assert_eq!(output.status.code(), Some(2), "{report}");
}
