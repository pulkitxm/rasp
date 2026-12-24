#![cfg(all(debug_assertions, unix))]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant, SystemTime};

const OLD: &str = "const  a = {x:1}\n";
const EDIT: &str = "an edit of the user";

struct Project {
    root: tempfile::TempDir,
    beside: tempfile::TempDir,
}

impl Project {
    fn new(git: bool) -> Self {
        let root = tempfile::tempdir().unwrap();
        if git {
            fs::create_dir_all(root.path().join(".git")).unwrap();
            fs::write(root.path().join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        }
        fs::write(root.path().join("a.js"), OLD).unwrap();
        let beside = tempfile::tempdir().unwrap();
        Self { root, beside }
    }

    fn file(&self) -> PathBuf {
        self.root.path().join("a.js")
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        _ = command
            .args(args)
            .current_dir(self.root.path())
            .env("RASP_NO_CACHE", "1")
            .env("NO_COLOR", "1")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    fn paused(&self, points: &[&str]) -> Child {
        self.paused_in(&["fmt", "."], points)
    }

    fn paused_in(&self, args: &[&str], points: &[&str]) -> Child {
        for point in points {
            fs::write(self.beside.path().join(point), "").unwrap();
        }
        self.command(args)
            .env("RASP_PAUSE_SAVES", self.beside.path())
            .spawn()
            .unwrap()
    }

    fn wait(&self, point: &str) -> PathBuf {
        let reached = self.beside.path().join(point).with_extension("reached");
        let started = Instant::now();
        while !reached.exists() {
            assert!(started.elapsed() < Duration::from_mins(1), "{point}");
            std::thread::sleep(Duration::from_millis(5));
        }
        reached
    }

    fn texts(&self) -> Vec<(PathBuf, String)> {
        let mut texts = Vec::new();
        collect(self.root.path(), &mut texts);
        texts
    }
}

fn collect(folder: &Path, texts: &mut Vec<(PathBuf, String)>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect(&path, texts);
        } else {
            let text = fs::read_to_string(&path).unwrap();
            texts.push((path, text));
        }
    }
}

fn said(output: &Output) -> String {
    [&*output.stdout, &*output.stderr]
        .map(String::from_utf8_lossy)
        .concat()
}

#[test]
fn an_edit_that_a_killed_run_took_out_is_named_and_never_removed() {
    for git in [true, false] {
        let project = Project::new(git);
        let mut run = project.paused(&["checked", "swapped"]);
        let checked = project.wait("checked");
        fs::write(project.file(), EDIT).unwrap();
        fs::remove_file(checked).unwrap();
        drop(project.wait("swapped"));
        run.kill().unwrap();
        _ = run.wait().unwrap();
        let runs = [&["fmt", "."][..], &["fmt", "a.js"], &["files"]];
        for args in runs.into_iter().take(if git { 3 } else { 1 }) {
            let output = project.command(args).output().unwrap();
            let texts = project.texts();
            let (kept, _) = texts.iter().find(|(_, text)| text == EDIT).unwrap();
            let said = said(&output);
            let name = kept.file_name().unwrap().to_str().unwrap();
            assert!(said.contains(name), "{said}");
        }
    }
}

#[test]
fn an_old_text_that_a_killed_run_took_out_is_removed() {
    let project = Project::new(true);
    let mut run = project.paused(&["swapped"]);
    drop(project.wait("swapped"));
    run.kill().unwrap();
    _ = run.wait().unwrap();
    assert!(project.texts().iter().any(|(_, text)| text == OLD));
    let output = project.command(&["fmt", "."]).output().unwrap();
    assert!(output.status.success(), "{}", said(&output));
    assert!(!said(&output).contains("was stopped"), "{}", said(&output));
    assert!(!project.root.path().join(".git/rasp-staged").exists());
}

