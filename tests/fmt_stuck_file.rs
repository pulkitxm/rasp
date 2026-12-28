#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::Command;

#[path = "support/time_limit.rs"]
mod time_limit;

const FORMATTER: &str = r#"#!/bin/sh
case "$*" in
*--stdin*)
  echo "$*" >> "$LOG"
  case "$*" in *Slow.*) sleep 600 ;; esac
  cat > /dev/null
  echo ==================== >&2
  echo "x = 1"
  ;;
*batch.rb*)
  asked=$(cat)
  echo "$asked" >> "$LOG"
  case "$asked" in *Slow.*) sleep 600 ;; esac
  ;;
esac
"#;

struct Run {
    code: Option<i32>,
    texts: Vec<String>,
    report: String,
    log: String,
}

fn fmt(files: &[(&str, &str)]) -> (u64, Run) {
    time_limit::enough(
        4,
        |limit| fmt_within(limit, files),
        |run, _| {
            files
                .iter()
                .zip(&run.texts)
                .any(|((rel, _), text)| !rel.starts_with("Slow.") && text != "x = 1\n")
        },
    )
}

fn fmt_within(limit: u64, files: &[(&str, &str)]) -> Run {
    let dir = tempfile::tempdir().unwrap();
    let write = |rel: &Path, text: &str| std::fs::write(rel, text).unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    write(
        &dir.path().join("rasp.toml"),
        &format!("[limits]\ntimeout = {limit}\n"),
    );
    for (rel, text) in files {
        write(&dir.path().join(rel), text);
    }
    let tools = tempfile::tempdir().unwrap();
    let formatter = tools.path().join("rubocop");
    write(&formatter, FORMATTER);
    std::fs::set_permissions(&formatter, std::fs::Permissions::from_mode(0o755)).unwrap();
    let log = tools.path().join("runs.log");
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "."])
        .current_dir(dir.path())
        .env("RASP_RUBOCOP", &formatter)
        .env("RASP_CACHE_DIR", tools.path().join("cache"))
        .env("LOG", &log)
        .output()
        .unwrap();
    Run {
        texts: files
            .iter()
            .map(|(rel, _)| std::fs::read_to_string(dir.path().join(rel)).unwrap())
            .collect(),
        code: output.status.code(),
        report: String::from_utf8([output.stdout, output.stderr].concat()).unwrap(),
        log: std::fs::read_to_string(log).unwrap(),
    }
}

#[test]
fn a_file_that_the_formatter_never_finishes_fails_alone() {
    let names: Vec<String> = ["A", "B", "Slow", "Y", "Z"]
        .iter()
        .map(|name| format!("{name}.rb"))
        .collect();
    let files: Vec<(&str, &str)> = names
        .iter()
        .map(|name| (name.as_str(), "x  = 1\n"))
        .collect();
    let (limit, run) = fmt(&files);
    assert_eq!(
        run.texts,
        ["x = 1\n", "x = 1\n", "x  = 1\n", "x = 1\n", "x = 1\n"],
        "{}",
        run.report
    );
    assert!(
        run.report
            .contains(&format!("failed Slow.rb  rubocop timed out after {limit}s")),
        "{}",
        run.report
    );
    assert_eq!(run.code, Some(2), "{}", run.report);
    let halvings = 3;
    let stuck = run.log.lines().filter(|run| run.contains("Slow.")).count();
    assert!(
        (1..=1 + halvings).contains(&stuck),
        "{stuck} runs waited for the limit"
    );
}
