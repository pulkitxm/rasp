#![cfg(unix)]

use std::process::Command;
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

#[test]
fn a_pause_at_any_moment_sets_no_thread_back() {
    if std::env::var_os(PAUSED).is_some() {
        return look_all_the_time();
    }
    let paused = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", NAME])
        .env(PAUSED, "1")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let signal = |name: &str| {
        let id = paused.id().to_string();
        assert!(
            Command::new("kill")
                .args([name, &id])
                .status()
                .unwrap()
                .success()
        );
    };
    for _ in 0..PAUSES {
        std::thread::sleep(BETWEEN);
        signal("-STOP");
        std::thread::sleep(PAUSE);
        signal("-CONT");
    }
    let output = paused.wait_with_output().unwrap();
    let shown = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{shown}");
}
