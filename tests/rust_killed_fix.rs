use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const MANIFEST: &str = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";

const FILES: &[(&str, &str, &str)] = &[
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
    _dir: tempfile::TempDir,
    root: PathBuf,
    cache: PathBuf,
}

impl Project {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().canonicalize().unwrap();
        let root = base.join("my app");
        let cache = base.join("cache");
        for (rel, before, _) in FILES {
            write(&root.join(rel), before);
        }
        write(&root.join("Cargo.toml"), MANIFEST);
        write(&root.join(".gitignore"), "target\n");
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

    fn texts(&self) -> Vec<String> {
        FILES
            .iter()
            .map(|(rel, ..)| std::fs::read_to_string(self.root.join(rel)).unwrap())
            .collect()
    }

    fn journals(&self) -> usize {
        std::fs::read_dir(self.cache.join("rasp").join("unchecked")).map_or(0, |found| {
            found
                .flatten()
                .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "journal"))
                .count()
        })
    }

    fn next_run(&self) -> Output {
        let mut output = self.rasp(&["loc"]).output().unwrap();
        for _ in 0..50 {
            if !cfg!(windows) || self.journals() == 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
            output = self.rasp(&["loc"]).output().unwrap();
        }
        output
    }
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[cfg(unix)]
fn before() -> Vec<String> {
    FILES.iter().map(|file| file.1.to_owned()).collect()
}

fn after() -> Vec<String> {
    FILES.iter().map(|file| file.2.to_owned()).collect()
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

#[test]
fn a_fix_leaves_no_journal_behind() {
    if !clippy_is_installed() {
        return;
    }
    let project = Project::new();
    let output = project.rasp(&["lint", "--fix", "."]).output().unwrap();
    assert_eq!(project.texts(), after(), "{output:?}");
    assert_eq!(project.journals(), 0);
}

#[cfg(unix)]
fn parked_cargo(dir: &Path, call: usize) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;

    let script = dir.join("cargo");
    let parked = dir.join("parked");
    let calls = dir.join("calls");
    write(
        &script,
        &format!(
            "#!/bin/sh\nif [ \"$1\" = clippy ]; then\n  echo >> '{calls}'\n  if [ \"$(wc -l < '{calls}')\" -eq {call} ]; then\n    echo $$ > '{parked}'\n    exec sleep 60\n  fi\nfi\nexec cargo \"$@\"\n",
            calls = calls.display(),
            parked = parked.display(),
        ),
    );
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    script
}

#[cfg(unix)]
fn kill_at_clippy_call(project: &Project, call: usize) -> bool {
    let tools = tempfile::tempdir().unwrap();
    let cargo = parked_cargo(tools.path(), call);
    let mut rasp = project
        .rasp(&["lint", "--fix", "."])
        .env("RASP_CARGO", &cargo)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let parked = tools.path().join("parked");
    let started = Instant::now();
    let pid = loop {
        if let Ok(text) = std::fs::read_to_string(&parked)
            && text.ends_with('\n')
        {
            break Some(text.trim().to_owned());
        }
        if rasp.try_wait().unwrap().is_some() {
            break None;
        }
        assert!(started.elapsed() < Duration::from_secs(120), "call {call}");
        std::thread::sleep(Duration::from_millis(5));
    };
    drop(rasp.kill());
    drop(rasp.wait());
    let Some(pid) = pid else {
        return false;
    };
    drop(Command::new("kill").args(["-9", &pid]).status());
    true
}

