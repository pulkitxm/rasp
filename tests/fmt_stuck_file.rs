#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::Command;

#[path = "support/time_limit.rs"]
mod time_limit;

const FORMATTER: &str = r#"#!/bin/sh
case "$*" in *-version*) exit 0 ;; esac
echo "$*" >> "$LOG"
case "$*" in *Slow.*) sleep 600 ;; esac
for file in "$@"; do
  case "$file" in *.kt) echo formatted > "$file" ;; esac
done
"#;

struct Run {
    limit: u64,
    texts: Vec<String>,
    report: String,
    code: Option<i32>,
    log: String,
}

fn fmt(files: &[(&str, &str)]) -> Run {
    let (_, run) = time_limit::enough(
        4,
        |limit| fmt_within(limit, files),
        |run, _| {
            files
                .iter()
                .zip(&run.texts)
                .any(|((rel, _), text)| !rel.starts_with("Slow.") && text != "formatted\n")
        },
    );
    run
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
    let formatter = tools.path().join("formatter");
    write(&formatter, FORMATTER);
    std::fs::set_permissions(&formatter, std::fs::Permissions::from_mode(0o755)).unwrap();
    let log = tools.path().join("runs.log");
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "."])
        .current_dir(dir.path())
        .env("RASP_JAVA", &formatter)
        .env("RASP_KTLINT", &formatter)
        .env("RASP_CACHE_DIR", tools.path().join("cache"))
        .env("LOG", &log)
        .output()
        .unwrap();
    Run {
        limit,
        texts: files
            .iter()
            .map(|(rel, _)| std::fs::read_to_string(dir.path().join(rel)).unwrap())
            .collect(),
        report: String::from_utf8([output.stdout, output.stderr].concat()).unwrap(),
        code: output.status.code(),
        log: std::fs::read_to_string(log).unwrap(),
    }
}

#[test]
fn a_file_that_the_formatter_never_finishes_fails_alone() {
    let names = ["A.kt", "B.kt", "Slow.kt", "Y.kt", "Z.kt"];
    let run = fmt(&names.map(|name| (name, "x\n")));
    assert_eq!(
        run.texts,
        [
            "formatted\n",
            "formatted\n",
            "x\n",
            "formatted\n",
            "formatted\n"
        ],
        "{}",
        run.report
    );
    assert!(
        run.report.contains(&format!(
            "Slow.kt  formatter timed out after {}s",
            run.limit
        )),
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

#[test]
fn a_large_file_is_formatted_in_a_run_of_its_own() {
    let text = "x\n".repeat(100_000);
    let run = fmt(&[("A.kt", "x\n"), ("Large.kt", &text)]);
    assert_eq!(run.texts, ["formatted\n", "formatted\n"], "{}", run.report);
    assert_eq!(run.code, Some(0), "{}", run.report);
    let alone = |line: &str| line.ends_with("Large.kt") && !line.contains(" A.kt ");
    assert!(run.log.lines().any(alone), "{}", run.log);
}
