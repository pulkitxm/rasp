#![cfg(unix)]

use std::process::{Child, Command, Output, Stdio};
use std::time::Duration;

use rasp_write::watched_time;

const PAUSED: &str = "RASP_TEST_PAUSED_CLOCK";
const NAME: &str = "a_pause_at_any_moment_sets_no_thread_back";
const PAUSES: u32 = 4;
const PAUSE: Duration = Duration::from_millis(700);
const BETWEEN: Duration = Duration::from_millis(100);

fn look_all_the_time() {
    let end = (PAUSE + BETWEEN) * (PAUSES + 1);
    std::thread::scope(|scope| {
        for _ in 0..8 {
            _ = scope.spawn(|| {
                let mut last = Duration::ZERO;
                while last < end {
                    let now = watched_time();
                    assert!(now >= last, "{last:?} and then {now:?}");
                    last = now;
                }
            });
        }
    });
}

struct Paused(Option<Child>);

impl Paused {
    fn signal(&self, name: &str) {
        let id = self.0.as_ref().unwrap().id().to_string();
        let sent = Command::new("kill").args([name, &id]).status().unwrap();
        assert!(sent.success());
    }

    fn output(mut self) -> Output {
        self.0.take().unwrap().wait_with_output().unwrap()
    }
}

impl Drop for Paused {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            drop(child.kill());
            drop(child.wait());
        }
    }
}

#[test]
fn a_pause_at_any_moment_sets_no_thread_back() {
    if std::env::var_os(PAUSED).is_some() {
        return look_all_the_time();
    }
    let child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", NAME])
        .env(PAUSED, "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let paused = Paused(Some(child));
    for _ in 0..PAUSES {
        std::thread::sleep(BETWEEN);
        paused.signal("-STOP");
        std::thread::sleep(PAUSE);
        paused.signal("-CONT");
    }
    let output = paused.output();
    let shown = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{shown}");
}
