#![cfg(feature = "python")]

use std::path::Path;
use std::process::Command;
use std::time::Duration;

const HEX: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
const SETTLED: Duration = Duration::from_millis(2300);

struct Project {
    dir: tempfile::TempDir,
    cache: tempfile::TempDir,
}

impl Project {
    fn new(files: &[(&str, &[u8])]) -> Self {
        let project = Self {
            dir: tempfile::tempdir().unwrap(),
            cache: tempfile::tempdir().unwrap(),
        };
        let git = Command::new("git")
            .args(["init", "-q"])
            .current_dir(project.path())
            .status();
        assert!(git.unwrap().success());
        for (name, bytes) in files {
            project.write(name, bytes);
        }
        std::thread::sleep(SETTLED);
        project
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }

    fn write(&self, name: &str, bytes: &[u8]) {
        let path = self.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    #[track_caller]
    fn expect(&self, arguments: &[&str], code: i32, text: &str) -> String {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(arguments)
            .current_dir(self.path())
            .env("NO_COLOR", "1")
            .env("RASP_CACHE_DIR", self.cache.path())
            .env_remove("RASP_NO_CACHE")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(output.status.code(), Some(code), "{arguments:?}\n{said}");
        assert!(said.contains(text), "{arguments:?}\n{said}");
        said
    }
}

fn list_of(name: &str) -> String {
    format!("{HEX}  {name}\n")
}

#[test]
fn a_refused_file_fails_every_run() {
    let list = list_of("a.py");
    let project = Project::new(&[
        ("a.py", b"import os\nx  =  1\n"),
        ("SHA256SUMS", list.as_bytes()),
    ]);
    for arguments in [
        &["fmt"][..],
        &["fmt", "--check"],
        &["lint", "--fix"],
        &["lint", "--fix-only"],
        &["lint"],
    ] {
        for _ in 0..3 {
            drop(project.expect(arguments, 1, "a.py"));
        }
    }
}

#[test]
fn python_that_does_not_parse_fails_every_run_that_forgives_findings() {
    let project = Project::new(&[("syn.py", b"def (:\n"), ("ok.py", b"x = 1\n")]);
    for _ in 0..3 {
        drop(project.expect(&["lint", "--exit-zero"], 2, "syn.py"));
    }
    drop(project.expect(&["lint"], 1, "syn.py"));
    drop(project.expect(&["lint", "--exit-zero"], 2, "syn.py"));
}

#[test]
fn a_list_that_comes_or_goes_changes_what_lint_says_it_can_fix() {
    let project = Project::new(&[("src/a.py", b"import os\n"), ("src/b.py", b"x = 1\n")]);
    let kept = "(not fixed: a file listed in a checksum file)";
    for _ in 0..2 {
        drop(project.expect(&["lint", "."], 1, "1 fixable with --fix"));
    }
    project.write("src/SHA256SUMS", list_of("a.py").as_bytes());
    for _ in 0..2 {
        drop(project.expect(&["lint", "."], 1, kept));
    }
    std::fs::remove_file(project.path().join("src/SHA256SUMS")).unwrap();
    for _ in 0..2 {
        let said = project.expect(&["lint", "."], 1, "1 fixable with --fix");
        assert!(!said.contains(kept), "{said}");
    }
}

#[test]
fn a_list_in_an_ignored_folder_is_seen_after_a_remembered_run() {
    let project = Project::new(&[
        (".gitignore", b"dist\n"),
        ("dist/notes", b"\n"),
        ("src/a.py", b"x  =  1\n"),
    ]);
    let kept = "a file listed in a checksum file";
    for _ in 0..2 {
        let said = project.expect(&["fmt", "--check", "."], 1, "a.py");
        assert!(!said.contains(kept), "{said}");
    }
    project.write("dist/SHA256SUMS", list_of("../src/a.py").as_bytes());
    std::thread::sleep(SETTLED);
    for _ in 0..2 {
        drop(project.expect(&["fmt", "--check", "."], 1, "a.py"));
        drop(project.expect(&["fmt", "--check", "."], 1, kept));
    }
    project.write("dist/SHA256SUMS", list_of("../src/b.py").as_bytes());
    let said = project.expect(&["fmt", "--check", "."], 1, "a.py");
    assert!(!said.contains(kept), "{said}");
}
