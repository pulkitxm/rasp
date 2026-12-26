#![cfg(target_os = "linux")]

#[path = "support/signals.rs"]
mod signals;

use std::io::{BufRead as _, BufReader, Write as _};
use std::process::{Command, Stdio};

const PING: &[u8] = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n";

fn answers_after_parent_is_killed(spawned_by_rasp: bool) -> bool {
    signals::are_heard();
    let dir = tempfile::tempdir().unwrap();
    let mut parent = Command::new("sh");
    _ = parent
        .args(["-c", "exec 3<&0; \"$0\" mcp <&3 & wait"])
        .arg(env!("CARGO_BIN_EXE_rasp"))
        .current_dir(dir.path())
        .env_remove("RASP_SPAWNED_BY_RASP")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if spawned_by_rasp {
        _ = parent.env("RASP_SPAWNED_BY_RASP", "1");
    }
    let mut parent = parent.spawn().unwrap();
    let mut requests = parent.stdin.take().unwrap();
    let mut replies = BufReader::new(parent.stdout.take().unwrap());
    let mut reply = String::new();
    requests.write_all(PING).unwrap();
    assert_ne!(replies.read_line(&mut reply).unwrap(), 0, "rasp answers");
    parent.kill().unwrap();
    drop(parent.wait());
    drop(requests.write_all(PING));
    replies.read_line(&mut reply).unwrap() > 0
}

#[test]
fn a_rasp_started_by_rasp_ends_when_its_parent_is_killed() {
    assert!(!answers_after_parent_is_killed(true));
}

#[test]
fn a_rasp_started_by_anything_else_outlives_its_parent() {
    assert!(answers_after_parent_is_killed(false));
}
