use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

const DASH: &str = "\u{2014}";

struct Project {
    dir: tempfile::TempDir,
    cache: PathBuf,
    _cache_dir: tempfile::TempDir,
}

impl Project {
    fn new() -> Self {
        let cache_dir = tempfile::tempdir().unwrap();
        Self::with_cache(cache_dir.path().to_path_buf(), cache_dir)
    }

    fn with_cache(cache: PathBuf, cache_dir: tempfile::TempDir) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let project = Self {
            dir,
            cache,
            _cache_dir: cache_dir,
        };
        project.write("rasp.toml", "");
        project
    }

    fn path(&self) -> PathBuf {
        self.dir.path().canonicalize().unwrap()
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.path().join(name)).unwrap()
    }

    fn command(&self, args: &[&str], cwd: &Path, env: &[(&str, &str)]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        _ = command
            .args(args)
            .current_dir(cwd)
            .env("RASP_CACHE_DIR", &self.cache)
            .env_remove("RASP_NO_CACHE")
            .env_remove("RASP_NO_DAEMON")
            .env_remove("RASP_DAEMON_TIMEOUT_MS")
            .env_remove("RASP_DAEMON_IDLE_SECS")
            .env_remove("GITHUB_ACTIONS");
        for (key, value) in env {
            _ = command.env(key, value);
        }
        command
    }

    fn run_in(&self, cwd: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
        self.command(args, cwd, env).output().unwrap()
    }

    fn rasp(&self, args: &[&str]) -> Output {
        self.run_in(&self.path(), args, &[])
    }

    fn rules_in(&self, cwd: &Path, args: &[&str], env: &[(&str, &str)]) -> Vec<String> {
        let mut full = args.to_vec();
        full.extend(["--format", "json"]);
        let output = self.run_in(cwd, &full, env);
        let value: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
            panic!(
                "{error}: {}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            )
        });
        let mut rules: Vec<String> = value["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["rule"].as_str().unwrap().to_owned())
            .collect();
        rules.sort();
        rules
    }

    fn rules(&self, args: &[&str]) -> Vec<String> {
        self.rules_in(&self.path(), args, &[])
    }

    fn status(&self) -> Value {
        let output = self.rasp(&["daemon", "status", "--json"]);
        serde_json::from_slice(&output.stdout).unwrap()
    }

    fn requests(&self) -> u64 {
        self.status()["daemon"]["requests"].as_u64().unwrap()
    }

    fn start(&self, env: &[(&str, &str)]) -> Daemon<'_> {
        let output = self.run_in(&self.path(), &["daemon", "start"], env);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        let pid = stdout
            .trim()
            .strip_prefix("daemon started, pid ")
            .and_then(|pid| pid.parse().ok())
            .unwrap_or_else(|| panic!("{stdout}"));
        Daemon { project: self, pid }
    }
}

struct Daemon<'a> {
    project: &'a Project,
    pid: u32,
}

impl Drop for Daemon<'_> {
    fn drop(&mut self) {
        drop(
            self.project
                .command(&["daemon", "stop"], self.project.dir.path(), &[])
                .output(),
        );
        if alive(self.pid) {
            kill(self.pid);
        }
    }
}

#[cfg(unix)]
fn alive(pid: u32) -> bool {
    let output = Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .unwrap();
    let stat = String::from_utf8_lossy(&output.stdout);
    !stat.trim().is_empty() && !stat.trim_start().starts_with('Z')
}

#[cfg(windows)]
fn alive(pid: u32) -> bool {
    let output = Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).contains(&pid.to_string())
}

#[cfg(unix)]
fn kill(pid: u32) {
    drop(Command::new("kill").args(["-9", &pid.to_string()]).status());
}

#[cfg(windows)]
fn kill(pid: u32) {
    drop(
        Command::new("taskkill")
            .args(["/F", "/PID", &pid.to_string()])
            .status(),
    );
}

