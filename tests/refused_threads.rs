#![cfg(target_os = "linux")]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const FILES: [(&str, &str, &str); 4] = [
    ("data.json", "{\"a\":1}\n", "{ \"a\": 1 }\n"),
    ("main.py", "x=1\n", "x = 1\n"),
    ("page.css", "a{b:c}\n", "a {\n  b: c;\n}\n"),
    ("sub/app.js", "let  a = 1\n", "let a = 1;\n"),
];
const LARGER_THAN_MEMORY: &str = "281474976710656";

fn project(is_git: bool) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("project");
    std::fs::create_dir_all(root.join("sub")).unwrap();
    if is_git {
        std::fs::create_dir_all(root.join(".git")).unwrap();
    }
    for (rel, text, _) in FILES {
        std::fs::write(root.join(rel), text).unwrap();
    }
    (dir, root)
}

fn printed(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn assert_files(root: &Path, formatted: &[&str]) {
    for (rel, before, after) in FILES {
        let now = std::fs::read_to_string(root.join(rel)).unwrap();
        let expected = if formatted.contains(&rel) {
            after
        } else {
            before
        };
        assert_eq!(now, expected, "{rel}");
    }
}

fn without_threads(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .env("RUST_MIN_STACK", LARGER_THAN_MEMORY)
        .current_dir(root)
        .output()
        .unwrap()
}

#[test]
fn lint_names_the_threads_it_could_not_start() {
    for is_git in [false, true] {
        let (_dir, root) = project(is_git);
        let output = without_threads(&root, &["lint"]);
        let text = printed(&output);
        assert_eq!(output.status.code(), Some(2), "{text}");
        assert!(
            text.contains("cannot start the threads that look for files"),
            "{text}"
        );
        assert_files(&root, &[]);
    }
}

#[test]
fn a_folder_is_formatted_without_other_threads() {
    for is_git in [false, true] {
        let (_dir, root) = project(is_git);
        let output = without_threads(&root, &["fmt", "."]);
        assert_eq!(output.status.code(), Some(0), "{}", printed(&output));
        assert_files(&root, &FILES.map(|(rel, ..)| rel));
    }
}

#[test]
fn a_named_file_is_formatted_when_no_thread_can_read_the_lists_of_the_project() {
    for is_git in [false, true] {
        let (_dir, root) = project(is_git);
        let output = without_threads(&root, &["fmt", "data.json"]);
        assert_eq!(output.status.code(), Some(0), "{}", printed(&output));
        assert_files(&root, &["data.json"]);
    }
}

#[test]
fn a_named_python_file_stays_as_it_is_when_no_thread_can_look_for_it() {
    let (_dir, root) = project(true);
    let output = without_threads(&root, &["fmt", "main.py"]);
    let text = printed(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert!(
        text.contains("cannot start the threads that look for files"),
        "{text}"
    );
    assert_files(&root, &[]);
}

const CHECK_AND_SPELL: [&[&str]; 8] = [
    &["check"],
    &["check", "a.txt"],
    &["check", "--fix"],
    &["check", "--format=json"],
    &["spell"],
    &["spell", "a.txt"],
    &["spell", "--fix"],
    &[],
];

fn under(root: &Path, kibibytes: usize, args: &[&str]) -> Output {
    Command::new("sh")
        .args(["-c", &format!("ulimit -v {kibibytes}; exec \"$0\" \"$@\"")])
        .arg(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .output()
        .unwrap()
}

#[test]
fn check_and_spell_name_the_threads_they_could_not_start() {
    const REFUSED: &str = "rasp: cannot start the threads that check files";
    let word = ["t", "eh"].concat();
    let text = format!("{word} end  \n");
    let is_refused = |root: &Path, limit| {
        let output = under(root, limit, &["check"]);
        String::from_utf8_lossy(&output.stderr).contains(REFUSED)
    };
    for is_git in [false, true] {
        let (_dir, root) = project(is_git);
        std::fs::write(root.join("a.txt"), &text).unwrap();
        let limit = (40_000..4_000_000)
            .step_by(8000)
            .find(|limit| is_refused(&root, *limit))
            .unwrap();
        for args in CHECK_AND_SPELL {
            let output = under(&root, limit, args);
            let errors = String::from_utf8_lossy(&output.stderr);
            assert_eq!(
                output.status.code(),
                Some(2),
                "{args:?}: {}",
                printed(&output)
            );
            assert!(errors.contains(REFUSED), "{args:?}: {errors}");
            assert!(!errors.contains("panicked"), "{args:?}: {errors}");
            assert!(output.stdout.is_empty(), "{args:?}: {}", printed(&output));
            assert_files(&root, &[]);
            let now = std::fs::read_to_string(root.join("a.txt")).unwrap();
            assert_eq!(now, text, "{args:?}");
        }
    }
}

#[test]
fn check_and_spell_choose_their_own_stacks() {
    let word = ["t", "eh"].concat();
    for args in CHECK_AND_SPELL {
        let results = [true, false].map(|is_asked_for_more| {
            let (_dir, root) = project(true);
            std::fs::write(root.join("a.txt"), format!("{word} end  \n")).unwrap();
            let output = if is_asked_for_more {
                without_threads(&root, args)
            } else {
                Command::new(env!("CARGO_BIN_EXE_rasp"))
                    .args(args)
                    .current_dir(&root)
                    .output()
                    .unwrap()
            };
            let text = std::fs::read_to_string(root.join("a.txt")).unwrap();
            assert_ne!(output.status.code(), Some(2), "{}", printed(&output));
            (output.status.code(), text)
        });
        assert_eq!(results[0], results[1], "{args:?}");
    }
}
