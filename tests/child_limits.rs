#[cfg(unix)]
#[path = "support/running.rs"]
mod running;
#[cfg(unix)]
#[path = "support/signals.rs"]
mod signals;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

fn project(config: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap_or_else(|error| panic!("{error}"));
    for (rel, text) in [("rasp.toml", config), ("deploy.rb", "a  = 1\n")] {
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

fn rasp(root: &Path, tool: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(["fmt", "--check", "."])
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env("RASP_RUBOCOP", tool)
        .env_remove("GITHUB_ACTIONS");
    command
}

fn slow_body() -> &'static str {
    if cfg!(windows) {
        "ping -n 601 127.0.0.1 >nul"
    } else {
        "sleep 600"
    }
}

fn output_before_the_tool_ends(rasp: &mut Command) -> Output {
    let started = Instant::now();
    let output = rasp.output().unwrap_or_else(|error| panic!("{error}"));
    assert!(
        started.elapsed() < Duration::from_mins(10),
        "the stopped tool was waited for"
    );
    output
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
    let output = output_before_the_tool_ends(&mut rasp(dir.path(), &slow));
    let text = text(&output);
    assert!(
        text.contains("failed deploy.rb  slow timed out after 1s"),
        "{text}"
    );
    assert_eq!(output.status.code(), Some(2), "{text}");
}

#[test]
fn a_batched_format_past_the_time_limit_fails_its_files() {
    let dir = project("[limits]\ntimeout = 1\n");
    for name in ["A", "B", "C"] {
        std::fs::write(dir.path().join(format!("{name}.rb")), "a  = 1\n")
            .unwrap_or_else(|error| panic!("{error}"));
    }
    std::fs::remove_file(dir.path().join("deploy.rb")).unwrap_or_else(|error| panic!("{error}"));
    let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let slow = fake(tools.path(), "slow", slow_body());
    let output = output_before_the_tool_ends(rasp(dir.path(), &slow).env("RASP_RUBOCOP", &slow));
    let text = text(&output);
    for name in ["A", "B", "C"] {
        assert!(
            text.contains(&format!("failed {name}.rb  slow timed out after 1s")),
            "{text}"
        );
    }
    assert_eq!(output.status.code(), Some(2), "{text}");
}

#[cfg(unix)]
#[test]
fn a_pause_of_rasp_and_its_formatter_does_not_count_as_waiting() {
    use std::process::Stdio;

    use nix::sys::signal::{Signal, kill};
    use nix::sys::stat::Mode;
    use nix::unistd::Pid;

    const LIMIT: Duration = Duration::from_secs(4);

    struct GoOn([Pid; 2]);

    impl Drop for GoOn {
        fn drop(&mut self) {
            for pid in self.0 {
                _ = kill(pid, Signal::SIGCONT);
            }
        }
    }

    let dir = project(&format!("[limits]\ntimeout = {}\n", LIMIT.as_secs()));
    let tools = tempfile::tempdir().unwrap();
    let [once, began, go] = ["once", "began", "go"].map(|name| tools.path().join(name));
    nix::unistd::mkfifo(&go, Mode::S_IRWXU).unwrap();
    let formatter = fake(
        tools.path(),
        "formatter",
        &format!(
            "case \"$*\" in *--version*) exit ;; esac\nif mkdir '{}' 2>/dev/null; then\n  echo $$ > '{1}.new'\n  mv '{1}.new' '{1}'\n  read go < '{2}'\nfi\necho '====================' >&2\nexec cat",
            once.display(),
            began.display(),
            go.display()
        ),
    );
    let run = rasp(dir.path(), &formatter)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = Instant::now();
    while !began.exists() {
        assert!(started.elapsed() < Duration::from_mins(2), "never started");
        std::thread::sleep(Duration::from_millis(5));
    }
    let id = |text: &str| Pid::from_raw(text.trim().parse().unwrap());
    let both = GoOn([
        id(&run.id().to_string()),
        id(&std::fs::read_to_string(&began).unwrap()),
    ]);
    for pid in both.0 {
        kill(pid, Signal::SIGSTOP).unwrap();
    }
    std::thread::sleep(LIMIT * 3 / 2);
    drop(both);
    std::thread::sleep(LIMIT / 8);
    let answer = std::thread::spawn(move || std::fs::write(go, "go\n"));
    let output = run.wait_with_output().unwrap();
    let text = text(&output);
    assert_eq!(output.status.code(), Some(0), "{text}");
    assert!(!text.contains("timed out"), "{text}");
    answer.join().unwrap().unwrap();
}

#[cfg(unix)]
#[test]
fn a_formatter_past_the_memory_limit_fails_its_file() {
    if Command::new("python3").arg("--version").output().is_err() {
        return;
    }
    let dir = project("[limits]\nmemory = 100\n");
    let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let hungry = fake(
        tools.path(),
        "hungry",
        "exec python3 -c 'import time; data = b\"x\" * (600 * 1024 * 1024); time.sleep(600)'",
    );
    let output = output_before_the_tool_ends(&mut rasp(dir.path(), &hungry));
    let text = text(&output);
    assert!(
        text.contains("failed deploy.rb  hungry used more than 100 MiB of memory"),
        "{text}"
    );
    assert_eq!(output.status.code(), Some(2), "{text}");
}

#[cfg(unix)]
#[test]
fn a_terminated_rasp_takes_its_formatter_and_its_children_down() {
    use std::io::{BufRead as _, BufReader, Read as _};
    use std::os::unix::process::ExitStatusExt as _;
    use std::process::Stdio;

    use nix::sys::signal::{Signal, kill};
    use nix::unistd::Pid;

    signals::are_heard();

    let dir = project("");
    let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let slow = fake(
        tools.path(),
        "slow",
        "(sleep 60; echo outlived rasp >&3) &\necho started >&3\nwait",
    );
    let mut child = Command::new("sh")
        .args(["-c", "exec \"$0\" fmt --check . 3>&1 >/dev/null 2>&1"])
        .arg(env!("CARGO_BIN_EXE_rasp"))
        .current_dir(dir.path())
        .env("RASP_NO_CACHE", "1")
        .env("RASP_RUBOCOP", &slow)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("{error}"));
    let mut held_by_all = child
        .stdout
        .take()
        .map_or_else(|| panic!("no pipe"), BufReader::new);
    let mut said = String::new();
    _ = held_by_all
        .read_line(&mut said)
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(said, "started\n", "the fake formatter never started");
    let rasp = Pid::from_raw(i32::try_from(child.id()).unwrap_or_else(|error| panic!("{error}")));
    kill(rasp, Signal::SIGTERM).unwrap_or_else(|error| panic!("{error}"));
    let status = child.wait().unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(status.signal(), Some(Signal::SIGTERM as i32), "{status:?}");
    said.clear();
    _ = held_by_all
        .read_to_string(&mut said)
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(said, "", "the formatter outlived rasp");
}

