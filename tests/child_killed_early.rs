#![cfg(windows)]

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

const FILES: usize = 24;

fn left(marker: &str) -> Vec<String> {
    let mut system = System::new();
    _ = system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .without_tasks()
            .with_cmd(UpdateKind::Always),
    );
    system
        .processes()
        .values()
        .map(|process| format!("{} {:?}", process.pid(), process.cmd()))
        .filter(|line| line.contains(marker))
        .collect()
}

fn rasp(root: &Path, tool: &Path) -> Command {
    let mut rasp = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = rasp
        .args(["fmt", "--check", "."])
        .current_dir(root)
        .env("RASP_NO_CACHE", "1")
        .env("RASP_RUBOCOP", tool)
        .env_remove("GITHUB_ACTIONS")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    rasp
}

fn kill_after(root: &Path, tool: &Path, marker: &str, pause: Duration) {
    let mut rasp = rasp(root, tool).spawn().unwrap();
    std::thread::sleep(pause);
    rasp.kill().unwrap();
    drop(rasp.wait());
    let killed = Instant::now();
    loop {
        let left = left(marker);
        if left.is_empty() {
            return;
        }
        assert!(
            killed.elapsed() < Duration::from_secs(20),
            "killed after {pause:?}, but these go on: {left:#?}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn a_rasp_that_is_killed_while_it_starts_a_tool_leaves_no_process() {
    let project = tempfile::tempdir().unwrap();
    let tools = tempfile::Builder::new()
        .prefix("killed-early-")
        .tempdir()
        .unwrap();
    for number in 0..FILES {
        let path = project.path().join(format!("{number}.rb"));
        std::fs::write(path, "a  = 1\n").unwrap();
    }
    let tool = tools.path().join("rubocop.cmd");
    std::fs::write(
        &tool,
        "@echo off\r\necho started>>\"%~dp0started\"\r\nexit /b 1\r\n",
    )
    .unwrap();
    let marker = tools.path().file_name().unwrap().to_string_lossy();
    for pause in 0..60 {
        kill_after(
            project.path(),
            &tool,
            &marker,
            Duration::from_millis(20 + pause * 5),
        );
    }
    drop(rasp(project.path(), &tool).status().unwrap());
    assert!(
        tools.path().join("started").is_file(),
        "the tool never ran, so nothing was killed"
    );
}
