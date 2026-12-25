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

fn cargo_that_logs(root: &Path) -> PathBuf {
    let found = Command::new("sh")
        .args(["-c", "command -v cargo"])
        .output()
        .unwrap();
    let cargo = String::from_utf8(found.stdout).unwrap().trim().to_owned();
    let wrapper = root.join("cargo that logs");
    std::fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\necho \"$*\" >> \"{}\"\nexec \"{cargo}\" \"$@\"\n",
            root.join("calls.log").display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    wrapper
}

#[test]
fn cargo_is_asked_once_for_each_manifest_and_not_for_each_file() {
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
        .env("RASP_CARGO", cargo_that_logs(&root))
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
    let asked = calls
        .lines()
        .filter(|call| call.starts_with("metadata"))
        .count();
    assert!(asked <= 4, "{calls}");
    let clippy = calls
        .lines()
        .filter(|call| call.starts_with("clippy"))
        .count();
    assert_eq!(clippy, 2, "{calls}");
}
