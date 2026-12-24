#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

const FAKE: &str = r#"#!/bin/sh
echo "$*" >> "$FAKE_LOG"
folder=
config=
for argument in "$@"; do
  case "$argument" in
    --chdir=.) folder= ;;
    --chdir=*) folder="${argument#--chdir=}/" ;;
    --config=*) config="${argument#--config=}" ;;
  esac
done
case "$folder" in
  broken/) echo boom >&2; exit 137 ;;
  hangs*) exec sleep 60 ;;
esac
if [ -s "$config" ]; then
  printf '{"issues":[],"errors":[%s]}' "$(cat "$config")"
  exit 1
fi
if [ -f "${folder}wrong.json" ]; then
  printf '{"issues":[],"errors":[%s]}' "$(cat "${folder}wrong.json")"
  exit 1
fi
printf '{"issues":[{"rule":{"name":"fake","severity":"warning"},"message":"seen","range":{"filename":"%smain.tf","start":{"line":1,"column":1},"end":{"line":1,"column":2}}}],"errors":[]}' "$folder"
"#;

fn write(root: &Path, name: &str, text: &str) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn project(root: &Path, modules: &[&str]) -> PathBuf {
    let project = root.join("a project");
    for module in modules {
        write(&project, &format!("{module}main.tf"), "locals {}\n");
    }
    write(&project, ".gitignore", "node_modules\n");
    _ = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&project)
        .status()
        .unwrap();
    project
}

fn lint(root: &Path, project: &Path) -> (String, Vec<String>) {
    lint_named(root, project, &[])
}

fn lint_named(root: &Path, project: &Path, files: &[&str]) -> (String, Vec<String>) {
    let fake = root.join("tflint");
    std::fs::write(&fake, FAKE).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--format", "json"])
        .args(files)
        .current_dir(project)
        .env_remove("GITHUB_ACTIONS")
        .env("RAYON_NUM_THREADS", "1")
        .env("RASP_TFLINT", &fake)
        .env("FAKE_LOG", root.join("calls.log"))
        .env("RASP_CACHE_DIR", root.join("cache"))
        .output()
        .unwrap();
    let log = std::fs::read_to_string(root.join("calls.log")).unwrap();
    let mut calls: Vec<String> = log.lines().map(ToOwned::to_owned).collect();
    calls.sort_unstable();
    (String::from_utf8(output.stdout).unwrap(), calls)
}

#[test]
fn tflint_starts_only_for_folders_with_a_module() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let modules = ["", "infra/", "infra/two words/"];
    let project = project(&root, &modules);
    for at in 0..40 {
        write(&project, &format!("node_modules/p{at}/lib/index.txt"), "");
        write(&project, &format!("src/part{at}/notes.txt"), "");
    }
    write(&project, "tests/net.tftest.hcl", "");
    write(&project, "envs/prod.tfvars", "region = \"x\"\n");
    write(&project, ".hidden/main.tf", "locals {}\n");
    write(&project, ".terraform/modules/x/main.tf", "locals {}\n");
    write(&project, "named/x.tfvars", "region = \"x\"\n");
    write(&project, "named/x.tf/notes.txt", "");
    write(&project, "json/extra.tfvars", "region = \"x\"\n");
    write(&project, "json/main.tf.json", "{}\n");
    let (stdout, calls) = lint(&root, &project);
    for module in modules {
        let path = format!("\"{module}main.tf\"");
        assert!(stdout.contains(&path), "{path} {stdout}");
    }
    assert_eq!(
        calls,
        [
            "--format=json --force --chdir=.",
            "--format=json --force --chdir=.hidden",
            "--format=json --force --chdir=infra",
            "--format=json --force --chdir=infra/two words",
            "--format=json --force --chdir=json",
        ]
    );
}

#[test]
fn a_missing_tflint_is_reported_even_where_it_would_not_start() {
    for file in [".hidden/main.tf", "envs/prod.tfvars"] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let project = project(&root, &[]);
        write(&project, file, "");
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--format", "json", file])
            .current_dir(&project)
            .env_remove("GITHUB_ACTIONS")
            .env_remove("RASP_TFLINT")
            .env("RASP_OFFLINE", "1")
            .env("RASP_TOOLS_DIR", root.join("no tools"))
            .env("RASP_CACHE_DIR", root.join("cache"))
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{file}");
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["summary"]["complete"], false, "{report}");
    }
}

#[test]
fn a_tflint_that_cannot_run_is_reported_even_where_no_folder_is_linted() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let project = project(&root, &[]);
    write(&project, "prod.tfvars", "");
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--format", "json"])
        .current_dir(&project)
        .env_remove("GITHUB_ACTIONS")
        .env("RASP_TFLINT", root.join("no tflint"))
        .env("RASP_CACHE_DIR", root.join("cache"))
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["summary"]["complete"], false, "{report}");
    assert!(
        report["failed"].to_string().contains("cannot run"),
        "{report}"
    );
}

