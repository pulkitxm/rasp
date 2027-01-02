use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

pub(crate) fn held(command: &mut Command, point: &str, during: impl FnOnce()) -> Output {
    let points = tempfile::tempdir().unwrap();
    let reached = points.path().join(point).with_extension("reached");
    std::fs::write(points.path().join(point), "").unwrap();
    let mut run = command
        .env("RASP_PAUSE_SAVES", points.path())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = Instant::now();
    while !reached.exists() {
        assert!(started.elapsed() < Duration::from_mins(1), "never {point}");
        if run.try_wait().unwrap().is_some() {
            panic!("never {point}: {:?}", run.wait_with_output().unwrap());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    during();
    std::fs::remove_file(reached).unwrap();
    run.wait_with_output().unwrap()
}
