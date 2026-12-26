use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

const CLEARED_ENV: [&str; 6] = [
    "RASP_LYCHEE",
    "RASP_LINT_JSON",
    "GITHUB_ACTIONS",
    "CLAUDECODE",
    "AI_AGENT",
    "CLAUDE_CODE_ENTRYPOINT",
];

const PYTHON: (&str, &str) = ("app.py", "import os\n");
const SCRIPT: (&str, &str) = ("web.js", "debugger;\n");
const SWIFT: (&str, &str) = ("Main.swift", "let abc = 1;\n");

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let git = Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .status()
        .unwrap();
    assert!(git.success());
    for (path, text) in files {
        std::fs::write(dir.path().join(path), text).unwrap();
    }
    dir
}

fn lint(root: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .arg("lint")
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env("RASP_TOOLS_DIR", root.join(".git/tools"))
        .env("RASP_CACHE_DIR", root.join(".git/cache"));
    for key in CLEARED_ENV {
        _ = command.env_remove(key);
    }
    command.output().unwrap()
}

fn printed(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn told(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn places(format: &str, text: &str) -> Vec<(String, String)> {
    let place = |path: &Value, rule: &Value| {
        let path = path.as_str().unwrap().replace('\\', "/");
        let name = path.rsplit('/').next().unwrap().to_owned();
        (name, rule.as_str().unwrap().to_owned())
    };
    let whole = || -> Value {
        serde_json::from_str(text).unwrap_or_else(|error| panic!("{format}: {error}:\n{text}"))
    };
    match format {
        "rdjson" => whole()["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|found| place(&found["location"]["path"], &found["code"]["value"]))
            .collect(),
        "json-lines" => text
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .map(|found| place(&found["path"], &found["rule"]))
            .collect(),
        _ => Vec::new(),
    }
}

const FORMATS: [&str; 5] = ["json-lines", "rdjson", "azure", "agent", "checkstyle"];

#[test]
fn every_format_of_one_engine_gives_one_report_for_every_language() {
    let mixes: [&[(&str, &str)]; 4] = [
        &[SCRIPT, SWIFT],
        &[PYTHON, SWIFT],
        &[PYTHON, SCRIPT],
        &[PYTHON, SCRIPT, SWIFT],
    ];
    for files in mixes {
        let dir = project(files);
        for format in FORMATS {
            let output = lint(dir.path(), &["--output-format", format]);
            let text = printed(&output);
            let label = format!("{format} of {files:?}:\n{text}\n{}", told(&output));
            let code = i32::from(files.contains(&PYTHON));
            assert_eq!(output.status.code(), Some(code), "{label}");
            assert!(!label.contains("not a known format"), "{label}");
            for (path, _) in files {
                assert!(text.contains(path), "{path} is missing in {label}");
            }
            match format {
                "checkstyle" => {
                    assert_eq!(text.matches("<?xml").count(), 1, "{label}");
                    assert_eq!(text.matches("<checkstyle").count(), 1, "{label}");
                }
                "azure" => assert!(
                    text.lines()
                        .all(|line| line.starts_with("##vso[task.logissue ")),
                    "{label}"
                ),
                "agent" => {}
                _ => {
                    let found = places(format, &text);
                    for (path, _) in files {
                        assert!(found.iter().any(|(name, _)| name == path), "{label}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_format_of_ruff_reports_a_project_without_python() {
    let dir = project(&[SCRIPT]);
    for format in ["json-lines", "rdjson", "azure"] {
        for flag in ["--output-format", "--format", "-f"] {
            let output = lint(dir.path(), &[flag, format]);
            let text = printed(&output);
            assert_eq!(output.status.code(), Some(0), "{text}{}", told(&output));
            assert!(text.contains("web.js"), "{flag} {format}: {text}");
            assert!(text.contains("no-debugger"), "{flag} {format}: {text}");
        }
    }
}

#[test]
fn a_format_of_oxlint_reports_a_project_without_scripts() {
    let dir = project(&[PYTHON]);
    for format in ["agent", "checkstyle"] {
        let output = lint(dir.path(), &["-f", format]);
        let text = printed(&output);
        assert_eq!(output.status.code(), Some(1), "{text}{}", told(&output));
        assert!(text.contains("app.py"), "{format}: {text}");
        assert!(text.contains("F401"), "{format}: {text}");
    }
}

#[test]
fn a_report_file_has_the_format_that_was_asked_for() {
    let dir = project(&[PYTHON, SCRIPT, SWIFT]);
    for format in FORMATS {
        let args = ["-o", ".git/report", "--output-format", format];
        let output = lint(dir.path(), &args);
        assert_eq!(output.status.code(), Some(1), "{}", told(&output));
        let written = std::fs::read_to_string(dir.path().join(".git/report")).unwrap();
        let shown = printed(&lint(dir.path(), &["--output-format", format]));
        assert_eq!(written, shown, "{format}");
    }
}

#[test]
fn an_unknown_format_is_a_usage_error_in_every_project() {
    for files in [&[PYTHON][..], &[SCRIPT], &[SWIFT], &[PYTHON, SCRIPT], &[]] {
        let dir = project(files);
        for args in [
            &["--output-format", "nope"][..],
            &["-f", "nope"],
            &["--format=nope"],
            &["-o", ".git/report", "-f", "nope"],
        ] {
            let output = lint(dir.path(), args);
            let told = told(&output);
            assert_eq!(output.status.code(), Some(2), "{files:?} {args:?}: {told}");
            assert!(told.contains("nope"), "{files:?} {args:?}: {told}");
            for known in ["json", "rdjson", "azure", "agent", "checkstyle"] {
                assert!(told.contains(known), "{known} is not named: {told}");
            }
            assert!(!dir.path().join(".git/report").exists(), "{args:?}");
        }
    }
}

#[cfg(unix)]
#[test]
fn a_file_that_could_not_be_checked_is_in_every_format() {
    let dir = project(&[PYTHON, SCRIPT, ("Bad.swift", "let = = (\n")]);
    let json: Value =
        serde_json::from_str(&printed(&lint(dir.path(), &["--output-format", "json"]))).unwrap();
    let failed = json["failed"].as_array().unwrap();
    let found = json["diagnostics"].as_array().unwrap();
    let is_named = failed.iter().chain(found).any(|entry| {
        let entry = entry.to_string();
        entry.contains("Bad.swift")
    });
    assert!(is_named, "{json}");
    for format in FORMATS {
        let output = lint(dir.path(), &["--output-format", format]);
        let text = printed(&output);
        assert!(text.contains("Bad.swift"), "{format}: {text}");
    }
}
