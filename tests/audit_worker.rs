#![cfg(unix)]

use std::io::{BufRead as _, BufReader};
use std::os::unix::process::{CommandExt as _, ExitStatusExt as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const WORKER: &str = include_str!("../src/audit/worker.mjs");

const LATE: &str = r#"
echo ready
while [ -e "$1" ]; do sleep 0.01; done
sleep 1
mkdir -p "$1"
echo dump > "$1/report"
"#;

const ENDLESS: &str = r#"
echo ready
while :; do mkdir -p "$1"; sleep 0.01; done
"#;

fn write(path: PathBuf, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn module(home: &Path, name: &str, main: &str) {
    let folder = home.join("node_modules").join(name);
    write(
        folder.join("package.json"),
        &format!("{{\"name\":\"{name}\",\"main\":\"index.js\"}}"),
    );
    write(folder.join("index.js"), main);
}

fn worker(root: &Path, scratch: &Path) -> Child {
    let home = root.join("home");
    write(home.join("package.json"), "{}");
    module(&home, "lighthouse", "");
    module(&home, "puppeteer-core", "");
    module(&home, "chrome-launcher", "exports.Launcher = class {};");
    write(
        home.join("node_modules/lighthouse/gather/fetcher.js"),
        "exports.Fetcher = class {};",
    );
    Command::new("node")
        .args(["--input-type=module", "--eval", WORKER, "--"])
        .arg(home)
        .arg(root.join("chrome"))
        .arg(scratch)
        .process_group(0)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap()
}

fn wait_for(what: &str, done: impl Fn() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < Duration::from_mins(2), "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn what_a_crash_handler_writes_after_rasp_was_killed_is_removed() {
    let dir = tempfile::tempdir().unwrap();
    let scratch = dir.path().join("rasp-scratch");
    let mut worker = worker(dir.path(), &scratch);
    wait_for("the worker makes its folder", || scratch.is_dir());
    let mut handler = Command::new("sh")
        .args(["-c", LATE, "handler"])
        .arg(&scratch)
        .process_group(0)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut said = String::new();
    _ = BufReader::new(handler.stdout.take().unwrap())
        .read_line(&mut said)
        .unwrap();
    assert_eq!(said, "ready\n");
    drop(worker.stdin.take());
    _ = handler.wait().unwrap();
    _ = worker.wait().unwrap();
    assert!(!scratch.exists(), "{}", scratch.display());
}

#[test]
fn a_program_of_the_worker_that_keeps_writing_is_ended() {
    let dir = tempfile::tempdir().unwrap();
    let scratch = dir.path().join("rasp-scratch");
    let mut worker = worker(dir.path(), &scratch);
    wait_for("the worker makes its folder", || scratch.is_dir());
    let mut survivor = Command::new("sh")
        .args(["-c", ENDLESS, "survivor"])
        .arg(&scratch)
        .process_group(i32::try_from(worker.id()).unwrap())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut said = String::new();
    _ = BufReader::new(survivor.stdout.take().unwrap())
        .read_line(&mut said)
        .unwrap();
    assert_eq!(said, "ready\n");
    drop(worker.stdin.take());
    _ = worker.wait().unwrap();
    assert!(!scratch.exists(), "{}", scratch.display());
    assert_eq!(survivor.wait().unwrap().signal(), Some(9));
}