fn wrong_in(file: &str) -> String {
    format!(
        r#"{{"message":"wrong","range":{{"filename":"{file}","start":{{"line":1,"column":1}},"end":{{"line":1,"column":2}}}}}}"#
    )
}

#[test]
fn an_error_in_a_hidden_module_that_another_folder_calls_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let project = project(&root, &["", ".modules/x/"]);
    write(&project, "wrong.json", &wrong_in(".modules/x/main.tf"));
    let (stdout, _) = lint(&root, &project);
    let report: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(
        report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|found| found["rule"] == "tflint/error")
            .map(|found| found["path"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [".modules/x/main.tf"],
        "{stdout}"
    );
}

#[test]
fn a_config_that_cannot_be_read_is_reported_for_folders_without_a_module() {
    let unplaced = r#"{"message":"wrong"}"#;
    for (modules, config, reported) in [
        (&[][..], unplaced, "tflint could not lint vars: wrong"),
        (&["a/"][..], unplaced, "tflint could not lint vars: wrong"),
        (
            &[][..],
            &wrong_in(".tflint.hcl"),
            "tflint could not lint .tflint.hcl: line 1: wrong",
        ),
        (
            &["a/"][..],
            &wrong_in(".tflint.hcl"),
            "tflint could not lint .tflint.hcl: line 1: wrong",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let project = project(&root, modules);
        write(&project, "vars/prod.tfvars", "");
        write(&project, ".tflint.hcl", config);
        let (stdout, _) = lint(&root, &project);
        let report: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        let said = report["failed"].to_string();
        assert_eq!(said.matches(reported).count(), 1, "{stdout}");
    }
}

#[test]
fn a_folder_without_a_module_has_no_failure_of_its_own() {
    for error in [r#"{"message":"wrong"}"#, &wrong_in("vars/prod.tfvars")] {
        for modules in [&[][..], &["broken/", "a/"][..]] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().canonicalize().unwrap();
            let project = project(&root, modules);
            write(&project, "vars/prod.tfvars", "");
            write(&project, "vars/wrong.json", error);
            write(&project, ".tflint.hcl", "");
            let (stdout, _) = lint(&root, &project);
            assert!(!stdout.contains("wrong"), "{stdout}");
        }
    }
}

#[test]
fn only_the_named_folder_is_reported() {
    for error in [
        wrong_in("main.tf"),
        wrong_in(".tflint.hcl"),
        r#"{"message":"wrong"}"#.to_owned(),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let project = project(&root, &["", "envs/.hidden/"]);
        write(&project, "wrong.json", &error);
        write(&project, ".tflint.hcl", "");
        let (named, _) = lint_named(&root, &project, &["envs/.hidden/main.tf"]);
        let (root_too, _) = lint_named(&root, &project, &["main.tf"]);
        assert!(!named.contains("wrong"), "{named}");
        assert!(!named.contains("tflint/error"), "{named}");
        assert!(named.contains("tflint/fake"), "{named}");
        assert!(root_too.contains("wrong"), "{root_too}");
    }
}

#[test]
fn a_folder_where_tflint_stops_keeps_the_findings_of_the_others() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let project = project(&root, &["broken/", "infra/"]);
    let (stdout, _) = lint(&root, &project);
    let report: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert!(stdout.contains("\"infra/main.tf\""), "{stdout}");
    let failed: Vec<&str> = report["failed"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|failure| failure["message"].as_str())
        .collect();
    assert_eq!(
        failed,
        ["tflint could not lint broken: tflint failed in broken: boom"],
        "{report}"
    );
}

#[test]
fn a_tflint_that_hangs_is_waited_for_once() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let folders: Vec<String> = (0..4).map(|at| format!("hangs{at}/")).collect();
    let folders: Vec<&str> = folders.iter().map(String::as_str).collect();
    let project = project(&root, &folders);
    write(&project, "rasp.toml", "[limits]\ntimeout = 5\n");
    let (stdout, calls) = lint(&root, &project);
    assert_eq!(calls.len(), 1, "{calls:?}");
    let report: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    let failed = report["failed"].as_array().unwrap();
    assert_eq!(failed.len(), 1, "{report}");
    let message = failed[0]["message"].as_str().unwrap();
    assert!(message.contains("timed out after 5s"), "{message}");
}

#[test]
fn one_folder_that_hangs_does_not_stop_the_others() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let project = project(&root, &["a/", "hangs/", "x/", "y/"]);
    write(&project, "rasp.toml", "[limits]\ntimeout = 5\n");
    let (stdout, calls) = lint(&root, &project);
    assert_eq!(calls.len(), 4, "{calls:?}");
    let report: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    let failed = report["failed"].as_array().unwrap();
    assert_eq!(failed.len(), 1, "{report}");
    let message = failed[0]["message"].as_str().unwrap();
    assert!(message.contains("could not lint hangs"), "{message}");
    assert!(message.contains("after 5s"), "{message}");
    assert_eq!(report["diagnostics"].as_array().unwrap().len(), 3);
}
