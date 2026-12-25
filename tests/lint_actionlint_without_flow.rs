#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::process::Command;

const ACTIONLINT: &str = r#"#!/bin/sh
for file; do :; done
case "$*" in *"-shellcheck= "*) checked= ;; *) checked=1 ;; esac
finding() {
  printf '{"message":"%s","filepath":"%s","line":1,"column":1,"kind":"%s","end_column":1}' "$1" "$file" "$2"
}
own=$(finding "own" "events")
if [ -z "$checked" ]; then echo "[$own]"; exit 1; fi
case "$SHELLCHECK_OPTS $file" in
  *--extended-analysis=false*worst*) sleep 30 ;;
  *--extended-analysis=false*)
    echo "[$own,$(finding "shellcheck reported issue in this script: SC2086:info:1:1: a guess" shellcheck),$(finding "shellcheck reported issue in this script: SC2046:info:1:1: kept" shellcheck)]"
    exit 1 ;;
esac
sleep 30
"#;

#[test]
fn a_workflow_whose_script_never_ends_is_linted_without_data_flow() {
    let project = tempfile::tempdir().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let actionlint = tools.path().join("actionlint");
    std::fs::write(&actionlint, ACTIONLINT).unwrap();
    std::fs::set_permissions(&actionlint, std::fs::Permissions::from_mode(0o755)).unwrap();
    let workflows = project.path().join(".github/workflows");
    std::fs::create_dir_all(&workflows).unwrap();
    for name in ["deep.yml", "worst.yml"] {
        std::fs::write(workflows.join(name), "on: push\n").unwrap();
    }
    std::fs::write(project.path().join("rasp.toml"), "[limits]\ntimeout = 2\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json"])
        .current_dir(project.path())
        .env("RASP_ACTIONLINT", &actionlint)
        .env("RASP_NO_CACHE", "1")
        .env_remove("SHELLCHECK_OPTS")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let found: Vec<(&str, &str)> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|found| {
            let text = |key: &str| found[key].as_str().unwrap();
            (
                text("path").rsplit_once('/').unwrap().1,
                text("rule").rsplit_once('/').unwrap().1,
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            ("deep.yml", "events"),
            ("deep.yml", "shellcheck"),
            ("worst.yml", "events"),
        ],
        "{report}"
    );
    let failed: Vec<&str> = report["failed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|failed| failed["message"].as_str().unwrap())
        .collect();
    assert_eq!(failed.len(), 2, "{report}");
    assert!(
        failed[0].contains("deep.yml: actionlint timed out after 2s while ShellCheck followed"),
        "{failed:?}"
    );
    assert!(
        failed[1].contains(
            "worst.yml: actionlint timed out after 2s, so the file was linted without ShellCheck"
        ),
        "{failed:?}"
    );
}
