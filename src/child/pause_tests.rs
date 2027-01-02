#![cfg(unix)]

use std::process::{Child, Command, Output, Stdio};
use std::thread::sleep;
use std::time::Duration;

#[cfg(feature = "sql")]
use super::{Limits, served::Served};
use super::{Outcome, ask};

const PAUSED: &str = "RASP_TEST_PAUSED";
const LIMIT: Duration = Duration::from_secs(4);
const ANSWER_AFTER: Duration = Duration::from_secs(8);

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

fn paused_while(work: impl FnOnce()) {
    if std::env::var_os(PAUSED).is_some() {
        return work();
    }
    let child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", std::thread::current().name().unwrap()])
        .env(PAUSED, "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let paused = Paused(Some(child));
    sleep(LIMIT / 4);
    paused.signal("-STOP");
    sleep(LIMIT * 3 / 2);
    paused.signal("-CONT");
    let output = paused.output();
    let shown = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{shown}");
    assert!(shown.contains("1 passed"), "{shown}");
}

#[cfg(feature = "sql")]
#[test]
fn a_pause_of_rasp_does_not_count_as_waiting_for_a_helper() {
    paused_while(|| {
        let (helper, _replies) = Served::start(&mut Command::new("cat"), "test").unwrap();
        let limits = Limits {
            time: Some(LIMIT),
            memory: None,
            since_output: false,
            leaves_nothing: false,
        };
        let question = helper.question(limits);
        question.start();
        sleep(ANSWER_AFTER);
        question.finish().unwrap();
        assert!(helper.end().unwrap().success());
    });
}

#[test]
fn a_pause_of_rasp_does_not_count_as_waiting_for_a_config() {
    paused_while(|| {
        let answers = |script: &str| {
            let mut command = Command::new("sh");
            _ = command.args(["-c", script]);
            command
        };
        let script = format!(
            "mark=$(printf %s MARK | tr -d ' +'); sleep {}; echo \"${{mark}}yes$mark\"",
            ANSWER_AFTER.as_secs()
        );
        let outcome = ask(&script, answers, LIMIT);
        assert!(matches!(&outcome, Outcome::Answered(answer) if answer == b"yes"));
    });
}
