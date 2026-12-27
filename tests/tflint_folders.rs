#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "support/time_limit.rs"]
mod time_limit;

const FAKE: &str = r#"#!/bin/sh
echo "$PWD" >> "$FAKE_LOG"
case "$PWD/" in
  */broken/) echo boom >&2; exit 137 ;;
  */hangs*) exec sleep 600 ;;
esac
printf '{"issues":[{"rule":{"name":"fake","severity":"warning"},"message":"seen","range":{"filename":"main.tf","start":{"line":1,"column":1},"end":{"line":1,"column":2}}}],"errors":[]}'
"#;

const PLUGIN: &str = "plugin \"fake\" {\n  enabled = true\n}\n";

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

fn lint(root: &Path, project: &Path, files: &[&str]) -> (serde_json::Value, Vec<String>) {
    let fake = root.join("tflint");
    let log = root.join("calls.log");
    std::fs::write(&fake, FAKE).unwrap();
    std::fs::write(&log, "").unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--format", "json"])
        .args(files)
        .current_dir(project)
        .env_remove("GITHUB_ACTIONS")
        .env("RASP_TFLINT", &fake)
        .env("FAKE_LOG", &log)
        .env("RASP_CACHE_DIR", root.join("cache"))
        .output()
        .unwrap();
    let mut calls: Vec<String> = std::fs::read_to_string(log)
        .unwrap()
        .lines()
        .map(|line| {
            let inside = Path::new(line).strip_prefix(project).unwrap();
            inside.to_str().unwrap().to_owned()
        })
        .collect();
    calls.sort_unstable();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let is_complete = report["summary"]["complete"] == true;
    if !is_complete {
        assert_eq!(output.status.code(), Some(2), "{report}");
    }
    (report, calls)
}

fn paths(report: &serde_json::Value, rule: &str) -> Vec<String> {
    let mut paths: Vec<String> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|found| found["rule"] == rule)
        .map(|found| found["path"].as_str().unwrap().to_owned())
        .collect();
    paths.sort_unstable();
    paths
}

fn failures(report: &serde_json::Value) -> Vec<&str> {
    report["failed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|failure| failure["message"].as_str().unwrap())
        .collect()
}

#[test]
fn tflint_starts_only_for_folders_with_a_module() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let project = project(&root, &["", ".hidden/", "infra/", "infra/two words/"]);
    write(&project, ".tflint.hcl", PLUGIN);
    for at in 0..40 {
        write(&project, &format!("node_modules/p{at}/lib/index.txt"), "");
        write(&project, &format!("src/part{at}/notes.txt"), "");
    }
    write(&project, "tests/net.tftest.hcl", "");
    write(&project, "envs/terraform.tfvars", "region = \"x\"\n");
    write(&project, ".terraform/modules/x/main.tf", "locals {}\n");
    write(&project, "named/terraform.tfvars", "region = \"x\"\n");
    write(&project, "named/x.tf/notes.txt", "");
    write(&project, "json/main.tf.json", "{}\n");
    let (report, calls) = lint(&root, &project, &[]);
    assert_eq!(
        paths(&report, "tflint/fake"),
        [
            "infra/main.tf",
            "infra/two words/main.tf",
            "json/main.tf",
            "main.tf",
        ],
        "{report}"
    );
    assert_eq!(calls, ["", "infra", "infra/two words", "json"]);
}

#[test]
fn an_error_in_a_hidden_module_is_named_for_the_folder_that_calls_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let project = project(&root, &[]);
    write(
        &project,
        "main.tf",
        "module \"x\" {\n  source = \"./.modules/x\"\n}\n",
    );
    write(&project, ".modules/x/main.tf", "locals {\n  x = = 1\n}\n");
    let (report, _) = lint(&root, &project, &[]);
    let failed = failures(&report);
    assert_eq!(failed.len(), 1, "{report}");
    assert!(
        failed[0].contains("main.tf") && failed[0].contains(".modules/x/main.tf"),
        "{report}"
    );
}

