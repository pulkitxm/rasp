use std::fs::{File, TryLockError};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

#[path = "support/time_limit.rs"]
mod time_limit;

const PART: &str = "RASP_TEST_STOPPED_PART";
const FOLDER: &str = "RASP_TEST_STOPPED_FOLDER";
const PARTS: &str = "a_part_of_the_tests_below";
const RETURNS_WITHIN: Duration = Duration::from_secs(5);
const GOES_ON_FOR: Duration = Duration::from_mins(3);
const HUNGRY: usize = 600 * 1024 * 1024;
const AT_ONCE: usize = 24;

fn now() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis()
}

fn part(name: &str, folder: &Path) -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    _ = command
        .args(["--exact", PARTS])
        .env(PART, name)
        .env(FOLDER, folder);
    command
}

fn wait_for_a_tick(folder: &Path) {
    let started = Instant::now();
    while last_tick(folder).is_none() {
        assert!(started.elapsed() < GOES_ON_FOR, "no tick");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn go_on_and_tell(folder: &Path) {
    let held = File::create(folder.join("held")).unwrap();
    held.lock().unwrap();
    let mut ticks = File::create(folder.join("ticks")).unwrap();
    let started = Instant::now();
    while started.elapsed() < GOES_ON_FOR && !folder.join("end").exists() {
        writeln!(ticks, "{}", now()).unwrap();
        std::thread::sleep(Duration::from_millis(200));
    }
    drop(File::create(folder.join("went-on")));
}

#[test]
fn a_part_of_the_tests_below() {
    let Some(folder) = std::env::var_os(FOLDER) else {
        return;
    };
    let folder = Path::new(&folder);
    let name = std::env::var(PART).unwrap();
    match name.as_str() {
        "copy" => drop(part("grandchild", folder).spawn().unwrap()),
        "grandchild" => go_on_and_tell(folder),
        "fail" => {
            wait_for_a_tick(folder);
            std::fs::write(folder.join("failed"), now().to_string()).unwrap();
            panic!("the command failed");
        }
        "gone" => {
            assert!(part("copy", folder).status().unwrap().success());
            wait_for_a_tick(folder);
        }
        "slow" | "hungry" => {
            assert!(part("copy", folder).status().unwrap().success());
            wait_for_a_tick(folder);
            let data = vec![1_u8; if name == "hungry" { HUNGRY } else { 0 }];
            std::thread::sleep(GOES_ON_FOR);
            assert!(data.iter().all(|byte| *byte == 1));
            drop(File::create(folder.join("went-on")));
        }
        other => panic!("no part {other}"),
    }
}

fn last_tick(folder: &Path) -> Option<u128> {
    let ticks = std::fs::read_to_string(folder.join("ticks")).ok()?;
    let (whole, _) = ticks.rsplit_once('\n')?;
    Some(whole.lines().last()?.parse().unwrap())
}

fn nothing_went_on(folder: &Path, stopped: u128, returned: u128, said: &str) {
    let took = returned.saturating_sub(stopped);
    assert!(
        took < RETURNS_WITHIN.as_millis(),
        "it returned {took} ms after the stop: {said}"
    );
    let held = File::open(folder.join("held")).unwrap();
    let is_free = !matches!(held.try_lock(), Err(TryLockError::WouldBlock));
    std::thread::sleep(Duration::from_millis(500));
    let last = last_tick(folder).unwrap();
    drop(File::create(folder.join("end")));
    assert!(is_free, "the grandchild runs on: {said}");
    assert!(
        last <= returned,
        "the grandchild wrote {} ms after the return: {said}",
        last - returned
    );
    assert!(
        !folder.join("went-on").exists(),
        "it ran to its end: {said}"
    );
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[cfg(unix)]
fn tool(folder: &Path, name: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let path = folder.join(name);
    let script = format!(
        "#!/bin/sh\n{PART}={name} {FOLDER}='{}' '{}' --exact {PARTS}\n[ {name} = gone ] || touch '{}'\n",
        folder.display(),
        std::env::current_exe().unwrap().display(),
        folder.join("went-on").display()
    );
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[cfg(windows)]
fn tool(folder: &Path, name: &str) -> PathBuf {
    let path = folder.join(format!("{name}.cmd"));
    let script = format!(
        "@echo off\r\nset \"{PART}={name}\"\r\nset \"{FOLDER}={}\"\r\n\"{}\" --exact {PARTS}\r\nif not {name}==gone echo on> \"{}\"\r\n",
        folder.display(),
        std::env::current_exe().unwrap().display(),
        folder.join("went-on").display()
    );
    std::fs::write(&path, script).unwrap();
    path
}

struct Formatted {
    folder: tempfile::TempDir,
    code: Option<i32>,
    returned: u128,
    said: String,
}

impl Formatted {
    fn with(limits: &str, name: &str) -> Self {
        let project = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(project.path().join(".git")).unwrap();
        std::fs::write(project.path().join("rasp.toml"), limits).unwrap();
        std::fs::write(project.path().join("deploy.rb"), "a  = 1\n").unwrap();
        let folder = tempfile::tempdir().unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", "--check", "."])
            .current_dir(project.path())
            .env("NO_COLOR", "1")
            .env("RASP_NO_CACHE", "1")
            .env("RASP_RUBOCOP", tool(folder.path(), name))
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        Self {
            returned: now(),
            code: output.status.code(),
            said: text(&output),
            folder,
        }
    }

    fn stopped_everything(&self, reason: &str) {
        let said = &self.said;
        assert!(said.contains(reason), "{said}");
        assert_eq!(self.code, Some(2), "{said}");
        let folder = self.folder.path();
        let stopped = last_tick(folder).unwrap();
        nothing_went_on(folder, stopped, self.returned, said);
    }
}

fn past_its_time_limit(name: &str) {
    let reason = |limit| format!("failed deploy.rb  {name} timed out after {limit}s");
    let (limit, formatted) = time_limit::enough(
        2,
        |limit| Formatted::with(&format!("[limits]\ntimeout = {limit}\n"), name),
        |formatted, limit| {
            !formatted.said.contains(&reason(limit)) || last_tick(formatted.folder.path()).is_none()
        },
    );
    formatted.stopped_everything(&reason(limit));
}

#[test]
fn a_tool_past_its_time_limit_leaves_no_grandchild() {
    past_its_time_limit("slow");
}

#[test]
fn a_tool_that_ended_but_left_a_grandchild_on_its_output_keeps_to_the_time_limit() {
    past_its_time_limit("gone");
}

#[test]
fn a_tool_past_its_memory_limit_leaves_no_grandchild() {
    Formatted::with("[limits]\nmemory = 200\n", "hungry")
        .stopped_everything("failed deploy.rb  hungry used more than 200 MiB of memory");
}

fn git(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new("git");
    _ = command
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@example.com",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .env_remove("RASP_SKIP_HOOKS")
        .env("NO_COLOR", "1");
    command
}

fn repository(hooks: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("rasp.toml"), hooks).unwrap();
    std::fs::write(root.join("a.txt"), "a\n").unwrap();
    for args in [&["init", "-q"][..], &["add", "a.txt"]] {
        assert!(git(root, args).status().unwrap().success());
    }
    let installed = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["hooks", "install"])
        .current_dir(root)
        .output()
        .unwrap();
    assert!(installed.status.success(), "{}", text(&installed));
    dir
}

fn commit(dir: &Path) -> Command {
    let mut commit = git(dir, &["commit", "-q", "-m", "feat: a"]);
    _ = commit.stdin(Stdio::null());
    commit
}

fn marker() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(300);
    let seconds = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("{seconds}.{}", std::process::id())
}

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

fn nothing_is_left(marker: &str, said: &str) {
    let returned = Instant::now();
    loop {
        let left = left(marker);
        if left.is_empty() {
            return;
        }
        assert!(
            returned.elapsed() < RETURNS_WITHIN,
            "these go on: {left:#?}: {said}"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn stopped_by_a_failure(slow: impl Fn(&str, &str) -> String) {
    let folder = tempfile::tempdir().unwrap();
    let run = |name: &str| {
        let slashes = |path: &Path| path.display().to_string().replace('\\', "/");
        format!(
            "{PART}={name} {FOLDER}='{}' '{}' --exact {PARTS}",
            slashes(folder.path()),
            slashes(&std::env::current_exe().unwrap())
        )
    };
    let marker = marker();
    let dir = repository(&format!(
        "[hooks.pre-commit]\nparallel = true\n[[hooks.pre-commit.commands]]\nname = \"bad\"\nrun = \"{}\"\n[[hooks.pre-commit.commands]]\nname = \"slow\"\nrun = \"{}\"\n",
        run("fail"),
        slow(&run("grandchild"), &marker)
    ));
    let output = commit(dir.path()).output().unwrap();
    let returned = now();
    let said = text(&output);
    assert!(!output.status.success(), "{said}");
    assert!(said.contains("stop slow"), "{said}");
    let stopped = std::fs::read_to_string(folder.path().join("failed")).unwrap();
    nothing_went_on(folder.path(), stopped.parse().unwrap(), returned, &said);
    nothing_is_left(&marker, &said);
    assert!(!dir.path().join("slow.log").exists(), "{said}");
}

#[test]
fn a_command_that_another_one_stops_leaves_no_grandchild_and_frees_the_output() {
    stopped_by_a_failure(|grandchild, marker| {
        format!("(sleep {marker} &); ({grandchild} &); sleep {marker}; touch slow.log")
    });
}

#[test]
fn a_command_that_ended_but_left_a_grandchild_on_its_output_is_stopped_too() {
    stopped_by_a_failure(|grandchild, marker| format!("(sleep {marker} &); ({grandchild} &)"));
}

#[test]
fn a_stopped_command_never_finishes_when_many_commits_run_at_once() {
    let marker = marker();
    let hooks = format!(
        "[hooks.pre-commit]\nparallel = true\ncommands = [{{ name = \"bad\", run = \"until [ -e began.log ]; do sleep 0.1; done; exit 1\" }}, {{ name = \"slow\", run = \"touch began.log; sleep {marker}; touch slow.log\" }}]\n"
    );
    let dirs: Vec<_> = (0..AT_ONCE).map(|_| repository(&hooks)).collect();
    let running: Vec<_> = dirs
        .iter()
        .map(|dir| {
            commit(dir.path())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    for commit in running {
        let output = commit.wait_with_output().unwrap();
        let said = text(&output);
        assert!(!output.status.success(), "{said}");
        assert!(said.contains("stop slow"), "{said}");
    }
    nothing_is_left(&marker, "after all commits");
    let finished = dirs
        .iter()
        .filter(|dir| dir.path().join("slow.log").exists());
    assert_eq!(finished.count(), 0, "stopped commands went on");
}
