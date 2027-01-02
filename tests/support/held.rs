use std::io::Read as _;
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
        let has_ended = run.try_wait().unwrap().is_some();
        if has_ended || started.elapsed() > Duration::from_mins(1) {
            drop(run.kill());
            let mut said = String::new();
            drop(run.stderr.take().unwrap().read_to_string(&mut said));
            assert!(reached.exists(), "never {point}: {said}");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    during();
    std::fs::remove_file(reached).unwrap();
    run.wait_with_output().unwrap()
}