#[test]
fn a_second_run_leaves_a_text_alone_that_the_first_took_out() {
    let hours_ago = SystemTime::now() - Duration::from_hours(5);
    for edit in [Some(EDIT), None] {
        let project = Project::new(false);
        let age = |path: &Path| {
            let file = fs::File::options().write(true).open(path).unwrap();
            file.set_modified(hours_ago).unwrap();
        };
        age(&project.file());
        let run = project.paused(&["checked", "swapped"]);
        let checked = project.wait("checked");
        if let Some(edit) = edit {
            let other = project.beside.path().join("other");
            fs::write(&other, edit).unwrap();
            age(&other);
            _ = fs::copy(&other, project.file()).unwrap();
            age(&project.file());
        }
        fs::remove_file(checked).unwrap();
        let swapped = project.wait("swapped");
        drop(project.command(&["fmt", "--check", "."]).output().unwrap());
        fs::remove_file(swapped).unwrap();
        let output = run.wait_with_output().unwrap();
        let said = said(&output);
        assert_eq!(output.status.success(), edit.is_none(), "{said}");
        let texts = project.texts();
        assert_eq!(texts.len(), 1, "{texts:?}");
        let text = &texts[0].1;
        assert_eq!(text, edit.unwrap_or("const a = { x: 1 };\n"), "{said}");
    }
}

#[test]
fn a_fix_that_was_not_saved_is_named_when_nobody_reads_the_output() {
    for args in [&["fmt", "."][..], &["lint", "--fix", "."]] {
        let project = Project::new(true);
        fs::remove_file(project.file()).unwrap();
        let file = project.root.path().join("b.py");
        fs::write(&file, "import os\nx  = 1\n").unwrap();
        let mut run = project.paused_in(args, &["checked"]);
        drop(run.stdout.take());
        let checked = project.wait("checked");
        fs::write(&file, EDIT).unwrap();
        fs::remove_file(checked).unwrap();
        let output = run.wait_with_output().unwrap();
        let said = said(&output);
        assert!(!output.status.success(), "{args:?}: {said}");
        assert!(said.contains("b.py"), "{args:?}: {said}");
        assert_eq!(fs::read_to_string(&file).unwrap(), EDIT);
    }
}

#[test]
fn a_merged_catalog_goes_to_a_pipe_or_a_device() {
    let project = Project::new(true);
    let root = project.root.path();
    fs::create_dir_all(root.join("messages/en")).unwrap();
    fs::write(root.join("messages/en/a.json"), "{ \"b\": \"c\" }\n").unwrap();
    let merge = |out: &str| {
        let args = ["i18n", "merge", "messages/en", "--out", out];
        project.command(&args).output().unwrap()
    };
    let output = merge("/dev/null");
    assert!(output.status.success(), "{}", said(&output));
    let pipe = project.beside.path().join("pipe");
    nix::unistd::mkfifo(&pipe, nix::sys::stat::Mode::S_IRWXU).unwrap();
    let reader = std::thread::spawn({
        let pipe = pipe.clone();
        move || fs::read_to_string(pipe).unwrap()
    });
    let output = merge(pipe.to_str().unwrap());
    assert!(output.status.success(), "{}", said(&output));
    assert!(reader.join().unwrap().contains("\"c\""));
}

#[test]
fn a_folder_that_a_killed_run_took_out_is_named_and_never_removed() {
    let project = Project::new(true);
    let mut run = project.paused(&["checked", "swapped"]);
    let checked = project.wait("checked");
    fs::remove_file(project.file()).unwrap();
    fs::create_dir_all(project.file()).unwrap();
    fs::write(project.file().join("typed"), EDIT).unwrap();
    fs::remove_file(checked).unwrap();
    drop(project.wait("swapped"));
    run.kill().unwrap();
    _ = run.wait().unwrap();
    let output = project.command(&["fmt", "."]).output().unwrap();
    assert!(said(&output).contains(".old"), "{}", said(&output));
    assert!(project.texts().iter().any(|(_, text)| text == EDIT));
}
