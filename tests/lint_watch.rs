#![cfg(feature = "python")]

use std::io::{BufRead as _, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, SystemTime};

struct Watch {
    child: Child,
    lines: Receiver<String>,
}

impl Watch {
    fn start(root: &Path, args: &[&str]) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--watch"])
            .args(args)
            .current_dir(root)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        let (send, lines) = channel();
        drop(std::thread::spawn(move || {
            output
                .lines()
                .map_while(Result::ok)
                .all(|line| send.send(line).is_ok())
        }));
        Self { child, lines }
    }

    fn wait_for(&self, wanted: &str) {
        let mut seen = Vec::new();
        while let Ok(line) = self.lines.recv_timeout(Duration::from_secs(60)) {
            if line.contains(wanted) {
                return;
            }
            seen.push(line);
        }
        panic!("no {wanted:?} in {seen:#?}");
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        drop(self.child.kill());
        drop(self.child.wait());
    }
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::create_dir_all(dir.path().join("a folder")).unwrap();
    dir
}

#[test]
fn every_change_of_a_python_project_is_checked_again() {
    let dir = project();
    let root = dir.path();
    let file = root.join("a folder/caf\u{e9}.py");
    std::fs::write(&file, "import os\n").unwrap();
    let written = std::fs::metadata(&file).unwrap().modified().unwrap();
    let watch = Watch::start(root, &["."]);
    watch.wait_for("Found 1 error.");

    std::fs::write(&file, "print( 1)\n").unwrap();
    set_time(&file, written - Duration::from_hours(1));
    watch.wait_for("File change detected");
    watch.wait_for("Found 0 errors.");

    std::fs::write(&file, "print( a)\n").unwrap();
    watch.wait_for("Found 1 error.");

    std::fs::write(root.join("new.py"), "import os\nimport sys\n").unwrap();
    watch.wait_for("Found 3 errors.");

    std::fs::write(root.join("ruff.toml"), "lint.ignore = [\"F401\"]\n").unwrap();
    watch.wait_for("Found 1 error.");

    std::fs::remove_file(&file).unwrap();
    watch.wait_for("Found 0 errors.");
}

#[test]
fn files_that_ruff_does_not_read_start_no_new_check() {
    let dir = project();
    let root = dir.path();
    std::fs::write(root.join("a.py"), "import os\n").unwrap();
    let watch = Watch::start(root, &["."]);
    watch.wait_for("Found 1 error.");
    std::fs::write(root.join("a.md"), "# a\n").unwrap();
    std::thread::sleep(Duration::from_secs(3));
    let more: Vec<String> = watch.lines.try_iter().collect();
    assert!(
        !more.iter().any(|line| line.contains("File change")),
        "{more:?}"
    );
    std::fs::write(root.join("b.py"), "import os\n").unwrap();
    watch.wait_for("Found 2 errors.");
}

#[test]
fn a_path_that_is_not_there_cannot_be_watched() {
    let dir = project();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--watch", "missing.py"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let shown = String::from_utf8_lossy(&output.stderr);
    assert!(shown.contains("missing.py"), "{shown}");
}

fn set_time(path: &Path, time: SystemTime) {
    std::fs::File::options()
        .append(true)
        .open(path)
        .unwrap()
        .set_modified(time)
        .unwrap();
}
