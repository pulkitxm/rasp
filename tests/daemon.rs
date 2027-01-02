#![cfg(unix)]

#[path = "support/running.rs"]
mod running;

use std::io::{BufRead as _, BufReader, Write as _};
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use regex::Regex;
use serde_json::{Value, json};

const DASH: &str = "\u{2014}";

struct Project {
    dir: tempfile::TempDir,
    home: tempfile::TempDir,
    cwd: PathBuf,
}

struct Run {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

impl PartialEq for Run {
    fn eq(&self, other: &Self) -> bool {
        self.code == other.code && self.stdout == other.stdout && self.stderr == other.stderr
    }
}

impl std::fmt::Debug for Run {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "exit {:?}\n{}\n--\n{}",
            self.code, self.stdout, self.stderr
        )
    }
}

fn plain(text: &[u8]) -> String {
    let text = String::from_utf8_lossy(text);
    let times = Regex::new(r#"("durationMs": )[0-9.e-]+|(\bin |, )[0-9.]+(µs|ms|s)\b"#).unwrap();
    times.replace_all(&text, "${1}${2}TIME").into_owned()
}

impl Project {
    fn new() -> Self {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let home = tempfile::tempdir_in("/tmp").unwrap();
        let cwd = dir.path().canonicalize().unwrap();
        let project = Self { dir, home, cwd };
        assert!(project.git(&["init", "-q", "-b", "main"]));
        project.write("rasp.toml", "[rules]\ntrailing-whitespace = \"warn\"\n");
        project.write("src/one.ts", "export const one = 1;\n");
        project.write("src/two.py", "two = 2  \n");
        project
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.path(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn git(&self, args: &[&str]) -> bool {
        Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args([
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .current_dir(self.dir.path())
            .output()
            .unwrap()
            .status
            .success()
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        _ = command
            .args(args)
            .current_dir(&self.cwd)
            .env("HOME", self.home.path())
            .env("XDG_CACHE_HOME", self.home.path())
            .env("TMPDIR", self.home.path())
            .env("RASP_DAEMON_AFTER_MS", "0")
            .env("RASP_DAEMON_WAIT_MS", "20000")
            .env_remove("RASP_NO_DAEMON")
            .env_remove("RASP_NO_CACHE")
            .env_remove("RASP_CACHE_DIR")
            .env_remove("GITHUB_ACTIONS");
        command
    }

    fn warm(&self, args: &[&str]) -> Run {
        finish(&self.command(args).output().unwrap())
    }

    fn cold(&self, args: &[&str]) -> Run {
        let output = self
            .command(args)
            .env("RASP_NO_DAEMON", "1")
            .env("RASP_NO_CACHE", "1")
            .output();
        finish(&output.unwrap())
    }

    fn status(&self) -> Value {
        let run = self.warm(&["daemon", "status", "--json"]);
        let mut value: Value = serde_json::from_str(&run.stdout).unwrap();
        value["daemon"].take()
    }

    fn served(&self) -> u64 {
        self.status()["served"].as_u64().unwrap_or(0)
    }

    fn wait_for(&self, what: &str, ready: impl Fn(&Value) -> bool) {
        let begun = Instant::now();
        while !ready(&self.status()) {
            assert!(
                begun.elapsed() < Duration::from_secs(30),
                "{what}: {}",
                self.status()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn warmed(args: &[&str]) -> Self {
        let project = Self::new();
        project.warm_up(args);
        project
    }

    fn warm_up(&self, args: &[&str]) {
        self.wait_for("no answer was kept", |_| {
            let before = self.served();
            drop(self.warm(args));
            self.served() > before
        });
    }

    fn assert_served(&self, args: &[&str], what: &str) -> Run {
        let before = self.served();
        let warm = self.warm(args);
        assert_eq!(warm, self.cold(args), "{what}");
        assert_eq!(self.served(), before + 1, "{what}: not served from memory");
        warm
    }

    fn assert_right(&self, args: &[&str], what: &str) -> Run {
        let warm = self.warm(args);
        assert_eq!(warm, self.cold(args), "{what}");
        warm
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        drop(self.command(&["daemon", "stop"]).output());
    }
}

fn finish(output: &Output) -> Run {
    Run {
        code: output.status.code(),
        stdout: plain(&output.stdout),
        stderr: plain(&output.stderr),
    }
}

fn settle() {
    std::thread::sleep(Duration::from_millis(2200));
}

#[test]
fn the_first_run_starts_it_and_later_runs_are_served_the_same_bytes() {
    let project = Project::warmed(&["check"]);
    for args in [
        &["check"][..],
        &[],
        &["check", "--format", "json"],
        &["--format", "compact"],
        &["check", "--format", "sarif"],
        &["check", "--format", "github"],
        &["check", "-q"],
        &["check", "--deny-warnings"],
    ] {
        let run = project.assert_served(args, "an unchanged project");
        assert!(run.stderr.is_empty(), "{run:?}");
    }
    assert_eq!(project.warm(&["check", "--deny-warnings"]).code, Some(1));
}

#[test]
fn a_saved_file_is_checked_again_at_once() {
    let project = Project::warmed(&["check"]);
    settle();
    for text in [
        format!("export const one = 1; // a {DASH} b\n"),
        "export const one = 1;\r\n".to_owned(),
        "\u{feff}export const one = '日本語 🎉';".to_owned(),
        String::new(),
        "x".repeat(3 << 20),
        "\0binary".to_owned(),
        "export const one = 2;  \n".to_owned(),
    ] {
        project.write("src/one.ts", &text);
        drop(project.assert_served(&["check"], &format!("{text:.40}")));
    }
}

#[test]
fn a_list_or_a_signature_of_other_files_is_followed() {
    let digest = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
    let args = &["check", "--format", "json"];
    let project = Project::new();
    project.write(".gitignore", "dist/\n");
    project.write("SHA256SUMS", &format!("{digest}  other.py\n"));
    project.write("dist/SHA256SUMS", &format!("{digest}  other.py\n"));
    project.warm_up(args);
    settle();
    let is_kept = |run: &Run| run.stdout.contains("not fixed");
    assert!(!is_kept(
        &project.assert_served(args, "an unchanged project")
    ));
    let steps = [
        ("SHA256SUMS", format!("{digest}  src/two.py\n"), true),
        ("SHA256SUMS", format!("{digest}  other.py\n"), false),
        (
            "dist/SHA256SUMS",
            format!("{digest}  ../src/two.py\n"),
            true,
        ),
        ("dist/SHA256SUMS", format!("{digest}  other.py\n"), false),
        (
            "dist/new.sha256",
            format!("{digest}  ../src/two.py\n"),
            true,
        ),
        ("dist/new.sha256", String::new(), false),
        (
            "src/two.py.asc",
            "-----BEGIN PGP SIGNATURE-----\n".to_owned(),
            true,
        ),
        (
            "src/two.py.asc",
            "-----BEGIN PGP PUBLIC KEY\n".to_owned(),
            false,
        ),
    ];
    for (name, text, wanted) in steps {
        project.write(name, &text);
        let what = format!("{name}: {text}");
        let run = project.assert_right(args, &what);
        assert_eq!(is_kept(&run), wanted, "{what} {run:?}");
        project.warm_up(args);
        settle();
        drop(project.assert_served(args, &what));
    }
}

#[test]
fn an_edit_that_keeps_size_and_modification_time_is_seen() {
    let project = Project::warmed(&["check"]);
    let path = project.path("src/one.ts");
    for round in 0..6 {
        let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
        let end = if round % 2 == 0 { "  \n" } else { ";;\n" };
        std::fs::write(&path, format!("export const one = {round}{end}")).unwrap();
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(modified)
            .unwrap();
        drop(project.assert_right(&["check"], &format!("round {round}")));
    }
    assert!(project.served() >= 6, "{}", project.status());
}

#[test]
fn an_atomic_save_that_replaces_the_file_is_served() {
    let project = Project::warmed(&["check"]);
    settle();
    project.write(
        "src/.one.ts.tmp",
        &format!("export const one = '{DASH}';\n"),
    );
    std::fs::rename(project.path("src/.one.ts.tmp"), project.path("src/one.ts")).unwrap();
    let run = project.assert_served(&["check"], "atomic save");
    assert!(run.stdout.contains("no-em-dash"), "{run:?}");
}

#[test]
fn added_removed_and_ignored_files_change_the_answer() {
    let project = Project::warmed(&["check"]);
    let steps: [(&str, &dyn Fn()); 10] = [
        ("add", &|| project.write("src/three.ts", "three  \n")),
        ("ignore", &|| project.write(".gitignore", "three.ts\n")),
        ("raspignore", &|| project.write(".raspignore", "two.py\n")),
        ("whitelist", &|| project.write(".ignore", "!three.ts\n")),
        ("no whitelist", &|| {
            std::fs::remove_file(project.path(".ignore")).unwrap();
        }),
        ("nested ignore", &|| {
            project.write("src/.gitignore", "*.ts\n");
        }),
        ("exclude", &|| {
            project.write(".git/info/exclude", "rasp.toml\n");
        }),
        ("virtualenv", &|| {
            project.write("src/pyvenv.cfg", "home = x\n");
            project.write("src/bin/python", "");
        }),
        ("remove", &|| {
            std::fs::remove_file(project.path("src/two.py")).unwrap();
        }),
        ("folder", &|| {
            std::fs::rename(project.path("src"), project.path("lib")).unwrap();
        }),
    ];
    for (what, step) in steps {
        step();
        drop(project.assert_right(&["check"], what));
        project.warm_up(&["check"]);
        drop(project.assert_served(&["check"], what));
    }
}

#[test]
fn folders_that_an_ignore_file_brings_back_are_watched_too() {
    let project = Project::new();
    project.write(".gitignore", "target/\nenv/\n");
    project.write(".ignore", "!target/\n!env/\n");
    project.write("target/x.ts", &format!("{DASH}\n"));
    project.write("env/y.ts", &format!("{DASH}\n"));
    project.write("env/pyvenv.cfg", "");
    project.write("env/bin/python", "");
    project.warm_up(&["check"]);
    let quiet = project.assert_served(&["check"], "pruned");
    assert!(!quiet.stdout.contains("no-em-dash"), "{quiet:?}");
    assert!(project.git(&["add", "-f", "target/x.ts"]));
    let run = project.assert_right(&["check"], "tracked");
    assert!(run.stdout.contains("target/x.ts"), "{run:?}");
    project.warm_up(&["check"]);
    std::fs::remove_file(project.path("env/pyvenv.cfg")).unwrap();
    let run = project.assert_right(&["check"], "no virtualenv");
    assert!(run.stdout.contains("env/y.ts"), "{run:?}");
}

#[test]
fn a_key_that_git_tracks_behind_an_ignore_file_is_followed() {
    let project = Project::new();
    let body = "QWERTYUIOPASDFGHJKLZXCVBNM".repeat(3);
    let key = format!("-----BEGIN PRIVATE KEY-----\n{body}\n-----END PRIVATE KEY-----\n");
    project.write(".gitignore", "*.pem\nprivate/\n");
    project.write("a.pem", &key);
    project.write("private/b.txt", &key);
    project.warm_up(&["check"]);
    let quiet = project.assert_served(&["check"], "ignored");
    assert!(!quiet.stdout.contains("secrets"), "{quiet:?}");
    for name in ["a.pem", "private/b.txt"] {
        assert!(project.git(&["add", "-f", name]));
        let run = project.assert_served(&["check"], name);
        assert!(run.stdout.contains(name), "{run:?}");
    }
    project.write("dist/c.js", &key);
    assert!(project.git(&["add", "-f", "dist/c.js"]));
    let run = project.assert_right(&["check"], "a committed bundle");
    assert!(run.stdout.contains("dist/c.js"), "{run:?}");
    project.write("a.pem", "gone\n");
    let run = project.assert_right(&["check"], "the key is gone");
    assert!(!run.stdout.contains("a.pem"), "{run:?}");
    assert!(project.git(&["rm", "-q", "--cached", "private/b.txt"]));
    let run = project.assert_right(&["check"], "no longer tracked");
    assert!(!run.stdout.contains("private/b.txt"), "{run:?}");
    assert!(project.git(&["rm", "-q", "--cached", "dist/c.js"]));
    let run = project.assert_right(&["check"], "nothing tracked is left");
    assert!(!run.stdout.contains("secrets"), "{run:?}");
}

#[test]
fn what_decides_about_a_folder_is_followed() {
    let project = Project::new();
    for folder in ["build", "vendor/acme", "pkg/dist", "env/bin"] {
        project.write(&format!("{folder}/x.ts"), &format!("{DASH}\n"));
    }
    project.write("vendor/acme/A.java", "class A {}\n");
    project.write("env/pyvenv.cfg", "");
    assert!(project.git(&["add", "-A"]));
    let steps: [(&str, &str, bool, &dyn Fn()); 8] = [
        ("build/x.ts", "a tracked build folder", true, &|| {}),
        ("build/x.ts", "a manifest that ships it", false, &|| {
            project.write("package.json", "{ \"main\": \"build/x.js\" }\n");
        }),
        ("build/x.ts", "a manifest that does not", true, &|| {
            project.write("package.json", "{ \"main\": \"other/x.js\" }\n");
        }),
        ("build/x.ts", "no longer tracked", false, &|| {
            assert!(project.git(&["rm", "-rq", "--cached", "build"]));
        }),
        ("vendor/acme/x.ts", "a Java package", true, &|| {
            project.write("vendor/acme/A.java", "package vendor.acme;\n");
        }),
        ("vendor/acme/x.ts", "another Java package", false, &|| {
            project.write("vendor/acme/A.java", "package org.acme;\n");
        }),
        ("pkg/dist/x.ts", "a Python package", true, &|| {
            project.write("pkg/dist/__init__.py", "");
        }),
        ("env/bin/x.ts", "a virtual environment", false, &|| {
            project.write("env/bin/python", "");
        }),
    ];
    for (file, what, is_checked, step) in steps {
        project.warm_up(&["check"]);
        step();
        let run = project.assert_right(&["check"], what);
        assert_eq!(run.stdout.contains(file), is_checked, "{what}: {run:?}");
        project.warm_up(&["check"]);
        drop(project.assert_served(&["check"], what));
    }
}

#[test]
fn what_dead_daemons_left_is_cleaned_up() {
    let project = Project::warmed(&["check"]);
    let dir = project.home.path().join("rasp/daemon");
    for name in ["old.sock", "old.lock"] {
        std::fs::write(dir.join(name), "").unwrap();
    }
    drop(project.warm(&["daemon", "stop"]));
    project.warm_up(&["check"]);
    let left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().collect();
    assert_eq!(left.len(), 2, "{left:?}");
    assert!(!dir.join("old.lock").exists());
}

#[test]
fn a_config_change_never_gets_the_answer_of_the_old_config() {
    let project = Project::warmed(&["check"]);
    project.write("rasp.toml", "[rules]\ntrailing-whitespace = \"error\"\n");
    assert_eq!(project.assert_right(&["check"], "level").code, Some(1));
    project.write("rasp.toml", "[files]\nexclude = [\"src/two.py\"]\n");
    drop(project.assert_right(&["check"], "exclude"));
    project.write("src/rasp.toml", "preset = \"strict\"\n");
    drop(project.assert_right(&["check"], "nested"));
    project.write("rasp.toml", "nope = 1\n");
    assert_eq!(project.assert_right(&["check"], "broken").code, Some(2));
    project.write("rasp.toml", "[daemon]\nenabled = false\n");
    let before = project.status();
    drop(project.assert_right(&["check"], "turned off"));
    assert_eq!(project.status()["served"], before["served"]);
    assert_eq!(project.status()["missed"], before["missed"]);
}

#[test]
fn a_config_named_on_the_command_line_runs_in_full_and_costs_no_other_answer() {
    let project = Project::warmed(&["check"]);
    project.write("other.toml", "[rules]\ntrailing-whitespace = \"error\"\n");
    project.warm_up(&["check"]);
    let args = &["check", "--config", "other.toml"][..];
    for _ in 0..3 {
        let run = project.assert_right(args, "other config");
        assert_eq!(run.code, Some(1), "{run:?}");
        project.wait_for("no reason", |status| status["refused"].is_string());
        drop(project.assert_served(&["check"], "own config"));
    }
}

#[test]
fn a_long_running_mcp_server_is_served_too() {
    let project = Project::new();
    let mut server = project
        .command(&["mcp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = server.stdin.take().unwrap();
    let mut lines = BufReader::new(server.stdout.take().unwrap()).lines();
    let mut ask = |id: u32, method: &str, params: Value| {
        let request = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        writeln!(stdin, "{request}").unwrap();
        lines.next().unwrap().unwrap()
    };
    let hello = json!({
        "protocolVersion": "2025-06-18",
        "capabilities": {},
        "clientInfo": {"name": "test", "version": "1"},
    });
    drop(ask(1, "initialize", hello));
    let begun = Instant::now();
    while project.served() == 0 {
        let answer = ask(2, "tools/call", json!({"name": "check", "arguments": {}}));
        assert!(answer.contains("trailing-whitespace"), "{answer}");
        assert!(begun.elapsed() < Duration::from_secs(30), "{answer}");
    }
    drop(ask);
    drop(stdin);
    assert!(server.wait().unwrap().success());
}

#[test]
fn a_selection_or_a_path_runs_without_the_daemon() {
    let project = Project::warmed(&["check"]);
    _ = project.git(&["add", "."]);
    _ = project.git(&["commit", "-qm", "one"]);
    project.write("src/one.ts", &format!("// {DASH}\n"));
    _ = project.git(&["add", "."]);
    project.write("src/two.py", "two = 3  \n");
    let before = project.status();
    for args in [
        &["check", "--staged"][..],
        &["check", "--changed"],
        &["check", "src"],
    ] {
        let run = project.assert_right(args, "a selection");
        assert!(run.stdout.contains("src/one.ts"), "{run:?}");
    }
    for count in ["served", "missed"] {
        assert_eq!(project.status()[count], before[count], "{count}");
    }
}

#[test]
fn paths_with_spaces_symlinks_and_nested_folders_are_right() {
    let mut project = Project::new();
    project.write("a folder/deep er/ünï.ts", "x  \n");
    project.write("other/file.ts", "y  \n");
    std::os::unix::fs::symlink(project.path("other"), project.path("a folder/link")).unwrap();
    std::os::unix::fs::symlink(project.path("other/file.ts"), project.path("alias.ts")).unwrap();
    project.warm_up(&["check"]);
    drop(project.assert_served(&["check"], "first"));
    project.write("a folder/deep er/ünï.ts", &format!("{DASH}\n"));
    drop(project.assert_served(&["check"], "saved"));
    project.write("other/file.ts", &format!("{DASH}{DASH}\n"));
    drop(project.assert_served(&["check"], "saved behind a link"));
    project.cwd = project.path("a folder").canonicalize().unwrap();
    project.warm_up(&["check"]);
    let run = project.assert_served(&["check"], "from a folder");
    assert!(run.stdout.contains("no-em-dash"), "{run:?}");
}

#[test]
fn a_rule_that_reads_licences_of_packages_is_not_answered_from_memory() {
    let project = Project::new();
    let installed = |license: &str| {
        let text = format!("{{ \"name\": \"cups\", \"license\": \"{license}\" }}\n");
        project.write("node_modules/cups/package.json", &text);
    };
    project.write(
        "rasp.toml",
        "preset = \"none\"\n\n[rules]\njson-untrusted-licenses = \"error\"\n",
    );
    project.write(".gitignore", "node_modules\n");
    project.write(
        "package.json",
        "{ \"dependencies\": { \"cups\": \"1.0.0\" } }\n",
    );
    installed("MIT");
    project.wait_for("the daemon does not say why", |status| {
        drop(project.warm(&["check"]));
        status.to_string().contains("a rule reads files")
    });
    installed("Nobody-1.0");
    let run = project.assert_right(&["check"], "another licence");
    assert!(run.stdout.contains("json-untrusted-licenses"), "{run:?}");
}

#[test]
fn a_linked_manifest_that_loses_its_target_is_seen() {
    let project = Project::new();
    let target = project.home.path().join("manifest.json");
    std::fs::write(&target, "{}\n").unwrap();
    std::os::unix::fs::symlink(&target, project.path("package.json")).unwrap();
    project.write("yarn.lock", "");
    project.write("package-lock.json", "{}\n");
    project.warm_up(&["check"]);
    let run = project.assert_served(&["check", "--format", "compact"], "linked");
    assert!(run.stdout.contains("package.json:1"), "{run:?}");
    std::fs::remove_file(&target).unwrap();
    let run = project.assert_right(&["check", "--format", "compact"], "dangling");
    assert!(!run.stdout.contains("package.json:1"), "{run:?}");
}

#[test]
fn an_unreadable_file_is_reported_as_in_a_cold_run() {
    let project = Project::warmed(&["check"]);
    let path = project.path("src/one.ts");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
    drop(project.assert_right(&["check"], "unreadable"));
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o444)).unwrap();
    drop(project.assert_right(&["check"], "read-only"));
}

#[test]
fn what_was_not_checked_is_named_as_in_a_cold_run() {
    let project = Project::new();
    project.write("vendor/lib.ts", "export const lib = 1;\n");
    project.write("data.bin", "\u{0}\u{1}");
    project.write("notes.txt", "notes\n");
    let all: &[&[&str]] = &[
        &["check"],
        &["check", "--strict"],
        &["check", "--format", "json"],
        &["check", "."],
    ];
    project.warm_up(&["check"]);
    for args in all {
        let run = project.assert_served(args, "left out and skipped");
        assert!(run.stdout.contains("vendor"), "{run:?}");
        assert!(run.stdout.contains("binary"), "{run:?}");
    }
    project.write("notes.txt", "a\u{0}b\n");
    project.write("data.bin", "text\n");
    for args in all {
        drop(project.assert_served(args, "text and binary files swapped"));
    }
    project.write("rasp.toml", "[files]\nexclude = [\"**\"]\n");
    project.warm_up(&["check"]);
    for args in all {
        drop(project.assert_right(args, "everything is excluded"));
    }
}

#[test]
fn a_project_moved_away_and_replaced_is_not_answered_for_the_old_one() {
    let project = Project::warmed(&["check"]);
    let apart = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let moved = apart.path().join("moved");
    std::fs::create_dir_all(&moved).unwrap();
    for name in ["src", "rasp.toml", ".git"] {
        std::fs::rename(project.path(name), moved.join(name)).unwrap();
    }
    project.write("rasp.toml", "");
    project.write("src/one.ts", &format!("{DASH}\n"));
    _ = project.git(&["init", "-q"]);
    let run = project.assert_right(&["check"], "replaced");
    assert!(run.stdout.contains("no-em-dash"), "{run:?}");
}

#[test]
fn projects_are_kept_apart() {
    let (one, two) = (Project::warmed(&["check"]), Project::warmed(&["check"]));
    two.write("src/one.ts", &format!("{DASH}\n"));
    assert!(two.warm(&["check"]).stdout.contains("no-em-dash"));
    assert!(!one.warm(&["check"]).stdout.contains("no-em-dash"));
    assert_ne!(one.status()["pid"], two.status()["pid"]);
}

#[test]
fn a_shared_or_foreign_socket_folder_is_not_used() {
    let project = Project::new();
    let dir = project.home.path().join("rasp/daemon");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o777)).unwrap();
    project.warm_up(&["check"]);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    let own = std::fs::read_dir(project.home.path())
        .unwrap()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("rasp-"))
        .count();
    assert_eq!(own, 1);
}

#[cfg(target_os = "linux")]
#[test]
fn a_sandboxed_run_neither_asks_nor_starts_a_daemon() {
    let project = Project::warmed(&["check"]);
    let served = project.status()["served"].clone();
    let sandboxed = |project: &Project| {
        std::thread::scope(|scope| {
            let run = scope.spawn(|| {
                nix::sys::prctl::set_no_new_privs().unwrap();
                project.warm(&["check"])
            });
            run.join().unwrap()
        })
    };
    drop(sandboxed(&project));
    assert_eq!(project.status()["served"], served);
    drop(project.warm(&["daemon", "stop"]));
    drop(sandboxed(&project));
    let left = std::fs::read_dir(project.home.path().join("rasp/daemon")).unwrap();
    assert_eq!(left.count(), 0);
}

#[cfg(target_os = "linux")]
#[test]
fn the_daemon_keeps_little_of_the_first_environment() {
    let project = Project::new();
    drop(
        project
            .command(&["check"])
            .env("SECRET_OF_THE_SHELL", "x")
            .output(),
    );
    project.warm_up(&["check"]);
    let pid = project.status()["pid"].to_string();
    let env = std::fs::read(format!("/proc/{pid}/environ")).unwrap();
    let env = String::from_utf8_lossy(&env);
    assert!(env.contains("XDG_CACHE_HOME="), "{env}");
    assert!(!env.contains("SECRET_OF_THE_SHELL"), "{env}");
}

#[test]
fn stop_ends_it_and_the_next_run_starts_another() {
    let project = Project::warmed(&["check"]);
    let first = project.status()["pid"].clone();
    let stopped = project.warm(&["daemon", "stop"]);
    assert_eq!(
        stopped.stdout,
        "stopped the daemon of this project\nAsked the daemon in TIME\n"
    );
    assert_eq!(
        project.warm(&["daemon", "status"]).stdout,
        "not running\nAsked the daemon in TIME\n"
    );
    assert_eq!(project.warm(&["daemon", "status"]).code, Some(1));
    assert_eq!(
        project.warm(&["daemon", "stop"]).stdout,
        "no daemon was running for this project\nAsked the daemon in TIME\n"
    );
    project.warm_up(&["check"]);
    assert_ne!(project.status()["pid"], first);
}

#[test]
fn stop_says_when_a_daemon_does_not_react() {
    let project = Project::warmed(&["check"]);
    let pid = i32::try_from(project.status()["pid"].as_i64().unwrap()).unwrap();
    let pid = nix::unistd::Pid::from_raw(pid);
    let signal = |signal| nix::sys::signal::kill(pid, signal).unwrap();
    signal(nix::sys::signal::Signal::SIGSTOP);
    let stopped = project.warm(&["daemon", "stop"]);
    signal(nix::sys::signal::Signal::SIGCONT);
    assert_eq!(stopped.code, Some(1), "{stopped:?}");
    assert!(stopped.stdout.contains("stops soon"), "{stopped:?}");
}

fn frozen_run_of(daemon: &str) -> Option<nix::unistd::Pid> {
    use nix::sys::signal::{Signal, kill};

    let begun = Instant::now();
    while begun.elapsed() < Duration::from_secs(20) {
        let children = Command::new("pgrep").args(["-P", daemon]).output().unwrap();
        let children = String::from_utf8(children.stdout).unwrap();
        let child = children.lines().next().and_then(|id| id.parse().ok());
        if let Some(child) = child.map(nix::unistd::Pid::from_raw)
            && kill(child, Signal::SIGSTOP).is_ok()
        {
            return Some(child);
        }
    }
    None
}

#[test]
fn stop_does_not_wait_for_a_run_in_the_background() {
    let project = Project::new();
    let write = |text: &str| {
        for name in 0..40 {
            let line = format!("export const a = \"{text}\";\n");
            project.write(&format!("big{name}.ts"), &line.repeat(45_000));
        }
    };
    let mut answers = Vec::new();
    let is_stopped = (0..4).any(|round| {
        write(&format!("before {round}"));
        project.warm_up(&["check"]);
        let daemon = project.status()["pid"].to_string();
        write(&format!("after {round}"));
        let Some(run) = frozen_run_of(&daemon) else {
            answers.push("no run in the background".to_owned());
            return false;
        };
        let stopped = project.warm(&["daemon", "stop"]).stdout;
        _ = nix::sys::signal::kill(run, nix::sys::signal::Signal::SIGCONT);
        let is_stopped =
            stopped == "stopped the daemon of this project\nAsked the daemon in TIME\n";
        answers.push(stopped);
        is_stopped && project.status().is_null()
    });
    assert!(is_stopped, "{answers:?}");
}

#[cfg(target_os = "linux")]
#[test]
fn a_daemon_started_by_a_task_outlives_it() {
    let project = Project::new();
    project.write(
        "rasp.toml",
        "[tasks.look]\nstep = \"check\"\ninputs = [\"**\"]\n",
    );
    let run = project.warm(&["run", "look", "--no-cache"]);
    assert_eq!(run.code, Some(0), "{run:?}");
    project.wait_for("it did not start", |status| status["answers"] == 1);
    std::thread::sleep(Duration::from_millis(300));
    assert!(!project.status().is_null());
}

#[test]
fn it_never_starts_when_turned_off_or_in_ci() {
    let project = Project::new();
    for (name, value) in [("RASP_NO_DAEMON", "1"), ("RASP_NO_CACHE", "1")] {
        drop(project.command(&["check"]).env(name, value).output());
        assert!(project.status().is_null(), "{name}");
    }
    let output = project
        .command(&["check"])
        .env("CI", "true")
        .env_remove("RASP_DAEMON_AFTER_MS")
        .output();
    drop(output);
    assert!(project.status().is_null(), "CI");
    project.write("rasp.toml", "[daemon]\nenabled = false\n");
    drop(project.warm(&["check"]));
    assert!(project.status().is_null(), "config");
}

#[test]
fn it_stops_after_it_was_idle() {
    let project = Project::new();
    drop(
        project
            .command(&["check"])
            .env("RASP_DAEMON_IDLE_SECS", "5")
            .output(),
    );
    project.wait_for("it did not start", |status| !status.is_null());
    project.wait_for("it did not stop", Value::is_null);
}

#[test]
fn a_dead_or_silent_daemon_only_costs_the_wait() {
    let project = Project::warmed(&["check"]);
    let pid = project.status()["pid"].to_string();
    let signal = |name: &str| {
        let sent = Command::new("kill").args([name, &pid]).status().unwrap();
        assert!(sent.success(), "{name}");
    };
    signal("-STOP");
    let run = finish(
        &project
            .command(&["check"])
            .env("RASP_DAEMON_WAIT_MS", "100")
            .output()
            .unwrap(),
    );
    assert_eq!(run, project.cold(&["check"]), "stopped");
    signal("-KILL");
    drop(project.assert_right(&["check"], "killed"));
    project.warm_up(&["check"]);
    drop(project.assert_served(&["check"], "started again"));
}

#[cfg(target_os = "linux")]
#[test]
fn a_refused_thread_is_named_by_a_daemon_and_by_what_asks_it() {
    let project = Project::new();
    let without_threads = |args: &[&str]| {
        let mut command = project.command(args);
        finish(
            &command
                .env("RUST_MIN_STACK", "281474976710656")
                .output()
                .unwrap(),
        )
    };
    let serve = without_threads(&["daemon", "serve"]);
    assert_eq!(serve.code, Some(2), "{serve:?}");
    assert!(
        serve
            .stderr
            .starts_with("rasp: cannot start the thread that answers: "),
        "{serve:?}"
    );
    assert_eq!(project.status(), Value::Null);
    let left = std::fs::read_dir(project.home.path().join("rasp/daemon")).unwrap();
    assert_eq!(left.count(), 0);
    settle();
    project.warm_up(&["check"]);
    drop(project.assert_served(&["check"], "nothing changed"));
    assert_eq!(without_threads(&["check"]), project.cold(&["check"]));
    project.write("src/one.ts", "export const one = 3;  \n");
    let changed = without_threads(&["check"]);
    assert_eq!(changed.code, Some(2), "{changed:?}");
    assert!(
        changed
            .stderr
            .starts_with("rasp: cannot start the threads that check files: "),
        "{changed:?}"
    );
    drop(project.assert_served(&["check"], "with threads"));
    let stopped = without_threads(&["daemon", "stop"]);
    assert_eq!(stopped.code, Some(0), "{stopped:?}");
}

#[test]
fn a_replaced_binary_gets_its_own_daemon_and_the_old_one_ends() {
    let project = Project::new();
    let exe = project.home.path().join("rasp-copy");
    let install = || {
        let copied = Command::new("cp")
            .args([Path::new(env!("CARGO_BIN_EXE_rasp")), &exe])
            .status();
        assert!(copied.unwrap().success());
    };
    let run = |args: &[&str]| {
        let mut command = Command::new(&exe);
        for (key, value) in project.command(args).get_envs() {
            _ = match value {
                Some(value) => command.env(key, value),
                None => command.env_remove(key),
            };
        }
        finish(
            &command
                .args(args)
                .current_dir(&project.cwd)
                .output()
                .unwrap(),
        )
    };
    let pid = || {
        let run = run(&["daemon", "status", "--json"]);
        serde_json::from_str::<Value>(&run.stdout).unwrap()["daemon"]["pid"].as_u64()
    };
    let started = || {
        drop(run(&["check"]));
        let begun = Instant::now();
        loop {
            if let Some(pid) = pid() {
                return pid;
            }
            assert!(begun.elapsed() < Duration::from_secs(30), "not started");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    install();
    let first = started();
    std::fs::remove_file(&exe).unwrap();
    install();
    assert_eq!(pid(), None, "the new binary must not use the old daemon");
    assert_eq!(run(&["check"]), project.cold(&["check"]));
    let second = started();
    assert_ne!(first, second);
    let begun = Instant::now();
    let alive = || running::runs(&first.to_string(), &["daemon serve"]);
    while alive() {
        assert!(
            begun.elapsed() < Duration::from_secs(30),
            "the old daemon stays"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    drop(run(&["daemon", "stop"]));
}

struct Random(u64);

impl Random {
    fn next(&mut self, below: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % below as u64).unwrap()
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.next(items.len())]
    }
}

const FOLDERS: &[&str] = &[
    "",
    "src/",
    "src/deep/",
    "a folder/",
    "out/",
    "src/target/",
    "vendor/",
    "vendor/acme/",
    "build/",
    "src/deep/build/",
    "a folder/dist/",
    "a folder/bin/",
    "packages/ünï/src/",
];
const NAMES: &[&str] = &[
    "a.ts",
    "b.py",
    "c.json",
    "d.toml",
    "e.md",
    "f",
    ".env",
    "g.png",
    "h.min.js",
    "package-lock.json",
    "yarn.lock",
    "pnpm-lock.yaml",
    "package.json",
    "pyvenv.cfg",
    "python",
    "__init__.py",
    "A.java",
];
const MANIFESTS: &[&str] = &[
    "{ \"main\": \"build/index.js\" }\n",
    "{ \"files\": [\"./build\"] }\n",
    "{ \"main\": \"index.js\" }\n",
    "{\n",
];
const SOURCES: &[&str] = &[
    "package vendor.acme;\n",
    "package vendor;\n",
    "package build;\n",
    "class A {}\n",
];
const RULES: &[&str] = &[
    "a.ts\n",
    "*.py\n",
    "!a.ts\n",
    "src/\n",
    "deep\n!deep/c.json\n",
    "",
    "/out\n",
    "*\n!*/\n!*.md\n",
];
const CONFIGS: &[&str] = &[
    "",
    "preset = \"strict\"\n",
    "[files]\nexclude = [\"src/deep\"]\n",
    "[files]\nvendored = true\n",
    "[rules]\nno-em-dash = \"warn\"\nmax-file-size = { level = \"error\", max_bytes = 60 }\n",
    "[[custom]]\nid = \"word\"\npattern = \"word\"\nmessage = \"no word\"\n",
    "root = true\n[rules]\ntrailing-whitespace = \"error\"\n",
    "broken = \n",
];

fn content(path: &Path, random: &mut Random) -> String {
    let known = match path.file_name().and_then(|name| name.to_str()) {
        Some("package.json") => MANIFESTS,
        Some("A.java") => SOURCES,
        _ => return text(random),
    };
    (*random.pick(known)).to_owned()
}

fn text(random: &mut Random) -> String {
    let lines = [
        "const a = 1;",
        "trailing  ",
        "word",
        "a \u{2014} b",
        "<<<<<<< HEAD",
        "console.log(1)",
        "{ \"a\": 1 }",
        "a = [",
        "“quoted”",
        "日本語 🎉",
        "\t",
        "zero\u{200b}width",
        "// rasp-ignore",
        "nul \u{0} byte",
    ];
    let mut text = String::new();
    if random.next(12) == 0 {
        text.push('\u{feff}');
    }
    let end = if random.next(6) == 0 { "\r\n" } else { "\n" };
    for _ in 0..random.next(6) {
        text.push_str(random.pick(&lines));
        text.push_str(end);
    }
    if random.next(5) == 0 {
        text.push_str("no newline");
    }
    text
}

fn files(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().filter_map(Result::ok) {
        if entry.file_name() == ".git" {
            continue;
        }
        if entry.file_type().unwrap().is_dir() {
            files(&entry.path(), found);
        } else {
            found.push(entry.path());
        }
    }
}

fn mutate(project: &Project, random: &mut Random) -> String {
    let mut present = Vec::new();
    files(project.dir.path(), &mut present);
    present.sort();
    let name = format!("{}{}", random.pick(FOLDERS), random.pick(NAMES));
    let some = present.get(random.next(present.len().max(1))).cloned();
    match (random.next(20), some) {
        (0..=8, Some(path)) => {
            let modified = path.metadata().ok().and_then(|meta| meta.modified().ok());
            drop(std::fs::write(&path, content(&path, random)));
            if random.next(3) == 0
                && let Some(modified) = modified
            {
                drop(
                    std::fs::File::options()
                        .write(true)
                        .open(&path)
                        .and_then(|file| file.set_modified(modified)),
                );
            }
            format!("edit {}", path.display())
        }
        (9 | 10, _) => {
            let path = project.path(&name);
            if std::fs::create_dir_all(path.parent().unwrap()).is_ok() {
                drop(std::fs::write(&path, content(&path, random)));
            }
            format!("create {name}")
        }
        (11, Some(path)) => {
            drop(std::fs::remove_file(&path));
            format!("delete {}", path.display())
        }
        (12, Some(path)) => {
            let to = project.path(&name);
            drop(std::fs::create_dir_all(to.parent().unwrap()));
            drop(std::fs::rename(&path, &to));
            format!("rename {} to {name}", path.display())
        }
        (13, _) => {
            let from = project.path(random.pick(FOLDERS));
            let to = project.path(random.pick(FOLDERS));
            drop(std::fs::rename(&from, &to));
            format!("move {} to {}", from.display(), to.display())
        }
        (14, _) => {
            let file = format!(
                "{}{}",
                random.pick(FOLDERS),
                random.pick(&[".gitignore", ".ignore", ".raspignore"])
            );
            let path = project.path(&file);
            if path.parent().unwrap().is_dir() {
                drop(std::fs::write(path, random.pick(RULES)));
            }
            format!("ignore file {file}")
        }
        (15, _) => {
            let nested = random.next(4) == 0 && project.path("src").is_dir();
            let file = if nested { "src/rasp.toml" } else { "rasp.toml" };
            drop(std::fs::write(project.path(file), random.pick(CONFIGS)));
            format!("config {file}")
        }
        (16, _) => {
            let link = project.path(&name);
            drop(std::fs::remove_file(&link));
            if link.parent().unwrap().is_dir() {
                let target = random.pick(&["rasp.toml", "../src", "missing"]);
                drop(std::os::unix::fs::symlink(target, link));
            }
            format!("link {name}")
        }
        (17, _) => {
            _ = project.git(&["add", "-A"]);
            _ = project.git(&["commit", "-qm", "step"]);
            "commit".to_owned()
        }
        _ => {
            let branch = random.pick(&["main", "one", "two"]);
            _ = project.git(&["add", "-A"]);
            _ = project.git(&["commit", "-qm", "step"]);
            if !project.git(&["checkout", "-qf", branch]) {
                _ = project.git(&["checkout", "-qb", branch]);
            }
            format!("switch to {branch}")
        }
    }
}

fn wander(seed: u64, steps: usize) -> (u64, u64) {
    let project = Project::new();
    let mut random = Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let commands: [&[&str]; 6] = [
        &["check"],
        &["check"],
        &["check", "--format", "json"],
        &["check", "--changed"],
        &["check", "--staged", "--format", "compact"],
        &["check", "src"],
    ];
    project.warm_up(&["check"]);
    let mut history = Vec::new();
    for step in 0..steps {
        for _ in 0..=random.next(5) {
            history.push(mutate(&project, &mut random));
        }
        if random.next(3) == 0 {
            std::thread::sleep(Duration::from_millis(random.next(700) as u64));
        }
        for _ in 0..=random.next(2) {
            let args = *random.pick(&commands);
            let (warm, cold) = (project.warm(args), project.cold(args));
            let recent = history.iter().rev().take(12).collect::<Vec<_>>();
            assert_eq!(
                warm, cold,
                "seed {seed} step {step} {args:?} after {recent:#?}"
            );
        }
    }
    let status = project.status();
    let count = |name: &str| status[name].as_u64().unwrap_or(0);
    (count("served"), count("missed"))
}

#[test]
fn every_answer_after_random_changes_is_the_answer_of_a_cold_run() {
    let number = |name: &str, default: u64| {
        std::env::var(name)
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(default)
    };
    let steps = usize::try_from(number("RASP_DAEMON_STEPS", 60)).unwrap();
    let first = number("RASP_DAEMON_SEED", 1);
    let walks: Vec<_> = (first..first + number("RASP_DAEMON_WALKS", 4))
        .map(|seed| std::thread::spawn(move || wander(seed, steps)))
        .collect();
    let (mut served, mut missed) = (0, 0);
    for walk in walks {
        let (hits, others) = walk.join().unwrap();
        served += hits;
        missed += others;
    }
    assert!(
        served * 20 > missed,
        "too few answers came from memory: {served} served, {missed} missed"
    );
}
