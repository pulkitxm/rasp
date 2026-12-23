#![cfg(debug_assertions)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const EDIT: &str = "an edit of the user \u{e4}\r\nwithout a last newline";

struct Case {
    name: &'static str,
    text: &'static str,
    args: &'static [&'static str],
}

const CASES: [Case; 9] = [
    Case {
        name: "a b.py",
        text: "x = { 'a':1 }\n",
        args: &["fmt", "."],
    },
    Case {
        name: "a b.js",
        text: "const  a = {x:1}\r\n",
        args: &["fmt", "."],
    },
    Case {
        name: "a b.json",
        text: "{\"a\":1,\n\"b\":2}",
        args: &["fmt", "."],
    },
    Case {
        name: "a b.py",
        text: "import os\n",
        args: &["lint", "--fix", "."],
    },
    Case {
        name: "a b.js",
        text: "var last = 1; export { last };\n",
        args: &["lint", "--fix", "."],
    },
    Case {
        name: "a b.txt",
        text: "text  \n",
        args: &["check", "--fix", "."],
    },
    Case {
        name: "a b.txt",
        text: "this is t\u{65}h text\n",
        args: &["spell", "--fix", "."],
    },
    Case {
        name: "a b.toml",
        text: "a = 1\nb   =   2\n",
        args: &["fmt", "."],
    },
    Case {
        name: "a b.ipynb",
        text: "{\"cells\":[{\"cell_type\":\"code\",\"execution_count\":null,\"id\":\"a\",\"metadata\":{},\"outputs\":[],\"source\":[\"import os\\n\",\"x = 1\"]}],\"metadata\":{},\"nbformat\":4,\"nbformat_minor\":5}\n",
        args: &["lint", "--fix", "."],
    },
];

struct Project {
    dir: tempfile::TempDir,
}

impl Project {
    fn new(case: &Case) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::create_dir_all(dir.path().join("pause")).unwrap();
        fs::write(root.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::write(
            root.join(".oxlintrc.json"),
            "{\n  \"rules\": { \"no-var\": \"error\" }\n}\n",
        )
        .unwrap();
        fs::write(root.join("ruff.toml"), "lint.select = [\"F401\"]\n").unwrap();
        fs::write(root.join(case.name), case.text).unwrap();
        Self { dir }
    }

    fn file(&self, case: &Case) -> PathBuf {
        self.dir.path().join("project").join(case.name)
    }

    fn run(&self, case: &Case, during: Option<&dyn Fn(&Path)>) -> Output {
        let pause = self.dir.path().join("pause");
        if during.is_some() {
            fs::write(pause.join("checked"), "").unwrap();
        }
        let mut run = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(case.args)
            .current_dir(self.dir.path().join("project"))
            .env("RASP_CACHE_DIR", self.dir.path().join("cache"))
            .env("RASP_PAUSE_SAVES", &pause)
            .env("NO_COLOR", "1")
            .env_remove("GITHUB_ACTIONS")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        if let Some(during) = during {
            let reached = pause.join("checked.reached");
            let started = Instant::now();
            while !reached.exists() {
                assert!(started.elapsed() < Duration::from_mins(1), "no pause");
                assert!(
                    run.try_wait().unwrap().is_none(),
                    "{:?} {} saved nothing: {}",
                    case.args,
                    case.name,
                    said(&run.wait_with_output().unwrap())
                );
                std::thread::sleep(Duration::from_millis(5));
            }
            during(&self.file(case));
            fs::remove_file(reached).unwrap();
        }
        run.wait_with_output().unwrap()
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.dir.path().join("project"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn save_in_place(path: &Path) {
    fs::write(path, EDIT).unwrap();
}

fn save_beside(path: &Path) {
    let other = path.with_extension("editor");
    fs::write(&other, EDIT).unwrap();
    fs::rename(&other, path).unwrap();
}

#[test]
fn an_edit_between_the_check_and_the_swap_survives_every_command() {
    for case in &CASES {
        for save in [save_in_place, save_beside] {
            let project = Project::new(case);
            let before = project.names();
            let output = project.run(case, Some(&save));
            let said = format!("{:?} {}: {}", case.args, case.name, said(&output));
            assert_eq!(
                fs::read_to_string(project.file(case)).unwrap(),
                EDIT,
                "{said}"
            );
            assert!(!output.status.success(), "{said}");
            assert!(said.contains("changed while rasp was running"), "{said}");
            assert_eq!(project.names(), before, "{said}");
        }
    }
}

#[test]
fn a_file_that_is_deleted_between_the_check_and_the_swap_stays_deleted() {
    for case in &CASES {
        let project = Project::new(case);
        let output = project.run(case, Some(&|path| fs::remove_file(path).unwrap()));
        let said = format!("{:?} {}: {}", case.args, case.name, said(&output));
        assert!(!project.file(case).exists(), "{said}");
        assert!(!output.status.success(), "{said}");
        assert!(said.contains("deleted while rasp was running"), "{said}");
    }
}

#[test]
fn a_second_run_saves_what_the_first_left_alone() {
    for case in &CASES {
        let project = Project::new(case);
        let touched = format!("{}\n", case.text);
        let touch = |path: &Path| fs::write(path, &touched).unwrap();
        let first = project.run(case, Some(&touch));
        let read = || fs::read_to_string(project.file(case)).unwrap();
        assert!(!first.status.success(), "{:?}: {}", case.args, said(&first));
        assert_eq!(read(), touched, "{:?}: {}", case.args, said(&first));
        let second = project.run(case, None);
        assert_ne!(read(), touched, "{:?}: {}", case.args, said(&second));
    }
}
