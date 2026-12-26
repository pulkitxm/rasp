use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let git = Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .status()
        .unwrap();
    assert!(git.success());
    for (path, text) in files {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn fix(root: &Path, args: &[&str], env: &[(&str, &Path)]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(["lint", "--fix"])
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env("RASP_TOOLS_DIR", root.join(".git/tools"))
        .env("RASP_CACHE_DIR", root.join(".git/cache"))
        .env_remove("RASP_LINT_JSON")
        .env_remove("GITHUB_ACTIONS");
    for (key, value) in env {
        _ = command.env(key, value);
    }
    command.output().unwrap()
}

fn fixed(root: &Path, env: &[(&str, &Path)]) -> u64 {
    let output = fix(root, &["--output-format", "json"], env);
    let report: Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {}", String::from_utf8_lossy(&output.stderr)));
    assert_eq!(report["failed"], serde_json::json!([]), "{report}");
    report["summary"]["fixesApplied"].as_u64().unwrap()
}

#[test]
fn a_fix_counts_the_problems_of_every_language() {
    let unused = "import os\nimport sys\n";
    let cases = [
        ("app.py", unused, 2),
        (
            "web.js",
            "// oxlint-disable-next-line no-debugger\nlet a = 1 + +2;\nif (!(a in b)) {}\nif (!a in b) {}\n",
            0,
        ),
        ("Main.swift", "let abc = 1;\nlet def = 2;\n", 2),
        ("query.sql", "SELECT a  FROM b;\n", 1),
    ];
    for (path, text, problems) in cases {
        let dir = project(&[(path, text)]);
        assert_eq!(fixed(dir.path(), &[]), problems, "{path}");
        assert_eq!(fixed(dir.path(), &[]), 0, "{path} once more");
    }
}
