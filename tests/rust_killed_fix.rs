#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const MANIFEST: &str = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";

const FILES: [(&str, &str, &str); 3] = [
    (
        "src/lib.rs",
        "pub mod a;\r\npub mod b;\r\n\r\npub fn one() -> i32 {\r\n    return 1;\r\n}\r\n",
        "pub mod a;\r\npub mod b;\r\n\r\npub fn one() -> i32 {\r\n    1\r\n}\r\n",
    ),
    (
        "src/a.rs",
        "pub fn two() -> i32 {\n    return 2;\n}",
        "pub fn two() -> i32 {\n    2\n}",
    ),
    (
        "src/b.rs",
        "\u{feff}pub fn three() -> &'static str {\n    return \"\u{e9}\u{1f600}\";\n}\n",
        "\u{feff}pub fn three() -> &'static str {\n    \"\u{e9}\u{1f600}\"\n}\n",
    ),
];

struct Project {
    dir: tempfile::TempDir,
    root: PathBuf,
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

impl Project {
    fn new() -> Self {
        Self::of(&FILES.map(|(rel, before, _)| (rel, before)))
    }

    fn of(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap().join("my app");
        write(&root.join("Cargo.toml"), MANIFEST);
        for (rel, text) in files {
            write(&root.join(rel), text);
        }
        Self { dir, root }
    }

    fn cache(&self) -> PathBuf {
        self.dir.path().join("cache")
    }

    fn rasp(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        _ = command
            .arg("lint")
            .args(args)
            .current_dir(&self.root)
            .env("RASP_CACHE_DIR", self.cache())
            .env_remove("CARGO_TARGET_DIR")
            .env_remove("GITHUB_ACTIONS");
        command
    }

    fn run(&self, args: &[&str]) -> (Option<i32>, String) {
        said(&self.rasp(args).output().unwrap())
    }

    fn texts(&self) -> [String; 3] {
        FILES.map(|(rel, ..)| std::fs::read_to_string(self.root.join(rel)).unwrap())
    }

    fn journals(&self) -> usize {
        walk(self.dir.path())
    }

