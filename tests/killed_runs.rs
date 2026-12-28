#![cfg(unix)]

#[path = "support/signals.rs"]
mod signals;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use nix::sys::signal::Signal;

const FILES: usize = 800;

fn files(folder: &Path) -> BTreeMap<PathBuf, String> {
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(files(&path));
        } else {
            drop(found.insert(path.clone(), fs::read_to_string(path).unwrap_or_default()));
        }
    }
    found
}

fn project(git: bool) -> (tempfile::TempDir, BTreeMap<PathBuf, String>) {
    let dir = tempfile::tempdir().unwrap();
    if git {
        fs::create_dir_all(dir.path().join(".git")).unwrap();
        fs::write(dir.path().join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    }
    for n in 0..FILES {
        let folder = dir.path().join(format!("src/{}", n % 20));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(format!("{n}.js")), old(n)).unwrap();
    }
    let before = files(dir.path());
    (dir, before)
}

fn old(n: usize) -> String {
    format!("const  a{n} = {{x:1}}\n")
}

fn rasp(root: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(["fmt", "."])
        .current_dir(root)
        .env("RASP_NO_CACHE", "1")
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

fn stop(git: bool, signal: Signal) {
    signals::are_heard();
    let mut stopped = 0;
    for wait in [60, 120, 240, 480, 960] {
        let (dir, before) = project(git);
        let mut child = rasp(dir.path()).spawn().unwrap();
        std::thread::sleep(Duration::from_millis(wait));
        let pid = nix::unistd::Pid::from_raw(i32::try_from(child.id()).unwrap());
        _ = nix::sys::signal::kill(pid, signal);
        stopped += usize::from(!child.wait().unwrap().success());
        let mut after = files(dir.path());
        after.retain(|path, _| !path.starts_with(dir.path().join(".git")));
        let names = |found: &BTreeMap<PathBuf, String>| -> Vec<PathBuf> {
            found
                .keys()
                .filter(|path| !path.starts_with(dir.path().join(".git")))
                .cloned()
                .collect()
        };
        assert_eq!(names(&after), names(&before), "{signal} after {wait} ms");
        for (path, text) in &after {
            let new = format!(
                "{} = {{ x: 1 }};\n",
                before[path].split(" =").next().unwrap()
            );
            let new = new.replace("const  ", "const ");
            assert!(
                *text == before[path] || *text == new,
                "{}: {text:?}",
                path.display()
            );
        }
        if signal == Signal::SIGINT {
            assert!(!dir.path().join(".git/rasp-staged").exists());
        }
        assert!(rasp(dir.path()).status().unwrap().success());
        assert!(!dir.path().join(".git/rasp-staged").exists());
        assert_eq!(names(&files(dir.path())), names(&before));
    }
    assert!(stopped > 0, "{signal} came too late every time");
}

#[test]
fn a_killed_run_leaves_every_file_old_or_new_and_the_rest_to_the_next_run() {
    stop(true, Signal::SIGKILL);
}

#[test]
fn an_interrupted_run_leaves_every_file_old_or_new_and_nothing_else() {
    stop(true, Signal::SIGINT);
}

#[test]
fn an_interrupted_run_without_git_leaves_nothing_else_either() {
    stop(false, Signal::SIGINT);
}

#[test]
fn a_file_that_a_killed_run_left_is_no_part_of_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let left = dir.path().join(".rasp-aB3xY9.tmp");
    fs::write(&left, concat!("reci", "eve  \n")).unwrap();
    fs::write(dir.path().join("a.txt"), "fine\n").unwrap();
    for command in ["check", "spell"] {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args([command, "."])
            .current_dir(dir.path())
            .env("RASP_NO_CACHE", "1")
            .output()
            .unwrap();
        let shown = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "{command}: {shown}");
        assert!(!shown.contains(".rasp-"), "{command}: {shown}");
    }
    assert!(left.exists());
}

#[test]
fn what_a_killed_run_left_in_a_repository_inside_the_project_is_removed_too() {
    let (dir, _) = project(true);
    let inner = dir.path().join("lib/inner/.git");
    let left = inner.join("rasp-staged/abc/0");
    fs::create_dir_all(&left).unwrap();
    fs::write(inner.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    fs::write(inner.join("rasp-staged/abc/lock"), "").unwrap();
    fs::write(left.join(".rasp-aB3xY9.tmp"), "half").unwrap();
    assert!(rasp(dir.path()).status().unwrap().success());
    assert!(!inner.join("rasp-staged").exists());
}

#[test]
fn a_run_killed_before_its_folder_had_a_lock_leaves_nothing_after_the_next_run() {
    let dir = tempfile::tempdir().unwrap();
    let staged = dir.path().join(".git/rasp-staged");
    fs::create_dir_all(staged.join("aB3xY9")).unwrap();
    fs::write(dir.path().join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    fs::write(dir.path().join("a.js"), old(1)).unwrap();
    assert!(rasp(dir.path()).status().unwrap().success());
    assert!(!staged.exists());
}
