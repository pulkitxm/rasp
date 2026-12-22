#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests fail by panicking"
)]

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use rasp_shell::{LintOptions, lint};

struct Case {
    name: String,
    files: Vec<(PathBuf, String)>,
    want: String,
}

fn cases() -> Vec<Case> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/cases/sourced.txt");
    let text = std::fs::read_to_string(path).expect("case file");
    text.split("=== ")
        .skip(1)
        .map(|case| {
            let (name, body) = case.split_once('\n').expect("case header");
            let (files, want) = body.split_once("\n---\n").expect("case separator");
            let files = format!("{files}\n")
                .split("%% ")
                .skip(1)
                .map(|file| {
                    let (path, text) = file.split_once('\n').expect("file header");
                    (PathBuf::from(path), text.to_owned())
                })
                .collect();
            Case {
                name: name.to_owned(),
                files,
                want: want.trim_end().to_owned(),
            }
        })
        .collect()
}

fn plain(path: &str) -> String {
    Path::new(path)
        .components()
        .filter(|part| !matches!(part, Component::CurDir))
        .collect::<PathBuf>()
        .display()
        .to_string()
}

#[test]
fn files_given_together_are_followed() {
    for case in cases() {
        let source = |wanted: &Path| {
            let file = case.files.iter().find(|(path, _)| path == wanted);
            file.map(|(_, text)| text.clone())
        };
        let options = LintOptions {
            source: Some(&source),
            ..LintOptions::default()
        };
        let mut got = String::new();
        for (path, text) in &case.files {
            for found in lint(path, text, options).expect(&case.name) {
                let place = format!("{}:{}:{}", path.display(), found.line, found.column);
                writeln!(got, "{} {place}", found.code).unwrap();
            }
        }
        assert_eq!(got.trim_end(), case.want, "{}", case.name);
    }
}

#[test]
fn recorded_findings_match_the_official_linter() {
    let Some(program) = std::env::var_os("RASP_PARITY_SHELLCHECK") else {
        return;
    };
    for case in cases() {
        let folder = tempfile::tempdir().unwrap();
        for (path, text) in &case.files {
            let path = folder.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let output = Command::new(&program)
            .args(["--norc", "--format=json1"])
            .args(case.files.iter().map(|(path, _)| path))
            .current_dir(folder.path())
            .output()
            .unwrap();
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let found = report.get("comments").and_then(|found| found.as_array());
        let got: BTreeSet<String> = found
            .unwrap()
            .iter()
            .map(|found| {
                let field = |name: &str| found.get(name).unwrap().to_string().replace('"', "");
                let path = plain(&field("file"));
                format!(
                    "{} {path}:{}:{}",
                    field("code"),
                    field("line"),
                    field("column")
                )
            })
            .collect();
        let want: BTreeSet<String> = case.want.lines().map(str::to_owned).collect();
        assert_eq!(got, want, "{}", case.name);
    }
}
