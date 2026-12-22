#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests fail by panicking"
)]

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use rasp_shell::{Insertion, LintOptions, Severity, lint};

const BLANK: char = '\u{2420}';
const DASH: char = '\u{2425}';

struct Case {
    name: String,
    file: String,
    codes: BTreeSet<String>,
    fixes: bool,
    text: String,
    want: String,
}

fn cases(path: &Path) -> Vec<Case> {
    let text = std::fs::read_to_string(path)
        .expect("case file")
        .replace(BLANK, " ")
        .replace(DASH, "\u{2014}");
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
                fixes: head.next() == Some("fix"),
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

impl Case {
    fn compares(&self, code: &str) -> bool {
        self.codes.contains("all") || self.codes.contains(code)
    }
}

fn ours(case: &Case) -> String {
    let mut out = String::new();
    for found in lint(Path::new(&case.file), &case.text, LintOptions::default()).expect(&case.name)
    {
        if !case.compares(&found.code.to_string()) {
            continue;
        }
        let severity = match found.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "info",
            Severity::Style => "style",
        };
        write!(
            out,
            "{} {}:{}-{}:{} {severity}",
            found.code, found.line, found.column, found.end_line, found.end_column
        )
        .unwrap();
        for part in found.fix.iter().filter(|_| case.fixes) {
            let mark = match part.insertion {
                Insertion::BeforeStart => '<',
                Insertion::AfterEnd => '>',
            };
            write!(
                out,
                " {}@{}:{}-{}:{}{mark}{:?}",
                part.precedence, part.line, part.column, part.end_line, part.end_column, part.text
            )
            .unwrap();
        }
        out.push('\n');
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
                if case.compares(&field("code")) {
                    write!(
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
                    if case.fixes {
                        got.push_str(&official_fix(found));
                    }
                    got.push('\n');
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

fn official_fix(found: &serde_json::Value) -> String {
    let parts = found
        .pointer("/fix/replacements")
        .and_then(|parts| parts.as_array());
    let mut out = String::new();
    for part in parts.into_iter().flatten() {
        let field = |name: &str| part.get(name).unwrap();
        let mark = if field("insertionPoint") == "beforeStart" {
            '<'
        } else {
            '>'
        };
        write!(
            out,
            " {}@{}:{}-{}:{}{mark}{}",
            field("precedence"),
            field("line"),
            field("column"),
            field("endLine"),
            field("endColumn"),
            field("replacement")
        )
        .unwrap();
    }
    out
}

#[test]
fn long_lists_and_deep_nesting_take_linear_time() {
    let many = 40_000;
    let scripts = [
        format!("echo `{}`\n", "a $b\n".repeat(many)),
        format!("echo {}\n", "`a $b` ".repeat(many)),
        format!("declare {}\n", "a=$b ".repeat(many)),
        format!("echo {}\n", "{a,".repeat(many)),
        format!("echo {}\n", "[[:alpha:]".repeat(many)),
        format!("echo {}\n", "a*[b] ".repeat(many)),
        format!("a {}\n", "> f ".repeat(many)),
    ];
    for script in scripts {
        let started = std::time::Instant::now();
        drop(lint(Path::new("a.sh"), &script, LintOptions::default()));
        let start: String = script.chars().take(30).collect();
        assert!(started.elapsed().as_secs() < 30, "{start}");
    }
}