fn wait_until(limit: Duration, done: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + limit;
    while Instant::now() < deadline {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    done()
}

#[test]
fn check_spell_and_fix_go_through_the_daemon_and_see_edits() {
    let project = Project::new();
    project.write("notes.txt", &format!("one {DASH} two\n"));
    let _daemon = project.start(&[]);
    assert_eq!(project.rules(&["check"]), ["no-em-dash"], "first run");
    project.write("notes.txt", "one, two\n");
    assert!(project.rules(&["check"]).is_empty(), "sees the edit");
    project.write("spelling.txt", &format!("{}\n", ["t", "eh"].concat()));
    assert_eq!(project.rules(&["spell"]), ["typos"], "spell");
    project.write("fix.rs", "fn a() {}  \n");
    let fixed = project.rasp(&["check", "--fix"]);
    assert!(
        fixed.status.success(),
        "{}",
        String::from_utf8_lossy(&fixed.stdout)
    );
    assert_eq!(project.read("fix.rs"), "fn a() {}\n", "fixed by the daemon");
    assert_eq!(project.requests(), 4, "{}", project.status());
    assert!(
        project.rasp(&["daemon", "stop"]).status.success(),
        "stopped"
    );
    assert!(
        !project.rasp(&["daemon", "status"]).status.success(),
        "gone"
    );
    project.write("notes.txt", &format!("again {DASH}\n"));
    assert_eq!(project.rules(&["check"]), ["no-em-dash"], "runs locally");
}

#[test]
fn a_nested_project_root_runs_locally() {
    let project = Project::new();
    project.write("nested/rasp.toml", "");
    project.write("nested/notes.txt", &format!("one {DASH} two\n"));
    let _daemon = project.start(&[]);
    let nested = project.path().join("nested");
    assert_eq!(
        project.rules_in(&nested, &["check"], &[]),
        ["no-em-dash"],
        "nested root"
    );
    assert_eq!(project.requests(), 0, "{}", project.status());
    drop(project.rules(&["check"]));
    assert_eq!(project.requests(), 1, "{}", project.status());
}

#[test]
fn mcp_check_and_agent_hooks_go_through_the_daemon() {
    let project = Project::new();
    project.write("bad.json", "{\n");
    project.write("main.rs", "fn main() {}\u{200B}\n");
    let _daemon = project.start(&[]);
    let payload = json!({ "hook_event_name": "PostToolUse", "tool_name": "Write", "cwd": project.path(), "tool_input": { "file_path": project.path().join("main.rs") } });
    let mut hook = project
        .command(&["hook", "claude", "post-tool"], &project.path(), &[])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    hook.stdin
        .take()
        .unwrap()
        .write_all(payload.to_string().as_bytes())
        .unwrap();
    let output = hook.wait_with_output().unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(project.read("main.rs"), "fn main() {}\n", "hook fixed it");
    assert_eq!(project.requests(), 1, "hook: {}", project.status());

    let mut mcp = project
        .command(&["mcp"], &project.path(), &[])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = mcp.stdin.take().unwrap();
    let mut lines = BufReader::new(mcp.stdout.take().unwrap()).lines();
    writeln!(stdin, "{}", json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}})).unwrap();
    drop(lines.next().unwrap().unwrap());
    writeln!(stdin, "{}", json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"check","arguments":{"paths":["bad.json"]}}})).unwrap();
    let check: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
    assert_eq!(
        check["result"]["structuredContent"]["diagnostics"][0]["rule"], "json-syntax",
        "{check}"
    );
    drop(stdin);
    drop(mcp.wait());
    assert_eq!(project.requests(), 2, "mcp: {}", project.status());
}

#[test]
fn cache_clean_stops_the_daemon_and_nothing_comes_back() {
    for args in [vec!["cache", "clean"], vec!["cache", "clean", "--all"]] {
        let project = Project::new();
        project.write("notes.txt", &format!("one {DASH} two\n"));
        let daemon = project.start(&[]);
        assert_eq!(project.rules(&["check"]), ["no-em-dash"], "{args:?}");
        let cleaned = project.rasp(&args);
        assert!(
            cleaned.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&cleaned.stderr)
        );
        assert!(
            wait_until(Duration::from_secs(2), || !alive(daemon.pid)),
            "{args:?}: daemon stopped"
        );
        std::thread::sleep(Duration::from_secs(1));
        assert!(
            !project.cache.join("results").exists(),
            "{args:?}: nothing re-created"
        );
    }
}

#[test]
fn concurrent_starts_leave_one_daemon() {
    let project = Project::new();
    let mut starts = Vec::new();
    for _ in 0..4 {
        starts.push(
            project
                .command(&["daemon", "start"], &project.path(), &[])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap(),
        );
    }
    let outputs: Vec<Output> = starts
        .into_iter()
        .map(|child| child.wait_with_output().unwrap())
        .collect();
    let pid = u32::try_from(project.status()["daemon"]["pid"].as_u64().unwrap()).unwrap();
    let _daemon = Daemon {
        project: &project,
        pid,
    };
    for output in &outputs {
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success(),
            "{stdout}{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            stdout.trim_end().ends_with(&format!("pid {pid}")),
            "{stdout}"
        );
    }
}

#[test]
fn an_idle_daemon_exits() {
    let project = Project::new();
    let daemon = project.start(&[("RASP_DAEMON_IDLE_SECS", "1")]);
    assert!(
        wait_until(Duration::from_secs(30), || !alive(daemon.pid)),
        "exited"
    );
}

