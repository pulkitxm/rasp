#![cfg(target_os = "linux")]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

const FILES: usize = 16;

const FOUND_IN_EACH: usize = 25_000;

const JAVA: &str = r#"#!/bin/sh
case "$*" in *-version*) exit 0 ;; esac
for file in "$@"; do
  case "$file" in
  *.java) awk -v file="$file" -v most="$MOST" 'BEGIN {
    for (at = 1; at <= most; at++)
      printf "[WARN] %s:%d:1: x [R]\n", file, at
  }' ;;
  esac
done
echo "Audit done."
"#;

fn highest_kib(process: u32) -> Option<usize> {
    let status = std::fs::read_to_string(format!("/proc/{process}/status")).ok()?;
    let line = status.lines().find(|line| line.starts_with("VmHWM:"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

fn lint(root: &Path, tools: &Path, most: usize) -> (usize, usize) {
    let report = tools.join("report.json");
    let mut rasp = Command::new("taskset")
        .args(["-c", "0", env!("CARGO_BIN_EXE_rasp")])
        .args(["lint", "--output-format", "json", "."])
        .current_dir(root)
        .env("RASP_JAVA", tools.join("java"))
        .env("RASP_CHECKSTYLE", tools.join("java"))
        .env("RASP_CACHE_DIR", tools.join(format!("cache-{most}")))
        .env("MOST", most.to_string())
        .env_remove("GITHUB_ACTIONS")
        .stdout(std::fs::File::create(&report).unwrap())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut highest = 0;
    while rasp.try_wait().unwrap().is_none() {
        highest = highest_kib(rasp.id()).unwrap_or(0).max(highest);
        std::thread::sleep(Duration::from_millis(5));
    }
    let report = std::fs::read_to_string(report).unwrap();
    let found = report.matches("\"rule\": \"checkstyle/").count();
    (highest, found)
}

#[test]
fn many_findings_are_held_once() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for at in 0..FILES {
        std::fs::write(
            dir.path().join(format!("{at}.java")),
            "x\n".repeat(FOUND_IN_EACH),
        )
        .unwrap();
    }
    let tools = tempfile::tempdir().unwrap();
    let java = tools.path().join("java");
    std::fs::write(&java, JAVA).unwrap();
    std::fs::set_permissions(&java, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (few, _) = lint(dir.path(), tools.path(), 1);
    let (many, found) = lint(dir.path(), tools.path(), FOUND_IN_EACH);
    assert_eq!(found, FILES * FOUND_IN_EACH);
    let grown = (many - few) * 1024;
    assert!(
        grown < found * 420,
        "{found} findings take {grown} bytes, {few} to {many} KiB"
    );
}
