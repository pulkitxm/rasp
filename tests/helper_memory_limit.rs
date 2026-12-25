#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const FAKE_SHELLCHECK: &str = r#"#!/bin/sh
for file; do
  case "$file" in -*|json) continue ;; esac
  if grep -q BIG "$file"; then
    python3 -c 'import time; held = b"x" * (600 * 1024 * 1024); time.sleep(30)' &
    echo $! > "$HELPER_PID"
    wait
  fi
done
echo '[]'
"#;

fn script(path: PathBuf, text: &str) -> PathBuf {
    std::fs::write(&path, text).unwrap_or_else(|error| panic!("{error}"));
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|error| panic!("{error}"));
    path
}

fn is_running(pid: &Path) -> bool {
    let pid = std::fs::read_to_string(pid).unwrap_or_else(|error| panic!("{error}"));
    let output = Command::new("ps")
        .args(["-o", "stat=", "-p", pid.trim()])
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    let state = String::from_utf8_lossy(&output.stdout);
    !state.trim().is_empty() && !state.trim().starts_with('Z')
}

#[test]
fn a_helper_past_the_memory_limit_stops_its_tool_and_keeps_the_other_files_findings() {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let root = dir.path();
    let workflows = root.join(".github/workflows");
    std::fs::create_dir_all(&workflows).unwrap_or_else(|error| panic!("{error}"));
    std::fs::create_dir_all(root.join(".git")).unwrap_or_else(|error| panic!("{error}"));
    std::fs::write(root.join("rasp.toml"), "[limits]\nmemory = 200\n")
        .unwrap_or_else(|error| panic!("{error}"));
    for (name, script) in [("big.yml", "echo BIG"), ("small.yml", "echo small")] {
        let text = format!(
            "on: push\njobs:\n  a:\n    runs-on: nowhere\n    steps:\n      - run: {script}\n"
        );
        std::fs::write(workflows.join(name), text).unwrap_or_else(|error| panic!("{error}"));
    }
    let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let shellcheck = script(tools.path().join("shellcheck"), FAKE_SHELLCHECK);
    let helper = tools.path().join("helper.pid");
    let started = Instant::now();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json", "."])
        .current_dir(root)
        .env("RASP_SHELLCHECK", &shellcheck)
        .env("RASP_NO_CACHE", "1")
        .env("HELPER_PID", &helper)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(started.elapsed() < Duration::from_secs(20));
    let report: serde_json::Value =
        serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("{error}"));
    let files: Vec<&str> = report["diagnostics"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|found| found["rule"] == "actionlint/runner-label")
        .filter_map(|found| found["path"].as_str())
        .collect();
    assert_eq!(
        files,
        [".github/workflows/big.yml", ".github/workflows/small.yml"],
        "{report}"
    );
    let failed: Vec<&str> = report["failed"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|failure| failure["message"].as_str())
        .collect();
    assert_eq!(
        failed,
        [
            "shellcheck could not lint .github/workflows/big.yml: shellcheck used more than 200 MiB of memory on the script at line 6"
        ],
        "{report}"
    );
    assert_eq!(output.status.code(), Some(2), "{report}");
    let killed = Instant::now();
    while is_running(&helper) {
        assert!(
            killed.elapsed() < Duration::from_secs(10),
            "the helper still runs"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}
