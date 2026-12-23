#![expect(clippy::expect_used, reason = "tests fail by panicking")]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use rasp_shell::{Formatter, LintOptions, Severity, decode, lint};

type Place = (u64, u64, u64, u64, u64, String);

fn files() -> Vec<PathBuf> {
    let Some(list) = std::env::var_os("RASP_PARITY_SHELL_FILES") else {
        return Vec::new();
    };
    std::fs::read_to_string(list)
        .expect("a list with one path in each line")
        .lines()
        .map(PathBuf::from)
        .collect()
}

fn official_findings(tool: &Path, file: &Path) -> Option<BTreeSet<Place>> {
    let output = Command::new(tool)
        .args(["--norc", "-f", "json1"])
        .arg(file)
        .output()
        .expect("the official linter");
    let found: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
    let number = |found: &serde_json::Value, name: &str| found.get(name)?.as_u64();
    found
        .get("comments")?
        .as_array()?
        .iter()
        .map(|found| {
            Some((
                number(found, "line")?,
                number(found, "column")?,
                number(found, "endLine")?,
                number(found, "endColumn")?,
                number(found, "code")?,
                found.get("level")?.as_str()?.to_owned(),
            ))
        })
        .collect()
}

fn our_findings(file: &Path) -> Result<BTreeSet<Place>, String> {
    let bytes = std::fs::read(file).map_err(|error| error.to_string())?;
    let found = lint(file, &decode(&bytes), LintOptions::default())?;
    let places = found.into_iter().map(|found| {
        let level = match found.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "info",
            Severity::Style => "style",
        };
        (
            found.line as u64,
            found.column as u64,
            found.end_line as u64,
            found.end_column as u64,
            u64::from(found.code),
            level.to_owned(),
        )
    });
    Ok(places.collect())
}

#[test]
fn findings_on_a_list_of_files() {
    let Some(tool) = std::env::var_os("RASP_PARITY_SHELLCHECK").map(PathBuf::from) else {
        return;
    };
    let (mut same, mut missed, mut extra, mut differ, mut failed) = (0, 0, 0, 0, 0);
    for file in files() {
        let Some(official) = official_findings(&tool, &file) else {
            failed += 1;
            continue;
        };
        let ours = our_findings(&file).unwrap_or_else(|error| {
            println!("not read: {}: {error}", file.display());
            BTreeSet::new()
        });
        same += ours.intersection(&official).count();
        missed += official.difference(&ours).count();
        extra += ours.difference(&official).count();
        if ours != official {
            differ += 1;
            println!("differs: {}", file.display());
        }
    }
    println!(
        "same {same}, missed {missed}, extra {extra}, files that differ {differ}, no answer from the official tool {failed}"
    );
}

#[test]
fn formatting_on_a_list_of_files() {
    let Some(tool) = std::env::var_os("RASP_PARITY_SHFMT").map(PathBuf::from) else {
        return;
    };
    let formatter = Formatter::default();
    let (mut same, mut refused, mut differ) = (0, 0, 0);
    for file in files() {
        let bytes = std::fs::read(&file).expect("a script");
        let official = Command::new(&tool).arg(&file).output().expect("shfmt");
        let ours = std::str::from_utf8(&bytes)
            .map_err(|error| error.to_string())
            .and_then(|text| formatter.format(&file, text, None));
        if let Ok(once) = &ours {
            assert_eq!(
                formatter.format(&file, once, None).as_ref(),
                Ok(once),
                "{}",
                file.display()
            );
        }
        match (official.status.success(), ours) {
            (true, Ok(ours)) if ours.as_bytes() == official.stdout => same += 1,
            (false, Err(_)) => refused += 1,
            _ => {
                differ += 1;
                println!("differs: {}", file.display());
            }
        }
    }
    println!("same {same}, both refuse {refused}, differ {differ}");
}
