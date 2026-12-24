use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

pub(crate) fn rasp(root: &Path, args: &[&str], during: Option<&dyn Fn()>) -> Output {
    let beside = tempfile::tempdir().unwrap();
    if during.is_some() {
        std::fs::write(beside.path().join("checked"), "").unwrap();
    }
    let mut run = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("RASP_CACHE_DIR", beside.path().join("cache"))
        .env("RASP_PAUSE_SAVES", beside.path())
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GIT_DIR")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(during) = during {
        let reached = beside.path().join("checked.reached");
        let started = Instant::now();
        while !reached.exists() {
            assert!(started.elapsed() < Duration::from_mins(1), "no pause");
            assert!(
                run.try_wait().unwrap().is_none(),
                "{args:?} saved nothing: {}",
                said(&run.wait_with_output().unwrap())
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        during();
        std::fs::remove_file(reached).unwrap();
    }
    run.wait_with_output().unwrap()
}

pub(crate) fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}
