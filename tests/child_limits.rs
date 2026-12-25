#[cfg(unix)]
#[path = "support/skip.rs"]
mod skip;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

fn project(config: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap_or_else(|error| panic!("{error}"));
    for (rel, text) in [
        ("rasp.toml", config),
        ("deploy.sh", "if [ -n \"$1\" ]; then\necho   \"hi\"\nfi\n"),
    ] {
        std::fs::write(root.join(rel), text).unwrap_or_else(|error| panic!("{error}"));
    }
    dir
}

#[cfg(unix)]
fn fake(dir: &Path, name: &str, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let path = dir.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap_or_else(|error| panic!("{error}"));
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|error| panic!("{error}"));
    path
}

#[cfg(windows)]
fn fake(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(format!("{name}.cmd"));
    std::fs::write(&path, format!("@echo off\r\n{body}\r\n"))
        .unwrap_or_else(|error| panic!("{error}"));
    path
}

fn rasp(root: &Path, shfmt: &Path) -> Command {
    rasp_with(root, "RASP_SHFMT", shfmt)
}

fn rasp_with(root: &Path, tool_env: &str, tool: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(["fmt", "--check", "."])
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env(tool_env, tool)
        .env_remove("GITHUB_ACTIONS");
    command
}

fn slow_body() -> &'static str {
    if cfg!(windows) {
        "ping -n 31 127.0.0.1 >nul"
    } else {
        "sleep 30"
    }
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[test]
fn a_formatter_past_the_time_limit_fails_its_file_and_the_run_finishes() {
    let dir = project("[limits]\ntimeout = 1\n");
    let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let slow = fake(tools.path(), "slow", slow_body());
    let started = Instant::now();
    let output = rasp(dir.path(), &slow)
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    let text = text(&output);
    assert!(started.elapsed() < Duration::from_secs(20), "{text}");
    assert!(
        text.contains("failed deploy.sh  slow timed out after 1s, so it was left unformatted"),
        "{text}"
    );
    assert_eq!(output.status.code(), Some(2), "{text}");
}

#[test]
fn a_batched_java_format_past_the_time_limit_fails_its_files() {
    let dir = project("[limits]\ntimeout = 1\n");
    for name in ["A", "B", "C"] {
        std::fs::write(
            dir.path().join(format!("{name}.java")),
            format!("class {name} {{ }}\n"),
        )
        .unwrap_or_else(|error| panic!("{error}"));
    }
    std::fs::remove_file(dir.path().join("deploy.sh")).unwrap_or_else(|error| panic!("{error}"));
    let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let slow = fake(tools.path(), "slowjava", slow_body());
    let started = Instant::now();
    let output = rasp_with(dir.path(), "RASP_GOOGLE_JAVA_FORMAT", &slow)
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    let text = text(&output);
    assert!(started.elapsed() < Duration::from_secs(20), "{text}");
    for name in ["A", "B", "C"] {
        assert!(
            text.contains(&format!(
                "failed {name}.java  slowjava timed out after 1s, so it was left unformatted"
            )),
            "{text}"
        );
    }
    assert_eq!(output.status.code(), Some(2), "{text}");
}

#[test]
fn a_linter_past_the_time_limit_names_every_file_it_did_not_check() {
    let dir = project("[limits]\ntimeout = 1\n");
    std::fs::remove_file(dir.path().join("deploy.sh")).unwrap_or_else(|error| panic!("{error}"));
    let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let slow = fake(tools.path(), "slow", slow_body());
    for (tool, names) in [
        ("RASP_RUBOCOP", ["a.rb", "b.rb"]),
        ("RASP_DART", ["a.dart", "b.dart"]),
    ] {
        for name in names {
            std::fs::write(dir.path().join(name), "\n").unwrap_or_else(|error| panic!("{error}"));
        }
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "."])
            .current_dir(dir.path())
            .env("RASP_NO_CACHE", "1")
            .env(tool, &slow)
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap_or_else(|error| panic!("{error}"));
        let text = text(&output);
        assert_eq!(output.status.code(), Some(2), "{text}");
        for name in names {
            assert!(
                text.contains(&format!("could not lint {name}: slow timed out after")),
                "{name}: {text}"
            );
            std::fs::remove_file(dir.path().join(name)).unwrap_or_else(|error| panic!("{error}"));
        }
    }
}