#[test]
fn only_the_named_folder_is_reported() {
    for (file, wrong) in [
        ("main.tf", "locals {\n  x = = 1\n}\n"),
        ("other.tf", "locals {\n"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let project = project(&root, &["", "envs/.hidden/"]);
        write(&project, "envs/.hidden/main.tf", "variable \"unused\" {}\n");
        write(&project, "envs/.hidden/.tflint.hcl", "");
        write(&project, file, wrong);
        let (named, _) = lint(&root, &project, &["envs/.hidden/main.tf"]);
        assert!(paths(&named, "tflint/error").is_empty(), "{named}");
        assert!(failures(&named).is_empty(), "{named}");
        assert_eq!(
            paths(&named, "tflint/terraform_unused_declarations"),
            ["envs/.hidden/main.tf"],
            "{named}"
        );
        let (outer, _) = lint(&root, &project, &["main.tf"]);
        let said = paths(&outer, "tflint/error").len() + failures(&outer).len();
        assert_eq!(said, 1, "{outer}");
    }
}

#[test]
fn a_folder_where_tflint_stops_keeps_the_findings_of_the_others() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let project = project(&root, &["broken/", "infra/"]);
    write(&project, ".tflint.hcl", PLUGIN);
    let (report, _) = lint(&root, &project, &[]);
    assert_eq!(paths(&report, "tflint/fake"), ["infra/main.tf"], "{report}");
    let failed = failures(&report);
    assert_eq!(failed.len(), 1, "{report}");
    assert!(
        failed[0].starts_with("tflint could not lint broken/main.tf: ")
            && failed[0].ends_with("boom"),
        "{report}"
    );
}

#[test]
fn a_tflint_that_hangs_is_waited_for_once() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let project = project(&root, &["hangs0/", "hangs1/", "hangs2/", "hangs3/"]);
    write(&project, ".tflint.hcl", PLUGIN);
    write(&project, "rasp.toml", "[limits]\ntimeout = 5\n");
    let (report, calls) = lint(&root, &project, &[]);
    assert_eq!(calls, ["hangs0"]);
    let failed = failures(&report);
    assert_eq!(failed.len(), 4, "{report}");
    for message in &failed {
        assert!(message.contains("timed out after 5s"), "{message}");
    }
    let unstarted = failed
        .iter()
        .filter(|message| message.contains("not started, because"));
    assert_eq!(unstarted.count(), 3, "{report}");
}

#[test]
fn one_folder_that_hangs_does_not_stop_the_others() {
    let run = |limit| {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let project = project(&root, &["a/", "hangs/", "x/", "y/"]);
        for name in ["b.tf", "c.tf", "d.tf"] {
            write(&project, &format!("a/{name}"), "locals {}\n");
        }
        write(&project, ".tflint.hcl", PLUGIN);
        let limits = format!("[limits]\ntimeout = {limit}\n");
        write(&project, "rasp.toml", &limits);
        lint(&root, &project, &[])
    };
    let (limit, (report, calls)) =
        time_limit::enough(1, run, |(report, _), _| failures(report).len() > 1);
    assert_eq!(calls, ["a", "hangs", "x", "y"]);
    assert_eq!(
        paths(&report, "tflint/fake"),
        ["a/main.tf", "x/main.tf", "y/main.tf"],
        "{report}"
    );
    let failed = failures(&report);
    assert_eq!(failed.len(), 1, "{report}");
    assert!(
        failed[0].starts_with("tflint could not lint hangs/main.tf: ")
            && failed[0].contains(&format!("after {limit}s")),
        "{report}"
    );
}

#[test]
fn a_plugin_that_tflint_leaves_running_ends_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let project = project(dir.path(), &[""]);
    write(&project, ".tflint.hcl", PLUGIN);
    let plugin = dir.path().join("plugin");
    let tool = dir.path().join("tflint");
    let script = format!(
        "#!/bin/sh\nsleep 600 >/dev/null 2>&1 </dev/null &\necho $! > '{}'\nprintf '{{\"issues\":[],\"errors\":[]}}'\n",
        plugin.display()
    );
    std::fs::write(&tool, script).unwrap();
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--format", "json"])
        .current_dir(&project)
        .env_remove("GITHUB_ACTIONS")
        .env("RASP_TFLINT", &tool)
        .env("RASP_CACHE_DIR", dir.path().join("cache"))
        .output()
        .unwrap();
    let id = std::fs::read_to_string(plugin).unwrap();
    let runs = || {
        let ps = Command::new("ps")
            .args(["-o", "stat=", "-p", id.trim()])
            .output()
            .unwrap();
        let state = String::from_utf8_lossy(&ps.stdout).trim().to_owned();
        !state.is_empty() && !state.starts_with('Z')
    };
    for _ in 0..1000 {
        if !runs() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    drop(Command::new("kill").arg(id.trim()).status());
    panic!(
        "the plugin still runs: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}
