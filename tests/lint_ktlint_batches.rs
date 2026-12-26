#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::process::Command;

const JAVA: &str = r#"#!/bin/sh
case "$*" in *-version*) exit 0 ;; esac
id=$$
for arg in "$@"; do
  printf '%s\n' "$arg" >> "$LOG.$id"
  case "$arg" in --reporter=json,output=*) report=${arg#--reporter=json,output=} ;; esac
done
{
  printf '['
  between=
  for arg in "$@"; do
    case "$arg" in
      *.kt)
        printf '%s{"file":"%s","errors":[{"line":1,"column":1,"message":"seen","rule":"standard:test"}]}' "$between" "$arg"
        between=,
        ;;
    esac
  done
  printf ']'
} > "$report"
exit 1
"#;

fn lint(options: Option<&str>) -> (usize, Vec<Vec<String>>) {
    let project = tempfile::tempdir().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let java = tools.path().join("java");
    std::fs::write(&java, JAVA).unwrap();
    std::fs::set_permissions(&java, std::fs::Permissions::from_mode(0o755)).unwrap();
    let jar = tools.path().join("ktlint.jar");
    std::fs::write(&jar, "").unwrap();
    std::fs::create_dir_all(project.path().join("a b")).unwrap();
    for at in 0..300 {
        std::fs::write(project.path().join(format!("a b/{at}.kt")), "val a = 1\n").unwrap();
    }
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(["lint", "--output-format", "json"])
        .current_dir(project.path())
        .env("RASP_JAVA", &java)
        .env("RASP_KTLINT", &jar)
        .env("RASP_NO_CACHE", "1")
        .env("LOG", tools.path().join("run"))
        .env_remove("JAVA_TOOL_OPTIONS")
        .env_remove("JDK_JAVA_OPTIONS")
        .env_remove("_JAVA_OPTIONS")
        .env_remove("GITHUB_ACTIONS");
    if let Some(options) = options {
        _ = command.env("JAVA_TOOL_OPTIONS", options);
    }
    let output = command.output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {output:?}"));
    let found: std::collections::BTreeSet<&str> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|found| found["rule"] == "ktlint/standard/test")
        .map(|found| found["path"].as_str().unwrap())
        .collect();
    let runs = std::fs::read_dir(tools.path())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.file_stem().is_some_and(|name| name == "run"))
        .map(|path| {
            std::fs::read_to_string(path)
                .unwrap()
                .lines()
                .map(str::to_owned)
                .collect()
        })
        .collect();
    (found.len(), runs)
}

#[test]
fn kotlin_files_are_shared_out_and_every_one_is_reported() {
    let (found, runs) = lint(None);
    assert_eq!(found, 300);
    assert!((2..=10).contains(&runs.len()), "{}", runs.len());
    let named = runs.iter().flatten().filter(|arg| arg.starts_with("a b/"));
    assert_eq!(named.count(), 300);
}

#[test]
fn a_collector_the_user_chose_is_kept() {
    let (found, runs) = lint(Some("-XX:+UseZGC -Xss2m"));
    assert_eq!(found, 300);
    for run in &runs {
        assert!(
            !run.iter()
                .any(|arg| arg.starts_with("-XX:") && arg.contains("GC")),
            "{run:?}"
        );
        assert!(!run.iter().any(|arg| arg.starts_with("-Xss")), "{run:?}");
    }
}
