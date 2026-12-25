#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const FAKE_ACTIONLINT: &str = r#"#!/bin/sh
for file; do :; done
case "$*" in
*"-shellcheck= "*) ;;
*big.yml)
  python3 -c 'import time; held = b"x" * (600 * 1024 * 1024); time.sleep(30)' &
  echo $! > "$HELPER_PID"
  wait
  ;;
esac
if [ -n "$CLEAN" ]; then echo '[]'; exit 0; fi
printf '[{"message":"m","filepath":"%s","line":1,"column":1,"kind":"events","snippet":"","end_column":2}]' "$file"
exit 1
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
    for name in ["big.yml", "small.yml"] {
        std::fs::write(workflows.join(name), "on: push\njobs: {}\n")
            .unwrap_or_else(|error| panic!("{error}"));
    }
    let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let actionlint = script(tools.path().join("actionlint"), FAKE_ACTIONLINT);
    let shellcheck = script(tools.path().join("shellcheck"), "#!/bin/sh\nexit 0\n");
    let helper = tools.path().join("helper.pid");
    let lint = |clean: &str| {
        let started = Instant::now();
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--output-format", "json", "."])
            .current_dir(root)
            .env("RASP_ACTIONLINT", &actionlint)
            .env("RASP_SHELLCHECK", &shellcheck)
            .env("RASP_NO_CACHE", "1")
            .env("HELPER_PID", &helper)
            .env("CLEAN", clean)
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(started.elapsed() < Duration::from_secs(20));
        output
    };
    let clean = lint("1");
    assert_eq!(clean.status.code(), Some(2));
    let output = lint("");
    let report: serde_json::Value =
        serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("{error}"));
    let files: Vec<&str> = report["diagnostics"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|found| found["rule"] == "actionlint/events")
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
            "actionlint could not lint .github/workflows/big.yml: actionlint used more than 200 MiB of memory, so the file was linted without ShellCheck"
        ],
        "{report}"
    );
    assert_eq!(output.status.code(), Some(2), "{report}");
    let stopped = Instant::now();
    while is_running(&helper) {
        assert!(stopped.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(20));
    }
}
