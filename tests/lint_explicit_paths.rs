use std::path::Path;
use std::process::Command;

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    _ = Command::new("git")
        .args(["init", "-q"])
        .current_dir(root)
        .status()
        .unwrap();
    std::fs::create_dir_all(root.join("sub")).unwrap();
    std::fs::write(root.join("sub/app.py"), "import os\n").unwrap();
    std::fs::write(root.join("main.py"), "import sys\n").unwrap();
    std::fs::create_dir_all(root.join("web")).unwrap();
    std::fs::write(root.join("web/index.js"), "debugger;\n").unwrap();
    std::fs::write(root.join("notes.txt"), "hello\n").unwrap();
    std::fs::write(
        root.join("run.sh"),
        "#!/bin/sh\ncase \"$1\" in\n  start) echo started ;;\nesac\n",
    )
    .unwrap();
    std::fs::write(
        root.join("action.yml"),
        "name: demo\nruns:\n  using: composite\n  steps: []\n",
    )
    .unwrap();
    dir
}

fn run(root: &Path, command: &str, args: &[&str]) -> (String, Option<i32>) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg(command)
        .args(args)
        .current_dir(root)
        .env_remove("GITHUB_ACTIONS")
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (text, output.status.code())
}

fn assert_not_parsed_as_python(text: &str) {
    assert!(!text.contains("invalid-syntax"), "{text}");
    assert!(!text.contains("SyntaxError"), "{text}");
    assert!(!text.contains("panicked"), "{text}");
}

#[test]
fn a_yaml_file_alone_is_not_sent_to_ruff() {
    let dir = project();
    let (text, code) = run(dir.path(), "lint", &["action.yml"]);
    assert_not_parsed_as_python(&text);
    assert_eq!(code, Some(0), "{text}");
}

#[test]
fn a_directory_still_expands_to_its_python_files() {
    let dir = project();
    let (text, code) = run(dir.path(), "lint", &["sub"]);
    assert!(text.contains("F401"), "{text}");
    assert!(text.contains("app.py"), "{text}");
    assert_eq!(code, Some(1), "{text}");
}

#[test]
fn a_directory_with_a_shell_file_lints_only_python_with_ruff() {
    let dir = project();
    let (text, _) = run(dir.path(), "lint", &["sub", "run.sh"]);
    assert_not_parsed_as_python(&text);
    assert!(text.contains("F401"), "{text}");
    assert!(text.contains("app.py"), "{text}");
}

#[test]
fn a_directory_with_a_yaml_file_lints_only_python_with_ruff() {
    let dir = project();
    let (text, code) = run(dir.path(), "lint", &["sub", "action.yml"]);
    assert_not_parsed_as_python(&text);
    assert!(text.contains("F401"), "{text}");
    assert_eq!(code, Some(1), "{text}");
}

#[test]
fn a_python_file_with_a_yaml_file_lints_the_python_file() {
    let dir = project();
    let (text, code) = run(dir.path(), "lint", &["main.py", "action.yml"]);
    assert_not_parsed_as_python(&text);
    assert!(text.contains("main.py"), "{text}");
    assert!(!text.contains("app.py"), "{text}");
    assert_eq!(code, Some(1), "{text}");
}

#[test]
fn python_files_alone_are_linted() {
    let dir = project();
    let (text, code) = run(dir.path(), "lint", &["main.py", "sub/app.py"]);
    assert!(text.contains("main.py"), "{text}");
    assert!(text.contains("app.py"), "{text}");
    assert_eq!(code, Some(1), "{text}");
}

#[test]
fn a_text_file_alone_is_not_sent_to_ruff() {
    let dir = project();
    let (text, code) = run(dir.path(), "lint", &["notes.txt"]);
    assert!(!text.contains("F821"), "{text}");
    assert_eq!(code, Some(0), "{text}");
}

#[test]
fn a_script_directory_with_a_yaml_file_still_runs_oxlint() {
    let dir = project();
    let (text, code) = run(dir.path(), "lint", &["web", "action.yml"]);
    assert_not_parsed_as_python(&text);
    assert!(text.contains("no-debugger"), "{text}");
    assert!(!text.contains("No files found"), "{text}");
    assert_eq!(code, Some(0), "{text}");
}

#[test]
fn a_missing_path_is_still_reported() {
    let dir = project();
    let (text, code) = run(dir.path(), "lint", &["sub", "missing.txt"]);
    assert!(text.contains("missing.txt"), "{text}");
    assert_ne!(code, Some(0), "{text}");
}
