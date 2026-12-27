#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "support/time_limit.rs"]
mod time_limit;

const JAVA: &str = r#"#!/bin/sh
case "$*" in *-version*) exit 0 ;; esac
echo "$*" >> "$LOG"
case "$*" in *PmdCli*)
  code=0
  bad=
  case "$*" in *Bad.java*)
    code=5
    bad='{"filename": "Bad.java", "message": "ParseException"}' ;;
  esac
  case "$*" in *Quoted.java*)
    code=5
    bad='{"filename": "Quoted.java", "message": "PmdXPathException"}'
    echo 'class Quoted { void run() throws java.lang.OutOfMemoryError {} }' >&2 ;;
  esac
  case "$*" in *Logged.java*)
    code=1
    bad='{"filename": "Logged.java", "message": "SemanticException"}'
    echo '[main] ERROR net.sourceforge.pmd.cli - Exiting with an error' >&2 ;;
  esac
  case "$*" in *Worker.java*)
    code=1
    echo 'Exception in thread "main" java.lang.NoClassDefFoundError: a/B' >&2 ;;
  esac
  case "$*" in *Strict.java*) touch "$LOG.strict" ;; esac
  if [ -e "$LOG.strict" ]; then
    for file in "$@"; do
      case "$file" in
      Worker.java) ;;
      *.java)
        bad="$bad${bad:+,}{\"filename\": \"$file\", \"message\": \"IllegalStateException: a rule broke\"}" ;;
      esac
    done
  fi
  echo "{\"files\": [], \"processingErrors\": [$bad]}"; exit "$code" ;;
esac
case "$*" in *Broken.java*) touch "$LOG.broken" ;; esac
if [ -e "$LOG.broken" ]; then
  echo 'Exception in thread "main" java.lang.NoClassDefFoundError: a/B' >&2; exit 1
fi
case "$*" in *Thrown.java*)
  echo '<file name="Thrown.java">'
  echo '<error line="1" column="1" severity="warning" message="Unused @throws tag for java.lang.OutOfMemoryError." source="RuleCheck"/>'
  echo '</file>'
  echo '</checkstyle>'; exit 0 ;;
esac
case "$*" in *Agent.java*)
  echo 'Exception in thread "agent" java.net.ConnectException: Connection refused' >&2 ;;
esac
case "$*" in *Slow*.java*) sleep 600 ;; esac
for file in "$@"; do
  case "$file" in *Steady*.java) sleep 1 ;; esac
done
case "$*" in *Hungry.java*)
  echo '# There is insufficient memory for the Java Runtime Environment to continue.'; exit 1 ;;
esac
case "$*" in *Crash.java*)
  for file in "$@"; do
    case "$file" in
      Crash.java) echo 'Exception in thread "main" java.lang.OutOfMemoryError: Java heap space' >&2; exit 1 ;;
      *.java) printf '<file name="%s">\n<error line="1" column="1" severity="warning" message="Found." source="RuleCheck"/>\n</file>\n' "$file" ;;
    esac
  done ;;
esac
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

const OWN_RULES: &str = "[lint.java]\nengine = \"pmd\"\nconfig = \"rules.xml\"\n";

const OWN_RULE: &str = r#"<ruleset name="own">
  <description>Own</description>
  <rule name="Own" language="java" message="Own" class="org.example.OwnRule">
    <description>Own</description>
  </rule>
</ruleset>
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
                    said.contains("timed out") && !said.contains("Slow")
                })
            })
        },
    );
    (limit, value, runs)
}

fn lint_within(limit: u64, files: &[(&str, &str)]) -> (serde_json::Value, String) {
    lint_with(&format!("[limits]\ntimeout = {limit}\n"), files)
}