#[cfg(unix)]
#[test]
fn a_formatter_past_the_memory_limit_fails_its_file() {
    if Command::new("python3").arg("--version").output().is_err() {
        skip::skip("python3 is not installed");
        return;
    }
    let dir = project("[limits]\nmemory = 100\n");
    let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let hungry = fake(
        tools.path(),
        "hungry",
        "exec python3 -c 'import time; data = b\"x\" * (600 * 1024 * 1024); time.sleep(30)'",
    );
    let started = Instant::now();
    let output = rasp(dir.path(), &hungry)
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    let text = text(&output);
    assert!(started.elapsed() < Duration::from_secs(20), "{text}");
    assert!(
        text.contains(
            "failed deploy.sh  hungry used more than 100 MiB of memory, so it was left unformatted"
        ),
        "{text}"
    );
    assert_eq!(output.status.code(), Some(2), "{text}");
}

#[cfg(unix)]
#[test]
fn a_terminated_rasp_takes_its_formatter_and_its_children_down() {
    use std::os::unix::process::ExitStatusExt as _;
    use std::process::Stdio;

    use nix::sys::signal::{Signal, kill, killpg};
    use nix::unistd::Pid;

    let dir = project("");
    let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let marker = tools.path().join("group");
    let slow = fake(
        tools.path(),
        "slow",
        &format!("echo $$ > '{}'\nsleep 60\necho done", marker.display()),
    );
    let mut child = rasp(dir.path(), &slow)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap_or_else(|error| panic!("{error}"));
    let started = Instant::now();
    let group = loop {
        if let Some(group) = std::fs::read_to_string(&marker)
            .ok()
            .and_then(|text| text.trim().parse::<i32>().ok())
        {
            break group;
        }
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the fake formatter never started"
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    let rasp_pid =
        Pid::from_raw(i32::try_from(child.id()).unwrap_or_else(|error| panic!("{error}")));
    kill(rasp_pid, Signal::SIGTERM).unwrap_or_else(|error| panic!("{error}"));
    let status = child.wait().unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(status.signal(), Some(Signal::SIGTERM as i32), "{status:?}");
    let ended = Instant::now();
    while killpg(Pid::from_raw(group), None).is_ok() {
        assert!(
            ended.elapsed() < Duration::from_secs(5),
            "the formatter's process group outlived rasp"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(unix)]
#[test]
fn a_terminated_rasp_starts_no_formatter_for_the_files_that_are_left() {
    use nix::sys::signal::{Signal, kill, killpg};
    use nix::unistd::Pid;

    let runs: Vec<_> = (0..12)
        .map(|_| {
            let dir = project("");
            for index in 0..24 {
                let script = dir.path().join(format!("step{index}.sh"));
                std::fs::write(script, "echo hi\n").unwrap_or_else(|error| panic!("{error}"));
            }
            let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
            let marker = tools.path().join("groups");
            let body = format!("echo $$ >> '{}'\nsleep 60", marker.display());
            let slow = fake(tools.path(), "slow", &body);
            let mut child = rasp(dir.path(), &slow)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap_or_else(|error| panic!("{error}"));
            let started = Instant::now();
            while std::fs::metadata(&marker).map_or(0, |file| file.len()) == 0 {
                assert!(
                    started.elapsed() < Duration::from_secs(30),
                    "the fake formatter never started"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
            let pid = i32::try_from(child.id()).unwrap_or_else(|error| panic!("{error}"));
            kill(Pid::from_raw(pid), Signal::SIGTERM).unwrap_or_else(|error| panic!("{error}"));
            _ = child.wait().unwrap_or_else(|error| panic!("{error}"));
            (dir, tools, marker)
        })
        .collect();
    let groups = || -> Vec<Pid> {
        runs.iter()
            .flat_map(|(_, _, marker)| {
                let text = std::fs::read_to_string(marker).unwrap_or_default();
                text.lines()
                    .filter_map(|line| line.parse().ok())
                    .map(Pid::from_raw)
                    .collect::<Vec<_>>()
            })
            .filter(|group| killpg(*group, None).is_ok())
            .collect()
    };
    let ended = Instant::now();
    std::thread::sleep(Duration::from_secs(1));
    while !groups().is_empty() && ended.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(50));
    }
    let left = groups();
    for group in &left {
        _ = killpg(*group, Signal::SIGKILL);
    }
    assert!(left.is_empty(), "{} formatters outlived rasp", left.len());
}

#[cfg(windows)]
#[test]
fn a_killed_rasp_takes_its_formatter_down() {
    use std::process::Stdio;

    let dir = project("");
    let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let began = tools.path().join("began");
    let ended = tools.path().join("ended");
    let slow = fake(
        tools.path(),
        "slow",
        &format!(
            "echo began> \"{}\"\r\nping -n 5 127.0.0.1 >nul\r\necho ended> \"{}\"",
            began.display(),
            ended.display()
        ),
    );
    let mut child = rasp(dir.path(), &slow)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap_or_else(|error| panic!("{error}"));
    let started = Instant::now();
    while !began.exists() {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the fake formatter never started"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    child.kill().unwrap_or_else(|error| panic!("{error}"));
    drop(child.wait());
    std::thread::sleep(Duration::from_secs(8));
    assert!(!ended.exists(), "the formatter outlived rasp");
}

#[test]
fn a_pipeline_report_names_the_file_that_was_not_formatted() {
    let dir = project("[limits]\ntimeout = 1\n[tasks.style]\nstep = \"fmt\"\n");
    let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let slow = fake(tools.path(), "slow", slow_body());
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["run", "style"])
        .args(["--report", "sarif=out.sarif", "--report", "markdown=out.md"])
        .current_dir(dir.path())
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env("RASP_SHFMT", &slow)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(output.status.code(), Some(1), "{}", text(&output));
    let read = |name| {
        std::fs::read_to_string(dir.path().join(name)).unwrap_or_else(|error| panic!("{error}"))
    };
    let sarif: serde_json::Value =
        serde_json::from_str(&read("out.sarif")).unwrap_or_else(|error| panic!("{error}"));
    let invocation = &sarif["runs"][0]["invocations"][0];
    assert_eq!(invocation["executionSuccessful"], false, "{sarif}");
    let named = invocation["toolExecutionNotifications"][0]["message"]["text"]
        .as_str()
        .unwrap_or_default();
    assert!(named.contains("deploy.sh"), "{sarif}");
    assert!(read("out.md").contains("deploy.sh"), "{}", read("out.md"));
}

#[test]
fn a_line_of_a_diff_is_not_a_file_that_was_not_formatted() {
    let dir = project("[tasks.style]\nstep = \"fmt\"\nargs = [\"--diff\"]\n");
    std::fs::remove_file(dir.path().join("deploy.sh")).unwrap_or_else(|error| panic!("{error}"));
    let yaml = "a:   1\nb: |\n  failed to open the file\n";
    std::fs::write(dir.path().join("a.yaml"), yaml).unwrap_or_else(|error| panic!("{error}"));
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["run", "style", "--report", "markdown=out.md"])
        .current_dir(dir.path())
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    let text = text(&output);
    assert!(text.contains("failed to open the file"), "{text}");
    assert!(!text.contains("incomplete"), "{text}");
    let report = std::fs::read_to_string(dir.path().join("out.md"))
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(!report.contains("Not checked"), "{report}");
}

#[test]
fn a_folder_that_its_own_tflint_config_leaves_unchecked_fails_the_run() {
    let dir = project("[limits]\ntimeout = 1\n");
    let module = dir.path().join("modules/net");
    std::fs::create_dir_all(&module).unwrap_or_else(|error| panic!("{error}"));
    for (name, text) in [
        ("main.tf", "locals {}\n"),
        (".tflint.hcl", "plugin \"aws\" {\n  enabled = true\n}\n"),
    ] {
        std::fs::write(module.join(name), text).unwrap_or_else(|error| panic!("{error}"));
    }
    std::fs::remove_file(dir.path().join("deploy.sh")).unwrap_or_else(|error| panic!("{error}"));
    let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let slow = fake(tools.path(), "tflint", slow_body());
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "."])
        .current_dir(dir.path())
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env("RASP_TFLINT", &slow)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    let text = text(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert!(text.contains("modules/net/.tflint.hcl"), "{text}");
    assert!(text.contains("timed out after 1s"), "{text}");
}
