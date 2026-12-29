#![cfg(target_os = "linux")]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const FILES: [(&str, &str, &str); 6] = [
    (
        "App.java",
        "class App {int a=1;}\n",
        "class App {\n  int a = 1;\n}\n",
    ),
    ("Main.kt", "val a=1\n", "val a = 1\n"),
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
        .env_remove("CI")
        .env_remove("GITHUB_ACTIONS")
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
            text.contains("cannot start the threads that check files"),
            "{text}"
        );
        assert_files(&root, &[]);
    }
}

#[test]
fn a_folder_is_formatted_without_other_threads() {
    for args in [&["fmt", "."][..], &["fmt", ".", "sub"]] {
        for is_git in [false, true] {
            let (_dir, root) = project(is_git);
            let output = without_threads(&root, args);
            assert_eq!(output.status.code(), Some(0), "{}", printed(&output));
            assert_files(&root, &FILES.map(|(rel, ..)| rel));
        }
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
fn a_named_python_file_is_formatted_when_no_thread_can_look_for_it() {
    let (_dir, root) = project(true);
    let output = without_threads(&root, &["fmt", "main.py"]);
    assert_eq!(output.status.code(), Some(0), "{}", printed(&output));
    assert_files(&root, &["main.py"]);
}

#[test]
fn named_python_files_are_formatted_without_threads_that_look_for_them() {
    for is_git in [false, true] {
        let (_dir, root) = project(is_git);
        std::fs::write(root.join("sub/more.py"), "y=1\n").unwrap();
        let output = without_threads(&root, &["fmt", "sub/more.py", "main.py"]);
        assert_eq!(output.status.code(), Some(0), "{}", printed(&output));
        assert_files(&root, &["main.py"]);
        let more = std::fs::read_to_string(root.join("sub/more.py")).unwrap();
        assert_eq!(more, "y = 1\n");
    }
}

#[test]
fn python_files_and_folders_are_formatted_when_no_thread_can_look_for_them() {
    let (_dir, root) = project(true);
    let output = without_threads(&root, &["fmt", "main.py", "sub"]);
    assert_eq!(output.status.code(), Some(0), "{}", printed(&output));
    assert_files(&root, &["main.py", "sub/app.js"]);
}

#[test]
fn check_and_spell_name_the_threads_they_could_not_start() {
    let word = ["t", "eh"].concat();
    let text = format!("{word} end  \n");
    for is_git in [false, true] {
        let (_dir, root) = project(is_git);
        std::fs::write(root.join("a.txt"), &text).unwrap();
        for args in [
            &["check"][..],
            &["check", "a.txt"],
            &["check", "--fix"],
            &["check", "--format=json"],
            &["spell"],
            &["spell", "a.txt"],
            &["spell", "--fix"],
            &[],
        ] {
            let output = without_threads(&root, args);
            let errors = String::from_utf8_lossy(&output.stderr);
            assert_eq!(
                output.status.code(),
                Some(2),
                "{args:?}: {}",
                printed(&output)
            );
            assert!(
                errors.contains("rasp: cannot start the threads that check files"),
                "{args:?}: {errors}"
            );
            assert!(!errors.contains("panicked"), "{args:?}: {errors}");
            assert!(output.stdout.is_empty(), "{args:?}: {}", printed(&output));
            assert_files(&root, &[]);
            let now = std::fs::read_to_string(root.join("a.txt")).unwrap();
            assert_eq!(now, text, "{args:?}");
        }
    }
}

const REFUSED: &str = "Resource temporarily unavailable";
const TASKS: &str = r#"
[tasks.first]
run = "echo first"

[tasks.second]
run = "echo second"
deps = ["first"]

[pipelines]
ci = { tasks = ["first", "second"] }

[hooks]
pre-commit = { parallel = true, commands = [{ run = "echo one" }, { run = "echo two" }] }

[i18n]
source = "en"
locales = ["en", "de"]
paths = ["locales/{locale}.json"]
"#;

fn large_project() -> (tempfile::TempDir, PathBuf) {
    let (dir, root) = project(false);
    let started = Command::new("git").args(["init", "-q"]).arg(&root).status();
    assert!(started.unwrap().success());
    for folder in ["locales", "src", "py"] {
        std::fs::create_dir_all(root.join(folder)).unwrap();
    }
    for (rel, text) in [
        ("rasp.toml", TASKS),
        (
            "package.json",
            "{ \"name\": \"a\", \"main\": \"sub/app.js\" }\n",
        ),
        ("schema.json", "{ \"type\": \"object\" }\n"),
        ("locales/en.json", "{ \"hi\": \"Hi\" }\n"),
        ("locales/de.json", "{ \"hi\": \"Hallo\" }\n"),
        (
            "Cargo.toml",
            "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        ),
        ("src/main.rs", "fn main() {println!(\"x\");}\n"),
    ] {
        std::fs::write(root.join(rel), text).unwrap();
    }
    for at in 0..40 {
        let text = format!("import os\n\n\ndef used_{at}():\n    return os\n");
        std::fs::write(root.join(format!("py/a{at}.py")), text).unwrap();
        let text = format!("export const used{at} = {at};\n");
        std::fs::write(root.join(format!("sub/a{at}.js")), text).unwrap();
    }
    (dir, root)
}

fn sorted(output: &Output) -> Vec<String> {
    let text = String::from_utf8_lossy(&output.stdout);
    let took_time =
        |line: &&str| line.ends_with("ms") || line.ends_with('s') && line.contains(" in ");
    let lines = text.lines().filter(|line| !took_time(line));
    let mut lines: Vec<String> = lines.map(str::to_owned).collect();
    lines.sort_unstable();
    lines
}

fn with_threads(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .env_remove("CI")
        .env_remove("GITHUB_ACTIONS")
        .current_dir(root)
        .output()
        .unwrap()
}

#[test]
fn these_commands_answer_the_same_without_other_threads() {
    let (_dir, root) = large_project();
    for args in [
        &["files"][..],
        &["files", "-e", "py", "-x", "echo"],
        &["files", "-e", "json", "-X", "echo"],
        &["grep", "--files"],
        &["grep", "used"],
        &["loc"],
        &["deadcode"],
        &["i18n", "check"],
        &["plan", "ci"],
        &["tasks"],
        &["workspaces"],
    ] {
        let usual = with_threads(&root, args);
        let output = without_threads(&root, args);
        assert_eq!(
            output.status.code(),
            usual.status.code(),
            "{args:?}: {}",
            printed(&output)
        );
        let words = |output: &Output| -> usize { printed(output).split_whitespace().count() };
        assert_eq!(words(&output), words(&usual), "{args:?}");
        if args != ["files", "-e", "json", "-X", "echo"] {
            assert_eq!(sorted(&output), sorted(&usual), "{args:?}");
        }
    }
}

#[test]
fn every_other_command_names_the_threads_it_could_not_start() {
    let (_dir, root) = large_project();
    for args in [
        &["lsp"][..],
        &["doctor"],
        &["ci"],
        &["run", "second"],
        &["hooks", "run", "pre-commit"],
        &["watch"],
        &["schema", "validate", "--schema", "schema.json", "data.json"],
    ] {
        let output = without_threads(&root, args);
        let text = printed(&output);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {text}");
        let errors = String::from_utf8_lossy(&output.stderr);
        let engines = if args == ["doctor"] { 2 } else { 1 };
        assert_eq!(errors.matches(REFUSED).count(), engines, "{args:?}: {text}");
        assert!(!text.contains("panicked"), "{args:?}: {text}");
    }
}

#[test]
fn a_rust_project_is_formatted_without_other_threads() {
    let (_dir, root) = large_project();
    let output = without_threads(&root, &["fmt", "."]);
    let text = printed(&output);
    assert!(!text.contains("panicked"), "{text}");
    let main = std::fs::read_to_string(root.join("src/main.rs")).unwrap();
    assert_eq!(main, "fn main() {\n    println!(\"x\");\n}\n", "{text}");
}

fn with_limit(root: &Path, mebibytes: usize, args: &[&str]) -> Output {
    with_exact_limit(root, mebibytes << 10, args)
}

fn with_exact_limit(root: &Path, kibibytes: usize, args: &[&str]) -> Output {
    Command::new("sh")
        .args(["-c", "ulimit -v \"$1\"; shift; exec \"$@\"", "sh"])
        .arg(kibibytes.to_string())
        .arg(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .env_remove("CI")
        .env_remove("GITHUB_ACTIONS")
        .env("RAYON_NUM_THREADS", "4")
        .env("RASP_NO_DAEMON", "1")
        .current_dir(root)
        .output()
        .unwrap()
}

#[test]
fn a_limit_on_memory_gives_the_right_answer_or_names_the_limit() {
    let (_dir, root) = large_project();
    let starts = |limit: &usize| with_limit(&root, *limit, &["--version"]).status.success();
    let least = (6..400).map(|at| at * 16).find(starts).unwrap();
    for args in [
        &["check"][..],
        &["spell"],
        &["fmt", "--check", "."],
        &["deadcode"],
        &["i18n", "check"],
        &["loc"],
        &["files", "-e", "py", "-x", "echo"],
        &["plan", "ci"],
        &["ci"],
    ] {
        let usual = with_threads(&root, args);
        for limit in (0..12).map(|at| least + at * 12) {
            let output = with_limit(&root, limit, args);
            let text = printed(&output);
            if output.status.code() == Some(2) {
                assert!(
                    text.contains("the limit on the address space")
                        || text.contains(REFUSED)
                        || text.contains("Cannot allocate memory"),
                    "{args:?} with {limit} MiB: {text}"
                );
            } else {
                let code = output.status.code();
                assert_eq!(
                    code,
                    usual.status.code(),
                    "{args:?} with {limit} MiB: {text}"
                );
            }
        }
    }
}

#[test]
fn rasp_starts_under_every_limit_that_leaves_room_for_the_first_reserve() {
    let (_dir, root) = project(false);
    let start = |kibibytes: usize| with_exact_limit(&root, kibibytes, &["--version"]);
    let starts = |kibibytes: &usize| start(*kibibytes).status.success();
    let least = (6..400).map(|at| at << 14).find(starts).unwrap();
    for limit in (80 * 32..112 * 32).map(|at| least + at * 32) {
        let output = start(limit);
        assert!(output.status.success(), "{limit} KiB: {}", printed(&output));
    }
}

#[test]
fn a_limit_on_memory_changes_no_setting_of_a_task() {
    let (_dir, root) = large_project();
    let tasks = "[tasks.shown]\nrun = \"echo is ${MALLOC_ARENA_MAX-unset} ${MIMALLOC_ARENA_RESERVE-unset}\"\n";
    std::fs::write(root.join("rasp.toml"), tasks).unwrap();
    let output = with_limit(&root, 4096, &["run", "shown"]);
    let text = printed(&output);
    assert_eq!(output.status.code(), Some(0), "{text}");
    assert!(text.contains("is unset unset"), "{text}");
}

#[test]
fn the_linter_for_editors_names_the_threads_it_could_not_start() {
    let (_dir, root) = large_project();
    let output = without_threads(&root, &["lint", "--lsp"]);
    let text = printed(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    let cause = "cannot start the threads that check files: ";
    assert_eq!(text.matches(cause).count(), 1, "{text}");
}

#[test]
fn a_download_is_named_when_no_thread_can_look_for_its_host() {
    let (_dir, root) = project(true);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["doctor", "update"])
        .env("RUST_MIN_STACK", LARGER_THAN_MEMORY)
        .env("RASP_CACHE_DIR", root.join(".cache"))
        .env("HTTPS_PROXY", "http://127.0.0.1:9")
        .env("https_proxy", "http://127.0.0.1:9")
        .env("PATH", "")
        .current_dir(&root)
        .output()
        .unwrap();
    let text = printed(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert!(!text.contains("panicked"), "{text}");
    assert!(text.contains("cannot fetch the pack index"), "{text}");
}

#[test]
fn ruby_is_formatted_without_other_threads_when_rubocop_is_installed() {
    use std::os::unix::fs::PermissionsExt as _;

    let (_dir, root) = project(true);
    std::fs::write(root.join("app.rb"), "x=1\n").unwrap();
    let programs = tempfile::tempdir().unwrap();
    let rubocop = programs.path().join("rubocop");
    std::fs::write(&rubocop, "#!/bin/sh\necho 1.80.0\n").unwrap();
    std::fs::set_permissions(&rubocop, std::fs::Permissions::from_mode(0o755)).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "."])
        .env_remove("CI")
        .env_remove("GITHUB_ACTIONS")
        .env("RUST_MIN_STACK", LARGER_THAN_MEMORY)
        .env("PATH", programs.path())
        .current_dir(&root)
        .output()
        .unwrap();
    let text = printed(&output);
    assert_eq!(output.status.code(), Some(0), "{text}");
    assert_eq!(
        std::fs::read_to_string(root.join("app.rb")).unwrap(),
        "x = 1\n",
        "{text}"
    );
}