fn lint_with(config: &str, files: &[(&str, &str)]) -> (serde_json::Value, String) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::write(dir.path().join("rasp.toml"), config).unwrap();
    std::fs::write(dir.path().join("checkstyle.xml"), OWN_CHECK).unwrap();
    std::fs::write(dir.path().join("rules.xml"), OWN_RULE).unwrap();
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
        .env("RASP_PMD", tools.path().join("java"))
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
fn a_file_that_crashes_java_costs_no_finding_of_another_file() {
    let (_, value, _) = lint(&[
        ("A.java", "class A {}\n"),
        ("B.java", "class B {}\n"),
        ("Crash.java", "class Crash {}\n"),
        ("Y.java", "class Y {}\n"),
        ("Z.java", "class Z {}\n"),
    ]);
    assert_eq!(
        linted(&value),
        ["A.java", "B.java", "Y.java", "Z.java"],
        "{value}"
    );
    assert_eq!(value["summary"]["complete"], false, "{value}");
    let failed = value["failed"][0]["message"].as_str().unwrap();
    assert!(
        failed.starts_with("checkstyle could not lint Crash.java: java ran into")
            && failed.contains("OutOfMemoryError"),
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
    let stuck = runs.lines().filter(|run| run.contains("Slow.java")).count();
    assert_eq!(stuck, 2, "{stuck} runs waited for the limit");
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
    for (stopped, runs) in [("Deep", 2), ("Gone", 2), ("Hidden", 6)] {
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

#[test]
fn a_finding_that_names_an_error_is_no_crash() {
    let (_, value, _) = lint(&[("Thrown.java", "class Thrown {}\n")]);
    assert_eq!(linted(&value), ["Thrown.java"], "{value}");
    assert_eq!(value["summary"]["complete"], true, "{value}");
}

#[test]
fn an_exception_beside_a_finished_audit_costs_no_finding() {
    let (_, value, runs) = lint(&[
        ("A.java", "class A {}\n"),
        ("Agent.java", "class Agent {}\n"),
    ]);
    assert_eq!(linted(&value), ["A.java", "Agent.java"], "{value}");
    assert_eq!(value["summary"]["complete"], true, "{value}");
    assert_eq!(runs.lines().count(), 1, "{runs}");
}

#[test]
fn a_file_that_ends_pmd_is_not_called_clean() {
    let (value, _) = lint_with(
        OWN_RULES,
        &[
            ("A.java", "class A {}\n"),
            ("Bad.java", "class {}\n"),
            ("Worker.java", "class Worker {}\n"),
        ],
    );
    assert_eq!(linted(&value), ["Bad.java", "Worker.java"], "{value}");
    assert_eq!(value["summary"]["complete"], false, "{value}");
    assert_eq!(value["failed"].as_array().unwrap().len(), 2, "{value}");
    let failed = value["failed"][1]["message"].as_str().unwrap();
    assert!(
        failed.starts_with("pmd could not lint Worker.java: java ran into"),
        "{value}"
    );
}

#[test]
fn a_rule_that_fails_on_every_file_does_not_hide_which_file_ends_pmd() {
    let (value, _) = lint_with(
        OWN_RULES,
        &[
            ("A.java", "class A {}\n"),
            ("Strict.java", "class Strict {}\n"),
            ("Worker.java", "class Worker {}\n"),
        ],
    );
    let failed: Vec<&str> = value["failed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|failed| failed["message"].as_str().unwrap())
        .collect();
    assert_eq!(failed.len(), 3, "{value}");
    for (message, start) in failed.iter().zip([
        "pmd could not lint A.java: IllegalStateException",
        "pmd could not lint Strict.java: IllegalStateException",
        "pmd could not lint Worker.java: java ran into java.lang.NoClassDefFoundError",
    ]) {
        assert!(message.starts_with(start), "{value}");
    }
}

#[test]
fn a_file_that_pmd_reports_as_broken_is_a_finding_and_no_crash() {
    for (name, started) in [("Quoted.java", 4), ("Logged.java", 1)] {
        let (value, runs) = lint_with(
            OWN_RULES,
            &[("A.java", "class A {}\n"), (name, "class B {}\n")],
        );
        assert_eq!(linted(&value), [name], "{value}");
        let failed = value["failed"].as_array().unwrap();
        assert_eq!(failed.len(), 1, "{value}");
        let failed = failed[0]["message"].as_str().unwrap();
        assert!(
            failed.contains(name) && failed.contains("Exception"),
            "{value}"
        );
        assert_eq!(runs.lines().count(), started, "{runs}");
    }
}

#[test]
fn a_java_that_never_works_is_started_twice_and_reported_once() {
    let names: Vec<String> = (0..40).map(|n| format!("Broken{n}.java")).collect();
    let mut files: Vec<(&str, &str)> = names.iter().map(|name| (&**name, "class A {}\n")).collect();
    files.push(("Broken.java", "class A {}\n"));
    let (_, value, runs) = lint(&files);
    assert_eq!(runs.lines().count(), 2, "{runs}");
    assert_eq!(value["failed"].as_array().unwrap().len(), 1, "{value}");
    assert_eq!(value["summary"]["complete"], false, "{value}");
}

#[test]
fn a_file_that_leaves_java_without_memory_keeps_the_findings_of_the_others() {
    let (_, value, _) = lint(&[
        ("A.java", "class A {}\n"),
        ("Hungry.java", "class Hungry {}\n"),
        ("Z.java", "class Z {}\n"),
    ]);
    assert_eq!(linted(&value), ["A.java", "Z.java"], "{value}");
    assert!(
        value["failed"].to_string().contains("Hungry.java"),
        "{value}"
    );
}

fn hanging_among(files: usize, hanging: usize) {
    let names: Vec<String> = (0..files)
        .map(|n| {
            if n < hanging {
                format!("Slow{n:02}.java")
            } else {
                format!("Fine{n:02}.java")
            }
        })
        .collect();
    let written: Vec<(&str, &str)> = names.iter().map(|name| (&**name, "class A {}\n")).collect();
    let (_, value, runs) = lint(&written);
    assert_eq!(runs.lines().count(), files + 2, "{runs}");
    assert_eq!(linted(&value).len(), files - hanging, "{value}");
    assert_eq!(
        value["failed"].as_array().unwrap().len(),
        hanging,
        "{value}"
    );
    assert_eq!(value["summary"]["complete"], false, "{value}");
}

#[test]
fn a_batch_with_hanging_files_is_retried_one_file_at_a_time() {
    hanging_among(16, 3);
}

#[test]
fn a_batch_where_every_file_hangs_costs_one_limit_per_file() {
    hanging_among(8, 8);
}

#[test]
fn a_batch_that_is_only_slow_loses_no_finding() {
    let names: Vec<String> = (0..8).map(|n| format!("Steady{n}.java")).collect();
    let files: Vec<(&str, &str)> = names.iter().map(|name| (&**name, "class A {}\n")).collect();
    let (value, runs) = lint_within(4, &files);
    assert_eq!(linted(&value).len(), 8, "{value}");
    assert_eq!(value["summary"]["complete"], true, "{value}");
    assert_eq!(runs.lines().count(), 10, "{runs}");
}
