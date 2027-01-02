#![cfg(unix)]

use std::os::unix::process::ExitStatusExt as _;
use std::process::Command;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;

use super::{ENDING, Limits, RUNNING, Waiting, admit, end_the_running, output, start};

const ALONE: &str = "RASP_TEST_ALONE";

fn alone(test: impl FnOnce()) {
    if std::env::var_os(ALONE).is_some() {
        test();
        return;
    }
    let thread = thread::current();
    let ran = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", thread.name().unwrap(), "--nocapture"])
        .env(ALONE, "1")
        .output()
        .unwrap();
    let printed = format!(
        "{}{}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    );
    assert!(ran.status.success(), "{printed}");
    assert!(printed.contains("1 passed"), "{printed}");
}

#[test]
fn a_run_that_ends_does_not_go_on_without_the_child_it_stopped() {
    alone(|| {
        let going_on = thread::spawn(|| {
            drop(output(
                Command::new("sleep").arg("60"),
                None,
                Limits::per_file(1),
            ));
        });
        while !RUNNING
            .lock()
            .unwrap()
            .values()
            .any(|running| running.pid.is_some())
        {
            assert!(!going_on.is_finished());
            thread::sleep(Duration::from_millis(1));
        }
        end_the_running();
        while !RUNNING.lock().unwrap().is_empty() {
            thread::sleep(Duration::from_millis(1));
        }
        thread::sleep(Duration::from_millis(500));
        assert!(!going_on.is_finished());
    });
}

#[test]
fn a_child_that_starts_while_the_run_ends_is_stopped_too() {
    alone(|| {
        let slot = admit("sleep", false, 0);
        let ending = thread::spawn(end_the_running);
        while !ENDING.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(1));
        }
        let mut child = start(Command::new("sleep").arg("60"), None, slot).unwrap();
        ending.join().unwrap();
        let status = child.wait().unwrap();
        assert_eq!(status.signal(), Some(9), "{status:?}");
    });
}

#[test]
fn a_program_gets_its_whole_time_again_after_a_stop() {
    let mut waiting = Waiting::new();
    waiting.since -= Duration::from_secs(70);
    waiting.slept(Duration::from_millis(300));
    assert!(waiting.went_on.is_none());
    assert!(waiting.elapsed() >= Duration::from_secs(70));
    waiting.slept(Duration::from_secs(60));
    assert!(waiting.went_on.is_some());
    let elapsed = waiting.elapsed();
    assert!(elapsed >= Duration::from_secs(10), "{elapsed:?}");
    assert!(elapsed < Duration::from_secs(70), "{elapsed:?}");
}
