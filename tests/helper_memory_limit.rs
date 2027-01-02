#![cfg(unix)]

use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
use std::path::PathBuf;
use std::process::Command;

const FAKE_MAGO: &str = r#"#!/bin/sh
found=
for file; do
  case "$file" in *.php) ;; *) continue ;; esac
  if grep -q BIG "$file"; then
    python3 -c 'import time; print("started", flush=True); held = b"x" * (600 * 1024 * 1024); time.sleep(30); print("outlived the limit")' > "$HELPER_SAYS" &
    wait
  fi
  found="$found,{\"level\":\"Error\",\"code\":\"x\",\"message\":\"bad\",\"annotations\":[{\"kind\":\"Primary\",\"span\":{\"file_id\":{\"path\":\"$file\"},\"start\":{\"line\":1,\"column\":1},\"end\":{\"line\":1,\"column\":2}}}]}"
done
echo "{\"issues\":[${found#,}]}"
"#;

fn script(path: PathBuf, text: &str) -> PathBuf {
    std::fs::write(&path, text).unwrap_or_else(|error| panic!("{error}"));
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|error| panic!("{error}"));
    path
}

#[test]
fn a_helper_past_the_memory_limit_stops_its_tool_and_keeps_the_other_files_findings() {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap_or_else(|error| panic!("{error}"));
    std::fs::write(root.join("rasp.toml"), "[limits]\nmemory = 200\n")
        .unwrap_or_else(|error| panic!("{error}"));
    for (name, text) in [("big.php", "<?php // BIG\n"), ("small.php", "<?php\n")] {
        std::fs::write(root.join(name), text).unwrap_or_else(|error| panic!("{error}"));
    }
    let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let mago = script(tools.path().join("mago"), FAKE_MAGO);
    let says = tools.path().join("helper");
    nix::unistd::mkfifo(&says, nix::sys::stat::Mode::S_IRWXU)
        .unwrap_or_else(|error| panic!("{error}"));
    let helper = std::fs::File::options()
        .read(true)
        .custom_flags(nix::libc::O_NONBLOCK)
        .open(&says)
        .unwrap_or_else(|error| panic!("{error}"));
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json", "."])
        .current_dir(root)
        .env("RASP_MAGO", &mago)
        .env("RASP_NO_CACHE", "1")
        .env("HELPER_SAYS", &says)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    let report: serde_json::Value =
        serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("{error}"));
    let files: Vec<&str> = report["diagnostics"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|found| found["path"].as_str())
        .collect();
    assert_eq!(files, ["small.php"], "{report}");
    let failed: Vec<&str> = report["failed"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|failure| failure["message"].as_str())
        .collect();
    assert_eq!(
        failed,
        ["mago could not lint big.php: mago used more than 200 MiB of memory"],
        "{report}"
    );
    assert_eq!(output.status.code(), Some(2), "{report}");
    _ = nix::fcntl::fcntl(
        &helper,
        nix::fcntl::FcntlArg::F_SETFL(nix::fcntl::OFlag::empty()),
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let said = std::io::read_to_string(helper).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(said, "started\n".repeat(2));
}