#[cfg(unix)]
#[test]
fn a_fix_that_kill_dash_nine_left_unchecked_is_restored_by_the_next_run() {
    if !clippy_is_installed() {
        return;
    }
    for (call, left, kept) in [
        (1, before(), before()),
        (2, after(), before()),
        (3, after(), after()),
    ] {
        let project = Project::new();
        assert!(kill_at_clippy_call(&project, call), "call {call}");
        assert_eq!(project.texts(), left, "call {call}");
        let output = project.next_run();
        let said = String::from_utf8_lossy(&output.stderr);
        assert_eq!(project.texts(), kept, "call {call}: {said}");
        assert_eq!(
            said.matches("rasp: restored ").count(),
            if left == kept { 0 } else { 3 },
            "{said}"
        );
        assert_eq!(project.journals(), 0, "call {call}: {said}");
    }
}

#[cfg(unix)]
#[test]
fn a_file_changed_after_the_kill_is_left_as_it_is_and_named() {
    if !clippy_is_installed() {
        return;
    }
    let project = Project::new();
    assert!(kill_at_clippy_call(&project, 2));
    assert_eq!(project.texts(), after());
    let mine = "pub fn two() -> i32 {\n    20\n}\n";
    write(&project.root.join("src/a.rs"), mine);
    let output = project.next_run();
    let said = String::from_utf8_lossy(&output.stderr);
    let [lib, _, b] = [0, 1, 2].map(|index| before()[index].clone());
    assert_eq!(project.texts(), [lib, mine.to_owned(), b], "{said}");
    assert!(said.contains("a.rs was changed after"), "{said}");
    assert_eq!(project.journals(), 0);
}

#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_restored_stays_in_the_journal() {
    use std::os::unix::fs::PermissionsExt as _;

    if !clippy_is_installed() {
        return;
    }
    let project = Project::new();
    assert!(kill_at_clippy_call(&project, 2));
    let locked = project.root.join("src/a.rs");
    let mode = |mode| {
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    mode(0o444);
    let writable = std::fs::OpenOptions::new()
        .write(true)
        .open(&locked)
        .is_ok();
    let output = project.next_run();
    if writable {
        return;
    }
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(said.contains("cannot restore"), "{said}");
    assert_eq!(project.journals(), 1, "{said}");
    let lint = project.rasp(&["lint", "."]).output().unwrap();
    let told = String::from_utf8_lossy(&lint.stderr);
    assert_eq!(lint.status.code(), Some(2), "{told}");
    assert!(told.contains("could not restore it"), "{told}");
    mode(0o644);
    let output = project.next_run();
    let said = String::from_utf8_lossy(&output.stderr);
    assert_eq!(project.texts(), before(), "{said}");
    assert_eq!(project.journals(), 0);
}

#[cfg(unix)]
#[test]
fn a_file_moved_after_the_kill_is_named_once() {
    if !clippy_is_installed() {
        return;
    }
    let project = Project::new();
    assert!(kill_at_clippy_call(&project, 2));
    std::fs::rename(
        project.root.join("src/a.rs"),
        project.root.join("src/moved.rs"),
    )
    .unwrap();
    let output = project.next_run();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(said.contains("a.rs is gone"), "{said}");
    assert_eq!(project.journals(), 0, "{said}");
}

#[test]
fn kill_at_any_moment_leaves_the_old_code_or_the_checked_code() {
    if !clippy_is_installed() {
        return;
    }
    let project = Project::new();
    let started = Instant::now();
    drop(project.rasp(&["lint", "--fix", "."]).output().unwrap());
    let whole = started.elapsed();
    let steps: u32 = 24;
    for step in 0..=steps {
        for (rel, before, _) in FILES {
            write(&project.root.join(rel), before);
        }
        let mut rasp = project
            .rasp(&["lint", "--fix", "."])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        std::thread::sleep(whole * step / steps);
        drop(rasp.kill());
        drop(rasp.wait());
        let output = project.next_run();
        let said = String::from_utf8_lossy(&output.stderr);
        for ((rel, before, after), now) in FILES.iter().zip(project.texts()) {
            assert!(
                now == *before || now == *after,
                "step {step} {rel}: {now:?} {said}"
            );
        }
        assert_eq!(project.journals(), 0, "step {step}: {said}");
    }
}
