use std::io::{BufRead as _, BufReader, Read as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

const MANIFEST: &str = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";

const RETURNS: &str = "pub fn one() -> i32 {\n    return 1;\n}\n";

const RETURNED: &str = "pub fn one() -> i32 {\n    1\n}\n";

struct Project {
    _dir: tempfile::TempDir,
    root: PathBuf,
    cache: PathBuf,
}

impl Project {
    fn new(manifest: &str, settings: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().canonicalize().unwrap();
        let root = base.join("my app");
        let cache = base.join("cache");
        write(&root.join("Cargo.toml"), manifest);
        write(&root.join("src/lib.rs"), RETURNS);
        write(&root.join(".gitignore"), "target\n");
        if !settings.is_empty() {
            write(&root.join("rasp.toml"), settings);
        }
        assert!(
            Command::new("git")
                .args(["init", "-q"])
                .current_dir(&root)
                .status()
                .unwrap()
                .success()
        );
        Self {
            _dir: dir,
            root,
            cache,
        }
    }

    fn rasp(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        _ = command
            .args(args)
            .current_dir(&self.root)
            .env("XDG_CACHE_HOME", &self.cache)
            .env("LOCALAPPDATA", &self.cache)
            .env("CARGO_BUILD_JOBS", "2")
            .env_remove("CARGO_TARGET_DIR")
            .env_remove("RASP_CACHE_DIR")
            .env_remove("GITHUB_ACTIONS");
        command
    }

    fn lib(&self) -> String {
        std::fs::read_to_string(self.root.join("src/lib.rs")).unwrap()
    }

    fn turns(&self) -> Vec<std::fs::File> {
        std::fs::read_dir(self.cache.join("rasp").join("cargo-turns"))
            .unwrap()
            .map(|entry| {
                let file = std::fs::File::options()
                    .write(true)
                    .open(entry.unwrap().path())
                    .unwrap();
                file.lock().unwrap();
                file
            })
            .collect()
    }
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn clippy_is_installed() -> bool {
    let found = Command::new("cargo")
        .args(["clippy", "--version"])
        .output()
        .is_ok_and(|output| output.status.success());
    assert!(
        found || std::env::var_os("CI").is_none(),
        "cargo clippy must be installed in CI"
    );
    found
}

fn first_line(child: &mut Child) -> (String, std::thread::JoinHandle<String>) {
    let mut stderr = BufReader::new(child.stderr.take().unwrap());
    let mut line = String::new();
    assert!(stderr.read_line(&mut line).unwrap() > 0);
    let rest = std::thread::spawn(move || {
        let mut rest = String::new();
        drop(stderr.read_to_string(&mut rest));
        rest
    });
    (line, rest)
}

#[test]
fn a_second_run_in_the_same_workspace_waits_for_the_first() {
    if !clippy_is_installed() {
        return;
    }
    for args in [&["lint", "--fix", "."][..], &["lint", "."][..]] {
        let project = Project::new(MANIFEST, "");
        drop(project.rasp(&["lint", "."]).output().unwrap());
        let held = project.turns();
        assert!(!held.is_empty());
        let mut second = project
            .rasp(args)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let (line, rest) = first_line(&mut second);
        assert!(line.starts_with("waiting for another rasp in "), "{line}");
        std::thread::sleep(Duration::from_millis(500));
        assert!(
            second.try_wait().unwrap().is_none(),
            "{args:?} did not wait"
        );
        assert_eq!(project.lib(), RETURNS, "{args:?}");
        drop(held);
        assert!(second.wait().unwrap().code().is_some());
        let rest = rest.join().unwrap();
        assert!(!rest.contains("gave up"), "{rest}");
        let wanted = if args.contains(&"--fix") {
            RETURNED
        } else {
            RETURNS
        };
        assert_eq!(project.lib(), wanted, "{args:?}: {rest}");
    }
}

#[test]
fn a_run_stops_waiting_for_another_rasp_after_a_while() {
    if !clippy_is_installed() {
        return;
    }
    let project = Project::new(MANIFEST, "[limits]\ntimeout = 1\n");
    drop(project.rasp(&["lint", "."]).output().unwrap());
    let held = project.turns();
    let started = Instant::now();
    let output = project.rasp(&["lint", "--fix", "."]).output().unwrap();
    let said = said(&output);
    assert!(started.elapsed() < Duration::from_secs(90), "{said}");
    assert_eq!(output.status.code(), Some(2), "{said}");
    assert!(
        said.contains("gave up after 15s waiting for another rasp in "),
        "{said}"
    );
    assert_eq!(project.lib(), RETURNS);
    drop(held);
}

#[test]
fn a_fix_names_a_workspace_that_cargo_cannot_read() {
    if !clippy_is_installed() {
        return;
    }
    let project = Project::new("[package\n", "");
    let output = project.rasp(&["lint", "--fix", "."]).output().unwrap();
    let said = said(&output);
    assert!(said.contains("clippy could not fix Cargo.toml"), "{said}");
    assert!(said.contains("clippy could not lint Cargo.toml"), "{said}");
    assert_eq!(project.lib(), RETURNS);
}

#[cfg(unix)]
mod stuck {
    use super::*;

    fn cargo_that(dir: &Path, clippy: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt as _;

        let script = dir.join("cargo");
        write(
            &script,
            &format!(
                "#!/bin/sh\nif [ \"$1\" = clippy ]; then\n  {clippy}\nfi\nexec cargo \"$@\"\n"
            ),
        );
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        script
    }

    fn parked(dir: &Path) -> (PathBuf, PathBuf) {
        let parked = dir.join("parked");
        let script = cargo_that(
            dir,
            &format!(
                "echo $$ > '{}'\n  sleep 3\n  touch Cargo.lock\n  exec sleep 60",
                parked.display()
            ),
        );
        (script, parked)
    }

    fn pid_in(parked: &Path) -> String {
        let started = Instant::now();
        loop {
            if let Ok(text) = std::fs::read_to_string(parked)
                && text.ends_with('\n')
            {
                return text.trim().to_owned();
            }
            assert!(started.elapsed() < Duration::from_secs(60));
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn is_running(pid: &str) -> bool {
        Command::new("ps")
            .args(["-o", "stat=", "-p", pid])
            .output()
            .is_ok_and(|output| {
                let state = String::from_utf8_lossy(&output.stdout);
                !state.trim().is_empty() && !state.trim().starts_with('Z')
            })
    }

    #[test]
    fn cargo_ends_with_rasp_and_leaves_no_lockfile() {
        if !clippy_is_installed() {
            return;
        }
        for args in [&["lint", "--fix", "."][..], &["lint", "."][..]] {
            for signal in ["TERM", "HUP", "INT", "QUIT"] {
                let project = Project::new(MANIFEST, "");
                let tools = tempfile::tempdir().unwrap();
                let (cargo, parked) = parked(tools.path());
                let mut rasp = project
                    .rasp(args)
                    .env("RASP_CARGO", &cargo)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .unwrap();
                let pid = pid_in(&parked);
                let signalled = Command::new("kill")
                    .args([format!("-{signal}"), rasp.id().to_string()])
                    .status()
                    .unwrap();
                assert!(signalled.success());
                assert!(!rasp.wait().unwrap().success());
                std::thread::sleep(Duration::from_secs(4));
                assert!(!is_running(&pid), "{args:?} {signal}: cargo still runs");
                assert!(
                    !project.root.join("Cargo.lock").exists(),
                    "{args:?} {signal}"
                );
                assert_eq!(project.lib(), RETURNS);
            }
        }
    }

    #[test]
    fn a_cargo_that_never_ends_is_stopped_and_named() {
        if !clippy_is_installed() {
            return;
        }
        for (args, reason) in [
            (
                &["lint", "--fix", "."][..],
                "clippy could not fix Cargo.toml",
            ),
            (&["lint", "."][..], "cargo timed out after 15s"),
        ] {
            let project = Project::new(MANIFEST, "[limits]\ntimeout = 1\n");
            let tools = tempfile::tempdir().unwrap();
            let pid = tools.path().join("parked");
            let cargo = cargo_that(
                tools.path(),
                &format!("echo $$ >> '{}'\n  exec sleep 120", pid.display()),
            );
            let started = Instant::now();
            let output = project
                .rasp(args)
                .env("RASP_CARGO", &cargo)
                .output()
                .unwrap();
            let said = said(&output);
            assert!(started.elapsed() < Duration::from_secs(100), "{said}");
            assert_eq!(output.status.code(), Some(2), "{said}");
            assert!(said.contains(reason), "{said}");
            assert!(said.contains("timed out after 15s"), "{said}");
            for pid in std::fs::read_to_string(&pid).unwrap().lines() {
                assert!(!is_running(pid), "cargo still runs");
            }
            assert_eq!(project.lib(), RETURNS);
            assert!(!project.root.join("Cargo.lock").exists());
        }
    }

    #[test]
    fn a_cargo_metadata_that_never_ends_fails_the_run() {
        use std::os::unix::fs::PermissionsExt as _;

        if !clippy_is_installed() {
            return;
        }
        let project = Project::new(MANIFEST, "[limits]\ntimeout = 1\n");
        let tools = tempfile::tempdir().unwrap();
        let cargo = tools.path().join("cargo");
        write(&cargo, "#!/bin/sh\nexec sleep 120\n");
        std::fs::set_permissions(&cargo, std::fs::Permissions::from_mode(0o755)).unwrap();
        let output = project
            .rasp(&["lint", "."])
            .env("RASP_CARGO", &cargo)
            .output()
            .unwrap();
        let said = said(&output);
        assert_eq!(output.status.code(), Some(2), "{said}");
        assert!(said.contains("timed out after 15s"), "{said}");
    }

    #[test]
    fn a_check_of_the_fixes_that_never_ends_takes_the_fixes_back() {
        if !clippy_is_installed() {
            return;
        }
        let project = Project::new(MANIFEST, "[limits]\ntimeout = 1\n");
        let tools = tempfile::tempdir().unwrap();
        let calls = tools.path().join("calls");
        let cargo = cargo_that(
            tools.path(),
            &format!(
                "echo >> '{calls}'\n  if [ \"$(wc -l < '{calls}')\" -eq 2 ]; then exec sleep 120; fi",
                calls = calls.display()
            ),
        );
        let output = project
            .rasp(&["lint", "--fix", "."])
            .env("RASP_CARGO", &cargo)
            .output()
            .unwrap();
        let said = said(&output);
        assert!(
            said.contains("the fixes of clippy could not be checked"),
            "{said}"
        );
        assert_eq!(project.lib(), RETURNS, "{said}");
    }
}

#[cfg(windows)]
mod stopped {
    use std::os::windows::process::CommandExt as _;

    use super::*;

    const NEW_PROCESS_GROUP: u32 = 0x0000_0200;

    const PARKED_CARGO: &str = "@echo off\r\nif \"%~1\"==\"clippy\" (\r\n  echo lock>\"%LOCK%\"\r\n  echo parked>>\"%PARKED%\"\r\n  ping -n 120 127.0.0.1 >nul\r\n)\r\ncargo %*\r\n";

    const CTRL_BREAK: &str = "param([uint32]$group)\r\nAdd-Type -Namespace Win32 -Name Signal -MemberDefinition '[DllImport(\"kernel32.dll\")] public static extern bool GenerateConsoleCtrlEvent(uint kind, uint group);'\r\n[Win32.Signal]::GenerateConsoleCtrlEvent(1, $group)\r\n";

    fn sent_ctrl_break(dir: &Path, group: u32) -> bool {
        let script = dir.join("ctrl-break.ps1");
        write(&script, CTRL_BREAK);
        let output = Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(script)
            .arg(group.to_string())
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stdout).trim() == "True"
    }

    #[test]
    fn ctrl_break_stops_a_fix_and_its_cargo() {
        if !clippy_is_installed() {
            return;
        }
        let project = Project::new(MANIFEST, "[limits]\ntimeout = 8\n");
        let tools = tempfile::tempdir().unwrap();
        let cargo = tools.path().join("parked.cmd");
        write(&cargo, PARKED_CARGO);
        let parked = tools.path().join("parked");
        let mut rasp = project
            .rasp(&["lint", "--fix", "."])
            .env("RASP_CARGO", &cargo)
            .env("PARKED", &parked)
            .env("LOCK", dunce::simplified(&project.root).join("Cargo.lock"))
            .creation_flags(NEW_PROCESS_GROUP)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let started = Instant::now();
        while !parked.is_file() {
            assert!(rasp.try_wait().unwrap().is_none(), "rasp ended too early");
            assert!(
                started.elapsed() < Duration::from_secs(100),
                "cargo never ran"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        let asked = Instant::now();
        if !sent_ctrl_break(tools.path(), rasp.id()) {
            drop(rasp.kill());
            drop(rasp.wait());
            return;
        }
        _ = rasp.wait().unwrap();
        assert!(
            asked.elapsed() < Duration::from_secs(60),
            "rasp kept running"
        );
        assert_eq!(project.lib(), RETURNS);
        assert!(!project.root.join("Cargo.lock").exists());
    }
}