    fn cargo(&self, script: &str) -> PathBuf {
        let path = self.dir.path().join("cargo");
        write(&path, &format!("#!/bin/sh\n{script}\nexec cargo \"$@\"\n"));
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn kill_at_clippy_call(&self, call: usize) {
        let [parked, calls] = ["parked", "calls"].map(|name| self.dir.path().join(name));
        let cargo = self.cargo(&format!(
            "if [ \"$1\" = clippy ]; then\n  echo >> '{calls}'\n  if [ $(wc -l < '{calls}') -eq {call} ]; then\n    echo $$ > '{parked}'\n    exec sleep 60\n  fi\nfi",
            calls = calls.display(),
            parked = parked.display(),
        ));
        let mut rasp = self
            .rasp(&["--fix"])
            .env("RASP_CARGO", cargo)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let started = Instant::now();
        let pid = loop {
            if let Ok(text) = std::fs::read_to_string(&parked)
                && text.ends_with('\n')
            {
                break text.trim().to_owned();
            }
            assert!(rasp.try_wait().unwrap().is_none(), "ended before {call}");
            assert!(started.elapsed() < Duration::from_mins(2), "call {call}");
            std::thread::sleep(Duration::from_millis(5));
        };
        rasp.kill().unwrap();
        _ = rasp.wait().unwrap();
        _ = Command::new("kill").args(["-9", &pid]).status().unwrap();
    }
}

fn walk(folder: &Path) -> usize {
    std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap())
        .map(|entry| {
            if entry.file_type().unwrap().is_dir() {
                return walk(&entry.path());
            }
            let name = entry.file_name();
            usize::from(name.to_str().unwrap().starts_with(".rasp-unconfirmed-"))
        })
        .sum()
}

fn said(output: &Output) -> (Option<i32>, String) {
    let text = [&output.stdout, &output.stderr].map(|text| String::from_utf8_lossy(text));
    (output.status.code(), text.concat())
}

fn before() -> [String; 3] {
    FILES.map(|file| file.1.to_owned())
}

fn after() -> [String; 3] {
    FILES.map(|file| file.2.to_owned())
}

const NAMED: &str = "stopped before clippy confirmed its fix in this file";
const TAKEN_OUT: &str = "rasp took its fix out of ";

#[test]
fn a_fix_that_a_killed_run_left_unconfirmed_is_named_by_lint_and_taken_out_by_the_next_fix() {
    let project = Project::new();
    project.kill_at_clippy_call(2);
    assert_eq!(project.texts(), after());
    assert_eq!(project.journals(), 1);

    let (code, text) = project.run(&[]);
    assert_eq!(code, Some(2), "{text}");
    assert_eq!(text.matches(NAMED).count(), 3, "{text}");
    assert_eq!(project.texts(), after());
    assert_eq!(project.journals(), 1);

    let broken = project.cargo("[ \"$1\" = clippy ] && exit 1");
    let output = project.rasp(&["--fix"]).env("RASP_CARGO", broken).output();
    let (code, text) = said(&output.unwrap());
    assert_eq!(code, Some(2), "{text}");
    assert_eq!(text.matches(TAKEN_OUT).count(), 3, "{text}");
    assert_eq!(project.texts(), before());
    assert_eq!(project.journals(), 0);

    let (code, text) = project.run(&["--fix"]);
    assert_eq!(code, Some(0), "{text}");
    assert_eq!(project.texts(), after());
    assert!(!text.contains(TAKEN_OUT), "{text}");
    assert_eq!(project.journals(), 0);
}

#[test]
fn a_run_that_is_killed_before_or_after_the_check_of_a_fix_leaves_nothing_to_take_out() {
    for (call, kept) in [(1, before()), (3, after())] {
        let project = Project::new();
        project.kill_at_clippy_call(call);
        assert_eq!(project.texts(), kept, "call {call}");
        assert_eq!(project.journals(), 0, "call {call}");
        let (code, text) = project.run(&["--fix"]);
        assert_eq!(code, Some(0), "call {call}: {text}");
        assert!(!text.contains(TAKEN_OUT), "call {call}: {text}");
        assert_eq!(project.texts(), after(), "call {call}: {text}");
    }
}

#[test]
fn a_fix_that_breaks_the_tests_does_not_outlive_a_killed_run() {
    let lib = "use std::collections::HashMap;\n\npub fn one() -> i32 {\n    1\n}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n\n    #[test]\n    fn map() {\n        let map: HashMap<i32, i32> = HashMap::new();\n        assert_eq!(map.len(), 0);\n    }\n}\n";
    let project = Project::of(&[("src/lib.rs", lib)]);
    let path = project.root.join("src/lib.rs");
    project.kill_at_clippy_call(2);
    let left = std::fs::read_to_string(&path).unwrap();
    assert!(!left.contains("use std::collections::HashMap;"), "{left}");
    let (_, text) = project.run(&["--fix"]);
    assert!(text.contains(TAKEN_OUT), "{text}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), lib, "{text}");
    assert_eq!(project.journals(), 0);
}

#[test]
fn a_file_that_changed_or_moved_after_the_kill_is_left_alone_and_named_once() {
    let project = Project::new();
    project.kill_at_clippy_call(2);
    let [lib, a, b] = FILES.map(|(rel, ..)| project.root.join(rel));
    let mine = "pub fn two() -> i32 {\n    20\n}\n";
    write(&a, mine);
    std::fs::rename(&b, project.root.join("src/moved.rs")).unwrap();
    write(&b, "pub fn three() {}\n");
    let broken = project.cargo("[ \"$1\" = clippy ] && exit 1");
    let output = project.rasp(&["--fix"]).env("RASP_CARGO", broken).output();
    let (_, text) = said(&output.unwrap());
    for (path, wanted) in [
        (&lib, FILES[0].1),
        (&a, mine),
        (&b, "pub fn three() {}\n"),
        (&project.root.join("src/moved.rs"), FILES[2].2),
    ] {
        assert_eq!(&std::fs::read_to_string(path).unwrap(), wanted, "{text}");
    }
    for name in ["src/a.rs", "src/b.rs"] {
        let line = format!("{name} changed after a run of rasp was stopped");
        assert_eq!(text.matches(&line).count(), 1, "{text}");
    }
    assert_eq!(project.journals(), 0);
}

#[test]
fn a_fix_that_cannot_be_taken_out_stays_known() {
    let project = Project::new();
    project.kill_at_clippy_call(2);
    let locked = project.root.join("src/a.rs");
    let mode = |mode| {
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    mode(0o444);
    if std::fs::OpenOptions::new()
        .write(true)
        .open(&locked)
        .is_ok()
    {
        return;
    }
    let (code, text) = project.run(&["--fix"]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("could not be taken out"), "{text}");
    assert_eq!(project.journals(), 1, "{text}");
    mode(0o644);
    let (code, text) = project.run(&["--fix"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("rasp took its fix out of src/a.rs"), "{text}");
    assert_eq!(project.texts(), after());
    assert_eq!(project.journals(), 0);
}

#[test]
fn a_fix_that_cannot_be_noted_is_not_tried() {
    let project = Project::new();
    let target = dunce::canonicalize(project.dir.path())
        .unwrap()
        .join("target");
    std::fs::create_dir_all(&target).unwrap();
    let locked = project.cargo(&format!(
        "if [ \"$1\" = clippy ]; then cargo \"$@\"; code=$?; chmod 555 '{}'; exit $code; fi",
        target.display()
    ));
    let output = project
        .rasp(&["--fix"])
        .env("RASP_CARGO", locked)
        .env("CARGO_TARGET_DIR", &target)
        .output()
        .unwrap();
    let is_locked = std::fs::write(target.join("probe"), "").is_err();
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (code, text) = said(&output);
    if is_locked {
        assert_eq!(code, Some(2), "{text}");
        assert!(text.contains("its fix was not tried"), "{text}");
        assert_eq!(project.texts(), before(), "{text}");
    } else {
        assert_eq!(project.texts(), after(), "{text}");
    }
    assert_eq!(project.journals(), 0);
}

#[test]
fn a_kill_at_any_moment_leaves_old_or_confirmed_code_after_the_next_fix() {
    let project = Project::new();
    let started = Instant::now();
    drop(project.rasp(&["--fix"]).output().unwrap());
    let whole = started.elapsed();
    let steps = 12;
    let broken = project.cargo("[ \"$1\" = clippy ] && exit 1");
    for step in 0..=steps {
        for (rel, text, _) in FILES {
            write(&project.root.join(rel), text);
        }
        let mut rasp = project
            .rasp(&["--fix"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        std::thread::sleep(whole * step / steps);
        rasp.kill().unwrap();
        _ = rasp.wait().unwrap();
        let output = project.rasp(&["--fix"]).env("RASP_CARGO", &broken).output();
        let (_, text) = said(&output.unwrap());
        let texts = project.texts();
        assert!(
            texts == before() || texts == after(),
            "step {step}: {texts:?} {text}"
        );
        assert_eq!(project.journals(), 0, "step {step}: {text}");
    }
}
