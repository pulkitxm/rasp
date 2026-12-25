#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

const FAKE: &str = r#"#!/bin/sh
echo "${PWD#"$PROJECT"}" >> "$FAKE_LOG"
case "$PWD" in
  */broken) echo boom >&2; exit 137 ;;
  */hangs) exec sleep 60 ;;
esac
printf '{"issues":[{"rule":{"name":"fake","severity":"warning"},"message":"seen","range":{"filename":"main.tf","start":{"line":1,"column":1},"end":{"line":1,"column":2}}}],"errors":[]}'
"#;

const PLUGIN: &str = "plugin \"acme\" {\n  enabled = true\n}\n";

fn write(root: &Path, name: &str, text: &str) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn project(root: &Path, modules: &[&str]) -> PathBuf {
    let project = root.join("a project");
    std::fs::create_dir_all(project.join(".git")).unwrap();
    write(&project, ".tflint.hcl", PLUGIN);
    for module in modules {
        write(&project, &format!("{module}main.tf"), "locals {}\n");
    }
    project
}

fn lint(root: &Path, project: &Path) -> (serde_json::Value, Vec<String>) {
    let fake = root.join("tflint");
    std::fs::write(&fake, FAKE).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--format", "json"])
        .current_dir(project)
        .env_remove("GITHUB_ACTIONS")
        .env("RASP_TFLINT", &fake)
        .env("FAKE_LOG", root.join("calls.log"))
        .env("PROJECT", project)
        .env("RASP_CACHE_DIR", root.join("cache"))
        .output()
        .unwrap();
    let log = std::fs::read_to_string(root.join("calls.log")).unwrap();
    let mut calls: Vec<String> = log.lines().map(ToOwned::to_owned).collect();
    calls.sort_unstable();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let is_complete = report["summary"]["complete"] == true;
    let expected = if is_complete { 0 } else { 2 };
    assert_eq!(output.status.code(), Some(expected), "{report}");
    (report, calls)
}

fn seen_by_the_plugin(report: &serde_json::Value) -> Vec<&str> {
    report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|found| found["rule"] == "tflint/fake")
        .filter_map(|found| found["path"].as_str())
        .collect()
}

#[test]
fn tflint_starts_only_for_folders_with_a_module() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let project = project(&root, &["", "infra/", "infra/two words/"]);
    write(&project, "src/notes.txt", "");
    write(&project, "tests/net.tftest.hcl", "");
    write(&project, "envs/prod.auto.tfvars", "region = \"x\"\n");
    write(&project, ".hidden/main.tf", "locals {}\n");
    let (report, calls) = lint(&root, &project);
    assert_eq!(calls, ["", "/infra", "/infra/two words"], "{report}");
    let mut seen = seen_by_the_plugin(&report);
    seen.sort_unstable();
    assert_eq!(
        seen,
        ["infra/main.tf", "infra/two words/main.tf", "main.tf"],
        "{report}"
    );
}

#[test]
fn a_folder_where_tflint_stops_keeps_the_findings_of_the_others() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let project = project(&root, &["broken/", "infra/"]);
    let (report, _) = lint(&root, &project);
    assert_eq!(seen_by_the_plugin(&report), ["infra/main.tf"], "{report}");
    let failed = report["failed"].to_string();
    assert!(failed.contains("broken/main.tf"), "{report}");
    assert!(failed.contains("boom"), "{report}");
    assert!(!failed.contains("infra/main.tf"), "{report}");
    assert_eq!(report["summary"]["complete"], false, "{report}");
}

#[test]
fn one_folder_that_hangs_does_not_stop_the_others() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let project = project(&root, &["a/", "hangs/", "x/"]);
    write(&project, "rasp.toml", "[limits]\ntimeout = 2\n");
    let (report, calls) = lint(&root, &project);
    assert_eq!(calls, ["/a", "/hangs", "/x"], "{report}");
    let mut seen = seen_by_the_plugin(&report);
    seen.sort_unstable();
    assert_eq!(seen, ["a/main.tf", "x/main.tf"], "{report}");
    let failed = report["failed"].to_string();
    assert!(failed.contains("hangs/main.tf"), "{report}");
    assert!(failed.contains("timed out after 6s"), "{report}");
    assert_eq!(report["summary"]["complete"], false, "{report}");
}