#[cfg(unix)]
#[test]
fn a_formatter_that_starts_while_rasp_is_stopped_ends_too() {
    use std::process::Stdio;

    use nix::sys::signal::{Signal, kill};
    use nix::unistd::Pid;

    signals::are_heard();

    let dir = project("");
    let tools = tempfile::tempdir().unwrap();
    let marker = tools.path().join("started");
    let slow = fake(
        tools.path(),
        "slow",
        &format!(
            "kill $PPID\necho $$ >> '{}'\nexec sleep 60",
            marker.display()
        ),
    );
    for _ in 0..20 {
        let runs: Vec<_> = (0..12)
            .map(|_| {
                rasp(dir.path(), &slow)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .unwrap()
            })
            .collect();
        for mut run in runs {
            _ = run.wait().unwrap();
        }
    }
    let started = std::fs::read_to_string(&marker).unwrap_or_default();
    let ours = [slow.to_str().unwrap(), "sleep 60"];
    let mut left: Vec<&str> = started.lines().collect();
    let ended = Instant::now();
    while !left.is_empty() && ended.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(20));
        left.retain(|pid| running::runs(pid, &ours));
    }
    for pid in &left {
        _ = kill(Pid::from_raw(pid.parse().unwrap()), Signal::SIGKILL);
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
    let killed = tools.path().join("killed");
    let slow = fake(
        tools.path(),
        "slow",
        &format!(
            "echo began> \"{}\"\r\nfor /l %%i in (1,1,120) do if not exist \"{}\" ping -n 2 127.0.0.1 >nul\r\necho ended> \"{}\"",
            began.display(),
            killed.display(),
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
    std::fs::write(&killed, "").unwrap_or_else(|error| panic!("{error}"));
    std::thread::sleep(Duration::from_secs(5));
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
        .env("RASP_RUBOCOP", &slow)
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
    assert!(named.contains("deploy.rb"), "{sarif}");
    assert!(read("out.md").contains("deploy.rb"), "{}", read("out.md"));
}

#[test]
fn a_line_of_a_diff_is_not_a_file_that_was_not_formatted() {
    let dir = project("[tasks.style]\nstep = \"fmt\"\nargs = [\"--diff\"]\n");
    std::fs::remove_file(dir.path().join("deploy.rb")).unwrap_or_else(|error| panic!("{error}"));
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
    std::fs::remove_file(dir.path().join("deploy.rb")).unwrap_or_else(|error| panic!("{error}"));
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
