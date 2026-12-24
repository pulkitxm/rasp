#![cfg(unix)]

use std::io::Write as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const JAVA: &str = r#"#!/bin/sh
case "$*" in *-version*) exit 0 ;; esac
echo "$*" >> "$LOG"
next=
for word in "$@"; do
  if [ "$next" = config ] && [ -f "$word" ]; then sed 's/^/config: /' "$word" >> "$LOG"; fi
  next=
  if [ "$word" = -c ]; then next=config; fi
done
case "$*" in *Slow.java*) sleep 30 ;; esac
for file in "$@"; do
  case "$file" in
  *Heavy.java) sleep 2; echo "[WARN] $file:1:1: Found. [Rule]" ;;
  *Deep.java)
    echo "java.lang.Error: Error was thrown while processing Deep.java" >&2
    echo "Caused by: java.lang.StackOverflowError" >&2
    exit 1 ;;
  *.java) echo "[WARN] $file:1:1: Found. [Rule]" ;;
  esac
done
echo "Audit done."
"#;

fn fake_java(dir: &Path) -> PathBuf {
    let path = dir.join("java");
    std::fs::write(&path, JAVA).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn lint(files: &[(&str, &str)]) -> (serde_json::Value, String) {
    lint_with(files, None)
}

fn lint_with(files: &[(&str, &str)], rules: Option<&str>) -> (serde_json::Value, String) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::write(dir.path().join("rasp.toml"), "[limits]\ntimeout = 1\n").unwrap();
    for (rel, text) in files {
        std::fs::write(dir.path().join(rel), text).unwrap();
    }
    let tools = tempfile::tempdir().unwrap();
    let log = tools.path().join("runs.log");
    let java = fake_java(tools.path());
    let checkstyle = rules.map_or_else(
        || java.clone(),
        |rules| {
            let path = tools.path().join("checkstyle.jar");
            let mut jar = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
            jar.start_file(
                "google_checks.xml",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            jar.write_all(rules.as_bytes()).unwrap();
            drop(jar.finish().unwrap());
            path
        },
    );
    let started = Instant::now();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json", "."])
        .current_dir(dir.path())
        .env("RASP_JAVA", java)
        .env("RASP_CHECKSTYLE", checkstyle)
        .env("RASP_CACHE_DIR", tools.path().join("cache"))
        .env("LOG", &log)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    assert!(started.elapsed() < Duration::from_secs(20));
    let value = serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!("{error}: {}", String::from_utf8_lossy(&output.stderr));
    });
    (value, std::fs::read_to_string(log).unwrap())
}

