#![cfg(unix)]

use std::io::Read as _;
use std::process::{Command, Stdio};
use std::time::Duration;

#[path = "support/effort.rs"]
mod effort;

#[test]
fn a_child_that_works_forever_is_ended_with_its_whole_family() {
    for script in ["while :; do :; done", "(while :; do :; done) & wait"] {
        let mut child = Command::new("sh")
            .args(["-c", script])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut output = child.stdout.take().unwrap();
        let ended = effort::end_of(&mut child, Duration::from_secs(1));
        assert_eq!(ended, Err(effort::Endless::Works), "{script}");
        assert_eq!(output.read(&mut [0]).unwrap(), 0, "{script}");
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

#[test]
fn a_child_that_only_looks_around_is_ended_as_one_that_waits() {
    for script in ["sleep 600 & wait", "while :; do sleep 0.5; done"] {
        let mut child = Command::new("sh").args(["-c", script]).spawn().unwrap();
        let ended = effort::end_with(&mut child, Duration::from_mins(1), 5);
        assert_eq!(ended, Err(effort::Endless::Waits), "{script}");
    }
}
