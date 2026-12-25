use std::process::{Command, Output, Stdio};
use std::time::Duration;

#[path = "effort.rs"]
mod effort;

const MOST_WORK: Duration = Duration::from_secs(120);

pub(crate) fn output(command: &mut Command) -> Output {
    let [stdout, stderr] = [(), ()].map(|()| tempfile::NamedTempFile::new().unwrap());
    let mut child = command
        .stdin(Stdio::null())
        .stdout(stdout.reopen().unwrap())
        .stderr(stderr.reopen().unwrap())
        .spawn()
        .unwrap();
    let status = effort::end_of(&mut child, MOST_WORK)
        .unwrap_or_else(|endless| panic!("{command:?} does not end: {endless:?}"));
    Output {
        status,
        stdout: std::fs::read(stdout).unwrap(),
        stderr: std::fs::read(stderr).unwrap(),
    }
}
