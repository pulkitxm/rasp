#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

fn comment(line: usize, code: usize) -> String {
    format!(
        r#"{{"file":"deep flow.sh","line":{line},"endLine":{line},"column":1,"endColumn":2,"level":"info","code":{code},"message":"found","fix":null}}"#
    )
}

fn fake_shellcheck(dir: &Path) -> PathBuf {
    let path = dir.join("shellcheck");
    let script = format!(
        "#!/bin/sh\ncase \"$*\" in\n*--extended-analysis=false*) [ -z \"$BROKEN\" ] || exit 9; echo '{{\"comments\":[{},{},{}]}}'; exit 1 ;;\n*deep*) exec python3 -c 'import time; held = b\"x\" * (600 * 1024 * 1024); time.sleep(30)' ;;\nesac\necho '{{\"comments\":[]}}'\n",
        comment(2, 2046),
        comment(3, 2086),
        comment(3, 2223)
    );
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[test]
fn a_script_whose_data_flow_is_too_large_is_linted_without_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (rel, text) in [
        ("rasp.toml", "[limits]\nmemory = 100\n"),
        ("deep flow.sh", "#!/bin/sh\necho $(id)\necho $1\n"),
        ("small.sh", "#!/bin/sh\necho 1\n"),
    ] {
        std::fs::write(root.join(rel), text).unwrap();
    }
    let tools = tempfile::tempdir().unwrap();
    let shellcheck = fake_shellcheck(tools.path());
    for run in 1..=2 {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--output-format", "json", "."])
            .current_dir(root)
            .env("RASP_SHELLCHECK", &shellcheck)
            .env("RASP_CACHE_DIR", tools.path().join("cache"))
            .env_remove("RASP_NO_CACHE")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let rules: Vec<&str> = report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["rule"].as_str().unwrap())
            .collect();
        assert_eq!(rules, ["shellcheck/SC2046"], "run {run}: {report}");
        assert_eq!(report["summary"]["complete"], false, "run {run}: {report}");
        let failed: Vec<&str> = report["failed"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["message"].as_str().unwrap())
            .collect();
        assert_eq!(
            failed,
            [
                "shellcheck could not lint deep flow.sh: shellcheck used more than 100 MiB of memory while it followed the data flow, so only the rules that work without it ran; SC2071 between variables, SC2086, SC2218, SC2223, SC2248, SC2317 to SC2320, SC2324 and SC2329 were left out"
            ],
            "run {run}"
        );
        assert_eq!(output.status.code(), Some(1), "run {run}");
    }
}

#[test]
fn a_second_run_that_breaks_keeps_the_other_scripts_findings() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join("rasp.toml"), "[limits]\nmemory = 100\n").unwrap();
    std::fs::write(root.join("deep.sh"), "#!/bin/sh\necho $(id)\n").unwrap();
    let tools = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--no-cache", "--output-format", "json", "."])
        .current_dir(root)
        .env("RASP_SHELLCHECK", fake_shellcheck(tools.path()))
        .env("BROKEN", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let failed = report["failed"].as_array().unwrap();
    assert_eq!(failed.len(), 1, "{report}");
    assert_eq!(
        failed[0]["message"],
        "shellcheck could not lint deep.sh: shellcheck used more than 100 MiB of memory"
    );
}

#[test]
fn a_shellcheck_that_breaks_on_found_files_fails_the_run() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join("small.sh"), "#!/bin/sh\necho 1\n").unwrap();
    let tools = tempfile::tempdir().unwrap();
    let shellcheck = tools.path().join("shellcheck");
    std::fs::write(&shellcheck, "#!/bin/sh\necho broken >&2\nexit 4\n").unwrap();
    std::fs::set_permissions(&shellcheck, std::fs::Permissions::from_mode(0o755)).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "."])
        .current_dir(root)
        .env("RASP_SHELLCHECK", &shellcheck)
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(text.contains("shellcheck could not run"), "{text}");
    assert_eq!(output.status.code(), Some(1), "{text}");
}
