use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

const MESSY: &str = "import os\nx=1\n";

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(["-c", "user.email=dev@example.com", "-c", "user.name=Dev"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
}

fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    std::fs::create_dir_all(dir.path().join("app")).unwrap();
    write("app/rasp.toml", "");
    for name in ["a.py", "app/in.py"] {
        write(name, "x = 1\n");
    }
    git(dir.path(), &["add", "-A"]);
    git(dir.path(), &["commit", "-q", "-m", "start"]);
    for name in ["a.py", "app/in.py"] {
        write(name, MESSY);
    }
    git(dir.path(), &["add", "-A"]);
    dir
}

fn rasp(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(args)
        .current_dir(dir.join("app"))
        .env("NO_COLOR", "1")
        .env("RASP_CACHE_DIR", dir.join(".git/rasp-cache"))
        .env_remove("GITHUB_ACTIONS");
    command
}

fn said(command: &mut Command) -> String {
    let out = command.output().unwrap();
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn assert_only_inside(dir: &Path, how: &str) {
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
    assert_ne!(read("app/in.py"), MESSY, "{how}: inside");
    assert_eq!(read("a.py"), MESSY, "{how}: outside");
}

#[test]
fn a_run_over_changes_writes_python_files_of_the_project_only() {
    for args in [
        &["fmt", "--changed"][..],
        &["fmt", "--staged"],
        &["lint", "--fix", "--changed"],
        &["lint", "--fix", "--staged"],
        &["lint", "--fix-only", "--changed"],
    ] {
        let dir = repo();
        let text = said(&mut rasp(dir.path(), args));
        assert_only_inside(dir.path(), &format!("{args:?}: {text}"));
    }
}

#[test]
fn a_config_that_turns_fixes_on_writes_files_of_the_project_only() {
    let dir = repo();
    std::fs::write(dir.path().join("app/ruff.toml"), "fix = true\n").unwrap();
    let text = said(&mut rasp(dir.path(), &["lint", "--changed"]));
    assert_only_inside(dir.path(), &text);
}

#[test]
fn a_named_path_outside_the_project_is_still_written() {
    let dir = repo();
    let text = said(&mut rasp(dir.path(), &["fmt", "--changed=HEAD", ".."]));
    let outside = std::fs::read_to_string(dir.path().join("a.py")).unwrap();
    assert_ne!(outside, MESSY, "{text}");
}

fn call(dir: &Path, name: &str, arguments: &Value) -> Value {
    let mut child = rasp(dir, &["mcp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let client = json!({ "name": "test", "version": "1" });
    let start =
        json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": client });
    let params = json!({ "name": name, "arguments": arguments });
    let mut stdin = child.stdin.take().unwrap();
    for request in [
        json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": start }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params }),
    ] {
        writeln!(stdin, "{request}").unwrap();
    }
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .find(|answer| answer["id"] == 1)
        .unwrap()
}

#[test]
fn an_agent_gets_and_changes_files_of_the_project_only() {
    for (name, arguments) in [
        ("format", json!({ "changed": true })),
        ("lint", json!({ "changed": true, "fix": true })),
    ] {
        let dir = repo();
        let answer = call(dir.path(), name, &arguments);
        assert_only_inside(dir.path(), &format!("{name}: {answer}"));
    }
    let dir = repo();
    let answer = call(dir.path(), "lint", &json!({ "changed": true })).to_string();
    assert!(answer.contains("in.py"), "{answer}");
    assert!(!answer.contains("a.py"), "{answer}");
}
