use std::fs::File;
use std::io::{Read as _, Seek as _};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

#[path = "effort.rs"]
mod effort;

const MOST_WORK: Duration = Duration::from_mins(1);

pub(crate) fn output(command: &mut Command) -> Output {
    let [mut stdout, mut stderr] = [(), ()].map(|()| tempfile::tempfile().unwrap());
    let mut child = command
        .stdin(Stdio::null())
        .stdout(stdout.try_clone().unwrap())
        .stderr(stderr.try_clone().unwrap())
        .spawn()
        .unwrap();
    let status = effort::end_of(&mut child, MOST_WORK)
        .unwrap_or_else(|endless| panic!("{command:?} does not end: {endless:?}"));
    Output {
        status,
        stdout: printed(&mut stdout),
        stderr: printed(&mut stderr),
    }
}

fn printed(file: &mut File) -> Vec<u8> {
    let mut printed = Vec::new();
    file.rewind().unwrap();
    _ = file.read_to_end(&mut printed).unwrap();
    printed
}
