#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "support/time_limit.rs"]
mod time_limit;

const JAVA: &str = r#"#!/bin/sh
case "$*" in *-version*) exit 0 ;; esac
echo "$*" >> "$LOG"
case "$*" in *Slow.java*) sleep 600 ;; esac
for file in "$@"; do
  case "$file" in
  *Deep.java)
    echo "Exception in thread \"main\" java.lang.Error: Error was thrown while processing Deep.java" >&2
    echo "Caused by: java.lang.StackOverflowError" >&2
    echo "</checkstyle>"
    exit 1 ;;
  *Gone.java | *Hidden.java)
    echo "Exception in thread \"main\" java.lang.Error: Error was thrown while processing ${file%Hidden.java}" >&2
    echo "	at com.puppycrawl.tools.checkstyle.Checker.processFiles(Checker.java:336)" >&2
    echo "Caused by: java.lang.NoClassDefFoundError: java/sql/Date" >&2
    echo "</checkstyle>"
    exit 1 ;;
  *Killed.java) kill -9 $$ ;;
  *.java) printf '<file name="%s">\n<error line="1" column="1" severity="warning" message="Found." source="RuleCheck"/>\n</file>\n' "$file" ;;
  esac
done
echo "</checkstyle>"
"#;

const OWN_CHECK: &str = r#"<module name="Checker">
  <module name="TreeWalker">
    <module name="org.example.OwnCheck"/>
  </module>
</module>
"#;

fn fake_java(dir: &Path) -> PathBuf {
    let path = dir.join("java");
    std::fs::write(&path, JAVA).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn lint(files: &[(&str, &str)]) -> (u64, serde_json::Value, String) {
    let (limit, (value, runs)) = time_limit::enough(
        10,
        |limit| lint_within(limit, files),
        |(value, _), _| {
            value["failed"].as_array().is_some_and(|failed| {
                failed.iter().any(|failed| {
                    let said = failed["message"].as_str().unwrap();
                    said.contains("timed out") && !said.contains("Slow.java")
                })
            })
        },
    );
    (limit, value, runs)
}

fn lint_within(limit: u64, files: &[(&str, &str)]) -> (serde_json::Value, String) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::write(
        dir.path().join("rasp.toml"),
        format!("[limits]\ntimeout = {limit}\n"),
    )
    .unwrap();
    std::fs::write(dir.path().join("checkstyle.xml"), OWN_CHECK).unwrap();
    for (rel, text) in files {
        std::fs::write(dir.path().join(rel), text).unwrap();
    }
    let tools = tempfile::tempdir().unwrap();
    let log = tools.path().join("runs.log");
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json", "."])
        .current_dir(dir.path())
        .env("RASP_JAVA", fake_java(tools.path()))
        .env("RASP_CHECKSTYLE", tools.path().join("java"))
        .env("RASP_CACHE_DIR", tools.path().join("cache"))
        .env("LOG", &log)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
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
    let (limit, value, _) = lint(&[
        ("A.java", "class A {}\n"),
        ("Slow.java", "class Slow {}\n"),
        ("Z.java", "class Z {}\n"),
    ]);
    assert_eq!(linted(&value), ["A.java", "Z.java"], "{value}");
    assert_eq!(value["summary"]["complete"], false, "{value}");
    assert_eq!(
        value["failed"][0]["message"],
        format!("checkstyle could not lint Slow.java: java timed out after {limit}s"),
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
    let (_, value, runs) = lint(&files);
    assert_eq!(linted(&value).len(), 80, "{value}");
    assert_eq!(value["failed"].as_array().unwrap().len(), 1, "{value}");
    let halvings = 7;
    let stuck = runs.lines().filter(|run| run.contains("Slow.java")).count();
    assert!(stuck <= 1 + halvings, "{stuck} runs waited for the limit");
}

#[test]
fn a_file_that_overflows_the_stack_of_checkstyle_is_not_reported_as_clean() {
    let (_, value, _) = lint(&[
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
fn any_error_that_ends_checkstyle_leaves_out_only_its_own_file() {
    for (stopped, runs) in [("Deep", 2), ("Gone", 2), ("Hidden", 5)] {
        let name = format!("{stopped}.java");
        let (_, value, log) = lint(&[
            ("A.java", "class A {}\n"),
            (&name, "class Stopped {}\n"),
            ("Y.java", "class Y {}\n"),
            ("Z.java", "class Z {}\n"),
        ]);
        assert_eq!(linted(&value), ["A.java", "Y.java", "Z.java"], "{value}");
        assert_eq!(value["summary"]["complete"], false, "{value}");
        assert_eq!(value["failed"].as_array().unwrap().len(), 1, "{value}");
        let error = if stopped == "Deep" {
            "java.lang.StackOverflowError"
        } else {
            "java.lang.NoClassDefFoundError: java/sql/Date"
        };
        assert_eq!(
            value["failed"][0]["message"],
            format!("checkstyle could not lint {name}: java ran into {error}")
        );
        assert_eq!(log.lines().count(), runs, "{log}");
    }
}

#[test]
fn a_file_that_kills_checkstyle_after_it_printed_findings_is_not_reported_as_clean() {
    let (_, value, _) = lint(&[
        ("A.java", "class A {}\n"),
        ("Killed.java", "class Killed {}\n"),
        ("Z.java", "class Z {}\n"),
    ]);
    assert_eq!(linted(&value), ["A.java", "Z.java"], "{value}");
    assert_eq!(value["summary"]["complete"], false, "{value}");
    assert_eq!(
        value["failed"][0]["message"],
        "checkstyle could not lint Killed.java: java ran into a signal that ended it early",
        "{value}"
    );
}

#[test]
fn a_large_file_runs_alone_so_that_its_time_limit_is_its_own() {
    let large = format!("class Large {{\n{}}}\n", "  int x;\n".repeat(20_000));
    let (_, value, runs) = lint(&[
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
