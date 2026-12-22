use std::path::Path;
use std::process::{Command, Output};

fn repo(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    _ = Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .status()
        .unwrap();
    for (name, body) in files {
        std::fs::write(dir.path().join(name), body).unwrap();
    }
    dir
}

fn rasp(dir: &Path, args: &[&str]) -> (String, Option<i32>) {
    let cache = dir.join(".cache-for-test");
    let output: Output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("RASP_CACHE_DIR", &cache)
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_STEP_SUMMARY")
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (text, output.status.code())
}

fn passes_everywhere(files: &[(&str, &str)]) {
    let dir = repo(files);
    std::fs::write(dir.path().join(".gitignore"), ".cache-for-test/\n").unwrap();
    for args in [
        &["lint"][..],
        &["run", "lint", "--no-cache"][..],
        &["run", "--no-cache"][..],
    ] {
        let (text, code) = rasp(dir.path(), args);
        assert!(!text.contains("No files found"), "{args:?}: {text}");
        assert_eq!(code, Some(0), "{args:?}: {text}");
    }
}

#[test]
fn python_only_repo_passes_the_ci_pipeline() {
    passes_everywhere(&[("app.py", "def add(a, b):\n    return a + b\n")]);
}

#[test]
fn json_only_repo_passes_the_ci_pipeline() {
    passes_everywhere(&[("data.json", "{ \"name\": \"demo\" }\n")]);
}

#[test]
fn env_only_repo_passes_the_ci_pipeline() {
    passes_everywhere(&[(".env", "PORT=8080\n")]);
}

#[test]
fn markdown_only_repo_passes_the_ci_pipeline() {
    passes_everywhere(&[("README.md", "# Demo\n\nSome text.\n")]);
}

#[test]
fn javascript_repo_passes_the_ci_pipeline() {
    passes_everywhere(&[("app.js", "export const add = (a, b) => a + b;\n")]);
}

#[test]
fn script_findings_still_fail_the_lint_step() {
    let dir = repo(&[
        ("app.py", "def add(a, b):\n    return a + b\n"),
        ("app.js", "debugger;\n"),
        (
            ".oxlintrc.json",
            "{ \"rules\": { \"no-debugger\": \"error\" } }\n",
        ),
    ]);
    let (text, code) = rasp(dir.path(), &["run", "lint", "--no-cache"]);
    assert!(text.contains("no-debugger"), "{text}");
    assert_eq!(code, Some(1), "{text}");
}

#[test]
fn oxlint_flags_without_scripts_lint_nothing() {
    let dir = repo(&[("app.py", "def add(a, b):\n    return a + b\n")]);
    let (text, code) = rasp(dir.path(), &["lint", "--format", "json"]);
    assert!(!text.contains("No files found"), "{text}");
    assert_eq!(code, Some(0), "{text}");
}

#[test]
fn a_missing_explicit_script_still_reaches_oxlint() {
    let dir = repo(&[("app.py", "def add(a, b):\n    return a + b\n")]);
    for args in [
        &["lint", "missing.js"][..],
        &["lint", "--format", "json", "missing.js"],
    ] {
        let (text, code) = rasp(dir.path(), args);
        assert!(text.contains("No files found"), "{args:?}: {text}");
        assert_eq!(code, Some(1), "{args:?}: {text}");
    }
}

#[test]
fn a_missing_python_path_is_still_an_error() {
    let dir = repo(&[("app.py", "def add(a, b):\n    return a + b\n")]);
    let (text, code) = rasp(dir.path(), &["lint", "missing.py"]);
    assert!(text.contains("no such path missing.py"), "{text}");
    assert_eq!(code, Some(2), "{text}");
}

#[test]
fn a_short_config_flag_value_is_not_taken_for_a_path() {
    let dir = repo(&[
        ("app.js", "debugger;\n"),
        (
            "alt.json",
            "{ \"rules\": { \"no-debugger\": \"error\" } }\n",
        ),
    ]);
    let (text, code) = rasp(dir.path(), &["lint", "-c", "alt.json"]);
    assert!(text.contains("no-debugger"), "{text}");
    assert_eq!(code, Some(1), "{text}");
}

const IGNORES_APP: (&str, &str) = (".oxlintrc.json", "{ \"ignorePatterns\": [\"app.js\"] }\n");

#[test]
fn a_repo_whose_scripts_are_all_ignored_passes_the_ci_pipeline() {
    passes_everywhere(&[
        ("app.py", "def add(a, b):\n    return a + b\n"),
        ("app.js", "debugger;\n"),
        IGNORES_APP,
    ]);
}

#[test]
fn findings_of_other_languages_are_reported_when_all_scripts_are_ignored() {
    let dir = repo(&[
        ("app.py", "import os\n"),
        ("app.js", "debugger;\n"),
        IGNORES_APP,
    ]);
    let (text, code) = rasp(dir.path(), &["lint"]);
    assert!(text.contains("ruff/F401"), "{text}");
    assert!(!text.contains("number_of_files"), "{text}");
    assert_eq!(code, Some(1), "{text}");
}

#[test]
fn json_output_stays_one_document_when_no_script_is_left() {
    let too_large = "x = 1;\n".repeat(1_600_000);
    for (app, config) in [
        ("debugger;\n", IGNORES_APP),
        (too_large.as_str(), (".oxlintrc.json", "{}\n")),
    ] {
        for python in [None, Some(("app.py", "import os\n"))] {
            let files: Vec<_> = [("app.js", app), config]
                .into_iter()
                .chain(python)
                .collect();
            let dir = repo(&files);
            let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
                .args(["lint", "--output-format", "json", "."])
                .current_dir(dir.path())
                .env("RASP_CACHE_DIR", dir.path().join(".cache-for-test"))
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&output.stdout);
            let report: serde_json::Value =
                serde_json::from_str(&text).unwrap_or_else(|error| panic!("{error}: {text}"));
            let found = report["diagnostics"].as_array().unwrap().len();
            assert_eq!(found, usize::from(python.is_some()), "{text}");
            assert_eq!(output.status.code(), Some(i32::from(python.is_some())));
        }
    }
}
