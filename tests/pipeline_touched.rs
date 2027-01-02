#![cfg(unix)]

use std::path::Path;
use std::process::{Command, Stdio};

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(["-c", "user.email=dev@example.com", "-c", "user.name=Dev"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "git {args:?}: {said}");
}

fn rasp(dir: &Path, args: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .env("NO_COLOR", "1")
        .env("RASP_NO_DAEMON", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_STEP_SUMMARY")
        .env_remove("RASP_CACHE_DIR")
        .output()
        .unwrap();
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    (out.status.code(), text(&out.stdout) + &text(&out.stderr))
}

fn write(dir: &Path, path: &str, content: &str) {
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn commit(dir: &Path) {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", "next"]);
}

fn workspace(config: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q", "-b", "main"]);
    write(
        root,
        "package.json",
        r#"{"name": "top", "workspaces": ["packages/*"]}"#,
    );
    for name in ["app", "other", "third"] {
        let manifest = format!(r#"{{"name": "{name}"}}"#);
        write(root, &format!("packages/{name}/package.json"), &manifest);
    }
    write(root, ".gitignore", ".rasp\n");
    write(root, "packages/other/v", "1\n");
    write(root, "packages/other/notes", "1\n");
    write(root, "shared/v", "1\n");
    write(root, "rasp.toml", config);
    commit(root);
    dir
}

const READS: &str = "[tasks.test]\nrun = \"test $(cat ../other/v) = 1 && test $(cat ../../shared/v) = 1\"\nworkspaces = true\ninputs = [\"**\", \"../other/**\", \"!../other/notes\", \"../../shared/**\"]\n\n[pipelines.ci]\ntasks = [\"test\"]\n";

#[test]
fn a_push_runs_the_tasks_whose_inputs_name_a_changed_file_of_another_package() {
    let config = READS.replace("workspaces = true", "workspaces = [\"app\"]");
    let dir = workspace(&config);
    let root = dir.path();
    let remote = tempfile::tempdir().unwrap();
    git(remote.path(), &["init", "-q", "--bare"]);
    let url = remote.path().to_string_lossy().into_owned();
    git(root, &["remote", "add", "origin", &url]);
    git(root, &["push", "-q", "-u", "origin", "main"]);
    write(root, "packages/other/v", "2\n");
    commit(root);
    let (code, said) = rasp(root, &["ci", "--push"]);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("test#app"), "{said}");
}

#[test]
fn affected_runs_the_tasks_whose_inputs_name_a_changed_file() {
    for (file, runs) in [
        ("packages/other/v", true),
        ("shared/v", true),
        ("packages/other/notes", false),
        ("README.txt", false),
    ] {
        let dir = workspace(READS);
        let root = dir.path();
        write(root, file, "2\n");
        let (code, said) = rasp(root, &["run", "test", "--affected"]);
        assert_eq!(said.contains("test#app"), runs, "{file}: {said}");
        assert_eq!(said.contains("test#third"), runs, "{file}: {said}");
        assert_eq!(code, Some(i32::from(runs)), "{file}: {said}");
    }
}

#[test]
fn affected_sees_that_a_named_file_is_gone() {
    for gone in ["shared/v", "packages/other/v"] {
        let dir = workspace(READS);
        let root = dir.path();
        std::fs::remove_file(root.join(gone)).unwrap();
        let (code, said) = rasp(root, &["run", "test", "--affected"]);
        assert_eq!(code, Some(1), "{gone}: {said}");
        assert!(said.contains("test#app"), "{gone}: {said}");
    }
}

#[test]
fn affected_follows_a_task_that_reads_a_changed_file() {
    let dir = workspace(
        "[tasks.make]\nrun = \"echo made\"\ninputs = [\"shared/**\"]\n\n[tasks.test]\nrun = \"echo tested\"\ndeps = [\"make\"]\nworkspaces = [\"app\"]\n\n[tasks.lone]\nrun = \"echo lone\"\nworkspaces = [\"app\"]\n\n[pipelines.both]\ntasks = [\"test\", \"lone\"]\n",
    );
    let root = dir.path();
    write(root, "shared/v", "2\n");
    let (code, said) = rasp(root, &["run", "both", "--affected"]);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("test#app"), "{said}");
    assert!(!said.contains("lone#app"), "{said}");
}
