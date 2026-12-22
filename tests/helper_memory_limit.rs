#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const FAKE_MAGO: &str = r#"#!/bin/sh
text=$(cat)
case "$text" in *BIG*)
  python3 -c 'import time; held = b"x" * (600 * 1024 * 1024); time.sleep(30)' &
  echo $! > "$HELPER_PID"
  wait
esac
echo "<?php small"
"#;

fn script(path: PathBuf, text: &str) -> PathBuf {
    std::fs::write(&path, text).unwrap_or_else(|error| panic!("{error}"));
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|error| panic!("{error}"));
    path
}

fn is_running(pid: &Path) -> bool {
    let pid = std::fs::read_to_string(pid).unwrap_or_else(|error| panic!("{error}"));
    let pid = pid.trim().parse().unwrap_or_else(|error| panic!("{error}"));
    nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), None).is_ok()
}

#[test]
fn a_helper_past_the_memory_limit_stops_its_tool_and_keeps_the_other_files() {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap_or_else(|error| panic!("{error}"));
    for (name, text) in [
        ("rasp.toml", "[limits]\nmemory = 200\n"),
        ("big.php", "<?php BIG\n"),
        ("small.php", "<?php   small\n"),
    ] {
        std::fs::write(root.join(name), text).unwrap_or_else(|error| panic!("{error}"));
    }
    let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let mago = script(tools.path().join("mago"), FAKE_MAGO);
    let helper = tools.path().join("helper.pid");
    let started = Instant::now();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "."])
        .current_dir(root)
        .env("RASP_MAGO", &mago)
        .env("RASP_NO_CACHE", "1")
        .env("NO_COLOR", "1")
        .env("HELPER_PID", &helper)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(started.elapsed() < Duration::from_secs(20));
    let shown = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    assert!(
        shown.contains("skipped: big.php (mago used more than 200 MiB of memory)"),
        "{shown}"
    );
    for (name, text) in [("big.php", "<?php BIG\n"), ("small.php", "<?php small\n")] {
        let now =
            std::fs::read_to_string(root.join(name)).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(now, text, "{shown}");
    }
    let stopped = Instant::now();
    while is_running(&helper) {
        assert!(stopped.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(50));
    }
}
