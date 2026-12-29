#![cfg(windows)]

use std::fs::{File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt as _;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const COMMANDS: [&str; 3] = ["fmt", "lint", "check"];
const HELD: Duration = Duration::from_millis(100);
const FREE: Duration = Duration::from_millis(200);
const REASON: &str = "(os error 32)";

struct Project {
    dir: tempfile::TempDir,
    files: Vec<String>,
}

impl Project {
    fn new(files: &[(String, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("work/.git")).unwrap();
        std::fs::create_dir_all(dir.path().join("home")).unwrap();
        for (name, text) in files {
            std::fs::write(dir.path().join("work").join(name), text).unwrap();
        }
        let files = files.iter().map(|(name, _)| name.clone()).collect();
        Self { dir, files }
    }

    fn of_every_engine() -> Self {
        let files = [
            ("a.py", "x = 1\n"),
            ("a.js", "export const a = 1;\n"),
            ("a.json", "{ \"a\": 1 }\n"),
            ("a.toml", "a = 1\n"),
        ];
        Self::new(&files.map(|(name, text)| (name.to_owned(), text)))
    }

    fn paths(&self) -> impl Iterator<Item = PathBuf> {
        let work = self.dir.path().join("work");
        self.files.iter().map(move |name| work.join(name))
    }

    fn hold(&self) -> Vec<File> {
        self.paths()
            .filter_map(|path| OpenOptions::new().read(true).share_mode(0).open(path).ok())
            .collect()
    }

    fn rasp(&self, command: &str) -> (Option<i32>, String) {
        let home = self.dir.path().join("home");
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .arg(command)
            .current_dir(self.dir.path().join("work"))
            .env("RASP_NO_CACHE", "1")
            .env("NO_COLOR", "1")
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", &home)
            .env_remove("GITHUB_ACTIONS")
            .env_remove("CI")
            .output()
            .unwrap();
        let text = [output.stdout, output.stderr].concat();
        (
            output.status.code(),
            String::from_utf8_lossy(&text).into_owned(),
        )
    }
}

#[test]
fn files_that_another_program_holds_for_a_moment_are_read() {
    let project = Project::of_every_engine();
    let is_over = AtomicBool::new(false);
    let failed: Vec<_> = std::thread::scope(|scope| {
        let program = scope.spawn(|| {
            let mut rounds = 0;
            while !is_over.load(Ordering::Relaxed) {
                let held = project.hold();
                rounds += usize::from(!held.is_empty());
                std::thread::sleep(HELD);
                drop(held);
                std::thread::sleep(FREE);
            }
            rounds
        });
        let failed = (0..5)
            .flat_map(|_| COMMANDS)
            .map(|command| (command, project.rasp(command)))
            .filter(|(_, (code, text))| *code != Some(0) || text.contains("cannot read"))
            .collect();
        is_over.store(true, Ordering::Relaxed);
        assert!(program.join().unwrap() > 0);
        failed
    });
    assert!(failed.is_empty(), "{failed:#?}");
}

#[test]
fn files_that_another_program_holds_all_the_time_are_named_with_the_reason() {
    let project = Project::of_every_engine();
    let held = project.hold();
    assert_eq!(held.len(), project.files.len());
    for command in COMMANDS {
        let (code, text) = project.rasp(command);
        assert_eq!(code, Some(2), "{command}: {text}");
        for name in &project.files {
            let is_linted = ["a.py", "a.js"].contains(&name.as_str());
            let is_told = text
                .lines()
                .any(|line| line.contains(name.as_str()) && line.contains(REASON));
            assert!(
                is_told || command == "lint" && !is_linted,
                "{command}: {name}: {text}"
            );
        }
    }
    drop(held);
    for command in COMMANDS {
        let (code, text) = project.rasp(command);
        assert_eq!(code, Some(0), "{command}: {text}");
    }
}

#[test]
fn a_thousand_locked_files_do_not_take_a_thousand_waits() {
    let files: Vec<_> = (0..1000)
        .map(|number| (format!("a{number}.json"), "{ \"a\": 1 }\n"))
        .collect();
    let project = Project::new(&files);
    let held = project.hold();
    assert_eq!(held.len(), files.len());
    let started = Instant::now();
    let (code, text) = project.rasp("fmt");
    let took = started.elapsed();
    drop(held);
    assert_eq!(code, Some(2), "{text}");
    assert_eq!(text.matches(REASON).count(), files.len(), "{text}");
    assert!(took < Duration::from_secs(30), "{took:?}");
}