fn linted(value: &serde_json::Value) -> Vec<&str> {
    let mut paths: Vec<&str> = value["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|found| found["path"].as_str().unwrap())
        .collect();
    paths.sort_unstable();
    paths
}

#[test]
fn a_file_that_checkstyle_never_finishes_is_reported_and_the_others_are_linted() {
    let (value, _) = lint(&[
        ("A.java", "class A {}\n"),
        ("Slow.java", "class Slow {}\n"),
        ("Z.java", "class Z {}\n"),
    ]);
    assert_eq!(linted(&value), ["A.java", "Z.java"], "{value}");
    assert_eq!(value["summary"]["complete"], false, "{value}");
    assert_eq!(
        value["failed"][0]["message"],
        "checkstyle could not lint Slow.java: java timed out after 1s",
        "{value}"
    );
}

#[test]
fn one_hanging_file_in_a_full_batch_is_found_without_waiting_for_every_file() {
    let names: Vec<String> = (0..80).map(|at| format!("F{at:02}.java")).collect();
    let mut files: Vec<(&str, &str)> = names
        .iter()
        .map(|name| (name.as_str(), "class F {}\n"))
        .collect();
    files.push(("Slow.java", "class Slow {}\n"));
    let (value, _) = lint(&files);
    assert_eq!(linted(&value).len(), 80, "{value}");
    assert_eq!(value["failed"].as_array().unwrap().len(), 1, "{value}");
}

#[test]
fn a_file_that_overflows_the_stack_of_checkstyle_is_not_reported_as_clean() {
    let (value, _) = lint(&[
        ("A.java", "class A {}\n"),
        ("Deep.java", "class Deep {}\n"),
        ("Z.java", "class Z {}\n"),
    ]);
    assert_eq!(linted(&value), ["A.java", "Z.java"], "{value}");
    assert_eq!(value["summary"]["complete"], false, "{value}");
    assert_eq!(
        value["failed"][0]["message"],
        "checkstyle could not lint Deep.java: java ran into java.lang.StackOverflowError",
        "{value}"
    );
}

#[test]
fn a_large_file_runs_alone_so_that_its_time_limit_is_its_own() {
    let large = format!("class Large {{\n{}}}\n", "  int x;\n".repeat(20_000));
    let (value, runs) = lint(&[
        ("A.java", "class A {}\n"),
        ("Large.java", &large),
        ("Z.java", "class Z {}\n"),
    ]);
    assert_eq!(
        linted(&value),
        ["A.java", "Large.java", "Z.java"],
        "{value}"
    );
    let alone = runs
        .lines()
        .any(|run| run.ends_with(" Large.java") && !run.contains("A.java"));
    assert!(alone, "{runs}");
}

#[test]
fn a_large_file_gets_more_time_than_a_small_one() {
    let large = format!("class Heavy {{\n{}}}\n", "  int x;\n".repeat(80_000));
    let (value, _) = lint(&[("A.java", "class A {}\n"), ("Heavy.java", &large)]);
    assert_eq!(linted(&value), ["A.java", "Heavy.java"], "{value}");
    assert_eq!(value["summary"]["complete"], true, "{value}");
    let (value, _) = lint(&[
        ("A.java", "class A {}\n"),
        ("Heavy.java", "class Heavy {}\n"),
    ]);
    assert_eq!(linted(&value), ["A.java"], "{value}");
    assert_eq!(value["summary"]["complete"], false, "{value}");
}

const RULES: &str = r#"<module name="Checker">
<module name="SuppressWithPlainTextCommentFilter">
  <property name="checkFormat" value="LineLength"/>
  <property name="offCommentFormat" value='^.*"""\s*$'/>
</module>
<module name="LineLength"/>
</module>
"#;

#[test]
fn only_runs_with_a_text_block_pay_for_the_rules_about_them() {
    let names: Vec<String> = (0..300).map(|at| format!("F{at:03}.java")).collect();
    let block = "class Block { String x = \"\"\"\n  x\"\"\"; }\n";
    let mut files: Vec<(&str, &str)> = names
        .iter()
        .map(|name| (name.as_str(), "class F {}\n"))
        .collect();
    files.push(("Z.java", block));
    let (value, runs) = lint_with(&files, Some(RULES));
    assert_eq!(linted(&value).len(), 301, "{value}");
    let runs_of = |config: &str| -> Vec<String> {
        runs.lines()
            .filter(|run| run.contains(".java") && run.contains(config))
            .map(str::to_owned)
            .collect()
    };
    let (all, whole) = (runs_of(" -c "), runs_of(" -c /google_checks.xml "));
    assert_eq!((all.len(), whole.len()), (2, 1), "{runs}");
    assert!(whole.iter().all(|run| run.contains("Z.java")), "{runs}");
    assert!(
        runs.contains("config: <module name=\"LineLength\"/>"),
        "{runs}"
    );
    assert!(
        !runs.contains("SuppressWithPlainTextCommentFilter"),
        "{runs}"
    );
    let (_, runs) = lint_with(
        &[("A.java", "class A {}\n"), ("Z.java", block)],
        Some(RULES),
    );
    let runs: Vec<&str> = runs.lines().filter(|run| run.contains(".java")).collect();
    assert_eq!(runs.len(), 1, "{runs:?}");
}

#[test]
fn rules_without_a_filter_for_text_blocks_are_used_as_they_are() {
    let rules = "<module name=\"Checker\"><module name=\"LineLength\"/></module>\n";
    let (value, runs) = lint_with(&[("A.java", "class A {}\n")], Some(rules));
    assert_eq!(linted(&value), ["A.java"], "{value}");
    assert!(runs.contains("-c /google_checks.xml"), "{runs}");
}