#[cfg(unix)]
#[test]
fn stalled_clients_do_not_block_others() {
    let project = Project::new();
    project.write("notes.txt", &format!("one {DASH} two\n"));
    let _daemon = project.start(&[]);
    let socket = project.status()["socket"].as_str().unwrap().to_owned();
    let silent = std::os::unix::net::UnixStream::connect(&socket).unwrap();
    let mut partial = std::os::unix::net::UnixStream::connect(&socket).unwrap();
    partial.write_all(b"{\"op\":").unwrap();
    let started = Instant::now();
    assert_eq!(project.rules(&["check"]), ["no-em-dash"]);
    assert!(started.elapsed() < Duration::from_secs(5), "not blocked");
    assert_eq!(project.requests(), 1, "{}", project.status());
    drop((silent, partial));
}

#[cfg(unix)]
#[test]
fn a_stalled_daemon_times_out_and_the_client_runs_locally() {
    let project = Project::new();
    project.write("notes.txt", &format!("one {DASH} two\n"));
    let daemon = project.start(&[]);
    let signal = |name: &str| {
        assert!(
            Command::new("kill")
                .args([name, &daemon.pid.to_string()])
                .status()
                .unwrap()
                .success()
        );
    };
    signal("-STOP");
    let started = Instant::now();
    let rules = project.rules_in(
        &project.path(),
        &["check"],
        &[("RASP_DAEMON_TIMEOUT_MS", "500")],
    );
    let elapsed = started.elapsed();
    signal("-CONT");
    assert_eq!(rules, ["no-em-dash"], "local result");
    assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");
    assert_eq!(project.requests(), 0, "{}", project.status());
}

#[cfg(unix)]
#[test]
fn the_daemon_exits_when_its_socket_is_removed() {
    let project = Project::new();
    let daemon = project.start(&[]);
    let socket = project.status()["socket"].as_str().unwrap().to_owned();
    std::fs::remove_file(socket).unwrap();
    assert!(
        wait_until(Duration::from_secs(3), || !alive(daemon.pid)),
        "exited"
    );
}

#[cfg(unix)]
#[test]
fn a_long_cache_path_uses_a_short_socket() {
    let cache_dir = tempfile::tempdir().unwrap();
    let cache = cache_dir.path().join("c".repeat(80)).join("d".repeat(40));
    let project = Project::with_cache(cache, cache_dir);
    project.write("notes.txt", &format!("one {DASH} two\n"));
    let _daemon = project.start(&[]);
    let socket = project.status()["socket"].as_str().unwrap().to_owned();
    assert!(socket.len() <= 100, "{socket}");
    assert!(
        Path::new(&socket).starts_with(std::env::temp_dir()),
        "{socket}"
    );
    assert_eq!(project.rules(&["check"]), ["no-em-dash"]);
    assert_eq!(project.requests(), 1, "{}", project.status());
}

