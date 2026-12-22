#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests fail by panicking"
)]

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use rasp_shell::{Severity, lint};

const BLANK_BEFORE_END: &str = "\u{2420}\n";

struct Case {
    name: String,
    file: String,
    codes: BTreeSet<String>,
    text: String,
    want: String,
}

fn cases(path: &Path) -> Vec<Case> {
    let text = std::fs::read_to_string(path)
        .expect("case file")
        .replace(BLANK_BEFORE_END, " \n");
    text.split("=== ")
        .skip(1)
        .map(|case| {
            let (head, body) = case.split_once('\n').expect("case header");
            let (text, want) = body.split_once("\n---\n").expect("case separator");
            let mut head = head.split('|');
            let name = head.next().unwrap_or_default().to_owned();
            let file = head.next().unwrap_or("case.sh").to_owned();
            let codes = head.next().unwrap_or_default();
            Case {
                name,
                file,
                codes: codes.split(',').map(str::to_owned).collect(),
                text: format!("{text}\n"),
                want: want.trim_end().to_owned(),
            }
        })
        .collect()
}

fn case_files() -> Vec<PathBuf> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/cases/lint");
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
        .expect("lint cases")
        .map(|entry| entry.expect("lint case").path())
        .collect();
    files.sort();
    files
}

fn ours(case: &Case) -> String {
    let mut out = String::new();
    for found in lint(Path::new(&case.file), &case.text).expect(&case.name) {
        if !case.codes.contains(&found.code.to_string()) {
            continue;
        }
        let severity = match found.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "info",
            Severity::Style => "style",
        };
        writeln!(
            out,
            "{} {}:{}-{}:{} {severity}",
            found.code, found.line, found.column, found.end_line, found.end_column
        )
        .unwrap();
    }
    out.trim_end().to_owned()
}

#[test]
fn findings_match_the_recorded_ones() {
    let mut failures = String::new();
    for file in case_files() {
        for case in cases(&file) {
            let got = ours(&case);
            if got != case.want {
                write!(
                    failures,
                    "\n{}: {}\n{}\nexpected:\n{}\ngot:\n{got}\n",
                    file.display(),
                    case.name,
                    case.text,
                    case.want
                )
                .unwrap();
            }
        }
    }
    assert!(failures.is_empty(), "{failures}");
}

#[test]
fn recorded_findings_match_the_official_linter() {
    let Some(program) = std::env::var_os("RASP_PARITY_SHELLCHECK") else {
        return;
    };
    let folder = tempfile::tempdir().unwrap();
    for file in case_files() {
        for case in cases(&file) {
            let path = folder.path().join(&case.file);
            std::fs::write(&path, &case.text).unwrap();
            let output = Command::new(&program)
                .args(["--norc", "--format=json1"])
                .arg(&path)
                .output()
                .unwrap();
            let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            let mut got = String::new();
            for found in report
                .get("comments")
                .and_then(|found| found.as_array())
                .unwrap()
            {
                let field = |name: &str| found.get(name).unwrap().to_string().replace('"', "");
                if case.codes.contains(&field("code")) {
                    writeln!(
                        got,
                        "{} {}:{}-{}:{} {}",
                        field("code"),
                        field("line"),
                        field("column"),
                        field("endLine"),
                        field("endColumn"),
                        field("level")
                    )
                    .unwrap();
                }
            }
            assert_eq!(
                got.trim_end(),
                case.want,
                "{}: {}",
                file.display(),
                case.name
            );
        }
    }
}
