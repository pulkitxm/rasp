#![cfg(unix)]

use std::process::Command;
use std::time::Duration;

#[path = "support/effort.rs"]
mod effort;

#[test]
fn a_child_that_works_forever_is_ended_by_its_work() {
    for script in ["while :; do :; done", "(while :; do :; done) & wait"] {
        let mut child = Command::new("sh").args(["-c", script]).spawn().unwrap();
        let ended = effort::end_of(&mut child, Duration::from_secs(1));
        assert_eq!(ended, Err(effort::Endless::Works), "{script}");
    }
}

#[test]
fn a_child_that_ends_keeps_its_status() {
    let mut child = Command::new("sh")
        .args(["-c", "sleep 2; exit 3"])
        .spawn()
        .unwrap();
    let ended = effort::end_of(&mut child, Duration::from_secs(60)).unwrap();
    assert_eq!(ended.code(), Some(3));
}