#[cfg(unix)]
#[test]
fn start_reports_why_the_daemon_failed() {
    let project = Project::new();
    let socket = PathBuf::from(project.status()["socket"].as_str().unwrap());
    std::fs::create_dir_all(&socket).unwrap();
    std::fs::write(socket.join("keep"), "").unwrap();
    let started = Instant::now();
    let output = project.rasp(&["daemon", "start"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{stderr}");
    assert!(stderr.contains("the daemon exited with"), "{stderr}");
    assert!(stderr.contains("cannot remove"), "{stderr}");
    assert!(started.elapsed() < Duration::from_secs(5), "did not wait");
}

#[test]
fn the_daemon_goes_idle_after_a_cold_run_and_stops_promptly() {
    let project = Project::new();
    project.write(".gitignore", "dist/\n");
    project.write("_typos.toml", "[default]\n");
    project.write("package.json", "{\"name\": \"shop\"}\n");
    for dir in ["src", "src/models", "test", "docs"] {
        project.write(&format!("{dir}/.gitignore"), "*.tmp\n");
        for index in 0..5 {
            project.write(
                &format!("{dir}/file{index}.ts"),
                &format!("export const value{index} = {index};\n"),
            );
        }
    }
    let daemon = project.start(&[]);
    drop(project.rules(&["check"]));
    drop(project.rules(&["spell"]));
    std::thread::sleep(Duration::from_secs(1));
    #[cfg(target_os = "linux")]
    {
        let ticks = || {
            let stat = std::fs::read_to_string(format!("/proc/{}/stat", daemon.pid)).unwrap();
            let fields: Vec<&str> = stat.rsplit_once(") ").unwrap().1.split(' ').collect();
            fields[11].parse::<u64>().unwrap() + fields[12].parse::<u64>().unwrap()
        };
        let before = ticks();
        std::thread::sleep(Duration::from_secs(2));
        let used = ticks() - before;
        assert!(used < 20, "busy while idle: {used} ticks in 2s");
    }
    assert!(project.rasp(&["daemon", "stop"]).status.success());
    assert!(
        wait_until(Duration::from_secs(1), || !alive(daemon.pid)),
        "stopped promptly"
    );
}

fn cached_entries(project: &Project) -> u64 {
    let output = project.rasp(&["cache", "stats", "--json"]);
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    value["entries"].as_u64().unwrap()
}

#[test]
fn background_rechecks_skip_ignored_files_and_follow_new_dirs() {
    let tree = |project: &Project| {
        project.write(".gitignore", "node_modules/\ndist/\n*.log\n");
        project.write("index.js", "const a = 1;\n");
    };
    let plain = Project::new();
    tree(&plain);
    plain.write("src/new/kept.txt", "x  \n");
    drop(plain.run_in(&plain.path(), &["check"], &[("RASP_NO_DAEMON", "1")]));
    let expected = cached_entries(&plain);

    let project = Project::new();
    tree(&project);
    let daemon = project.start(&[]);
    assert!(project.rasp(&["check"]).status.success());
    project.write("debug.log", "x  \n");
    for i in 0..20 {
        project.write(&format!("dist/b{i}.js"), "var x = 1;  \n");
        project.write(&format!("node_modules/p/lib/m{i}.json"), "{\"a\": 1}  \n");
    }
    std::fs::create_dir_all(project.path().join("src/new")).unwrap();
    assert!(
        wait_until(Duration::from_mins(1), || {
            project.write("src/new/kept.txt", "x  \n");
            std::thread::sleep(Duration::from_millis(500));
            cached_entries(&project) >= expected
        }),
        "a file in a folder created after the start was rechecked"
    );
    assert!(project.rasp(&["daemon", "stop"]).status.success());
    assert!(wait_until(Duration::from_secs(30), || !alive(daemon.pid)));
    assert_eq!(cached_entries(&project), expected);
}

#[test]
fn a_fix_run_the_daemon_does_not_answer_in_time_is_not_fixed_again_locally() {
    let project = Project::new();
    for i in 0..300 {
        project.write(&format!("f{i}.txt"), "x  \n");
    }
    let _daemon = project.start(&[]);
    let output = project.run_in(
        &project.path(),
        &["check", "--fix"],
        &[("RASP_DAEMON_TIMEOUT_MS", "1")],
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{stderr}");
    assert!(stderr.contains("did not fix the files again"), "{stderr}");
    assert!(output.stdout.is_empty(), "no local run");
    let again = project.rasp(&["check", "--fix"]);
    assert!(
        again.status.success(),
        "{}",
        String::from_utf8_lossy(&again.stderr)
    );
    assert!((0..300).all(|i| project.read(&format!("f{i}.txt")) == "x\n"));
}

#[cfg(unix)]
#[test]
fn the_daemon_drops_a_fix_run_whose_client_left() {
    let project = Project::new();
    project.write("fix.rs", "fn a() {}  \n");
    let daemon = project.start(&[]);
    let status = project.status();
    let socket = status["socket"].as_str().unwrap().to_owned();
    let run = json!({
        "op": "run",
        "build": status["daemon"]["build"],
        "job": {
            "tool": "Check",
            "start": project.path(),
            "config": null,
            "paths": [],
            "only": null,
            "fix": true,
            "rules": [],
        },
    });
    let signal = |name: &str| {
        assert!(
            Command::new("kill")
                .args([name, &daemon.pid.to_string()])
                .status()
                .unwrap()
                .success()
        );
    };
    signal("-STOP");
    let mut client = std::os::unix::net::UnixStream::connect(&socket).unwrap();
    client.write_all(format!("{run}\n").as_bytes()).unwrap();
    drop(client);
    signal("-CONT");
    assert!(wait_until(Duration::from_secs(30), || project.requests() == 1));
    drop(project.rasp(&["check"]));
    assert_eq!(project.requests(), 2, "{}", project.status());
    assert_eq!(project.read("fix.rs"), "fn a() {}  \n", "not fixed");
    assert!(project.rasp(&["check", "--fix"]).status.success());
    assert_eq!(project.read("fix.rs"), "fn a() {}\n");
}

#[cfg(unix)]
#[test]
fn the_daemon_exits_when_its_project_is_deleted() {
    let project = Project::new();
    let daemon = project.start(&[]);
    std::fs::remove_dir_all(project.path()).unwrap();
    assert!(wait_until(Duration::from_secs(5), || !alive(daemon.pid)));
}
