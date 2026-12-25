use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

const MESSY: &str = "fun  main( ){println(\"a\")}\n";
const TIDY: &str = "fun main() {\n    println(\"a\")\n}\n";
const LATIN: &[u8] = b"val a=\"\xe9\"\n";

struct Project {
    root: PathBuf,
    _dir: tempfile::TempDir,
}

impl Project {
    fn new(files: &[(&str, &[u8])]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        for (name, text) in files {
            std::fs::write(root.join(name), text).unwrap();
        }
        Self { root, _dir: dir }
    }

    fn rasp(&self, args: &[&str]) -> (Option<i32>, String) {
        let Output {
            status,
            stdout,
            stderr,
        } = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(&self.root)
            .env("RASP_CACHE_DIR", self.root.join(".git/cache"))
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&stdout) + String::from_utf8_lossy(&stderr);
        (status.code(), text.into_owned())
    }

    fn read(&self, name: impl AsRef<Path>) -> Vec<u8> {
        std::fs::read(self.root.join(name)).unwrap()
    }
}

#[test]
fn a_file_in_another_encoding_does_not_stop_the_fixes() {
    let project = Project::new(&[
        ("A.kt", MESSY.as_bytes()),
        ("Latin.kt", LATIN),
        ("Main.kt", MESSY.as_bytes()),
    ]);
    let (_, text) = project.rasp(&["lint", "--fix", "."]);
    assert!(text.contains("✗ incomplete"), "{text}");
    assert_eq!(text.matches("Latin.kt").count(), 1, "{text}");
    for path in ["Latin.kt", "."] {
        let (code, text) = project.rasp(&["lint", path]);
        assert_eq!(code, Some(2), "{path}: {text}");
        assert!(text.contains("could not lint Latin.kt"), "{text}");
    }
    assert_eq!(project.read("A.kt"), TIDY.as_bytes(), "{text}");
    assert_eq!(project.read("Main.kt"), TIDY.as_bytes(), "{text}");
    assert_eq!(project.read("Latin.kt"), LATIN);
}

#[test]
fn a_file_over_the_memory_limit_is_named_and_the_others_are_done() {
    let large = "val a=1\n".repeat(20_000);
    let files: &[(&str, &[u8])] = &[
        ("rasp.toml", b"[limits]\nmemory = 1\n"),
        ("Large.kt", large.as_bytes()),
        ("Main.kt", MESSY.as_bytes()),
    ];
    let reason = "ktlint used more than 1 MiB of memory";
    let project = Project::new(files);
    let (code, text) = project.rasp(&["fmt", "--check", "."]);
    assert_eq!(code, Some(2), "{text}");
    let (code, text) = project.rasp(&["fmt", "."]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains(&format!("Large.kt  {reason}")), "{text}");
    assert_eq!(project.read("Main.kt"), TIDY.as_bytes(), "{text}");
    assert_eq!(project.read("Large.kt"), large.as_bytes());
    let project = Project::new(files);
    for args in [["lint", "."].as_slice(), &["lint", "--fix", "."]] {
        let (code, text) = project.rasp(args);
        assert_eq!(code, Some(2), "{text}");
        assert!(text.contains("✗ incomplete"), "{text}");
        assert!(text.contains("Large.kt"), "{text}");
        assert!(text.contains(reason), "{text}");
    }
    assert_eq!(project.read("Main.kt"), TIDY.as_bytes());
    assert_eq!(project.read("Large.kt"), large.as_bytes());
}

#[test]
fn a_file_over_the_time_limit_is_named_and_the_others_are_done() {
    let large = "fun  main( ){println(\"a\")}\n".repeat(150_000);
    let files: &[(&str, &[u8])] = &[
        ("rasp.toml", b"[limits]\ntimeout = 1\n"),
        ("Large.kt", large.as_bytes()),
        ("Main.kt", MESSY.as_bytes()),
    ];
    let reason = "ktlint timed out after 1s";
    let project = Project::new(files);
    for args in [
        ["fmt", "--check", "."].as_slice(),
        &["lint", "."],
        &["lint", "--fix", "."],
        &["fmt", "."],
    ] {
        let started = Instant::now();
        let (code, text) = project.rasp(args);
        assert_eq!(code, Some(2), "{args:?}: {text}");
        assert!(text.contains("Large.kt"), "{args:?}: {text}");
        assert!(text.contains(reason), "{args:?}: {text}");
        assert!(started.elapsed() < Duration::from_secs(30), "{args:?}");
    }
    assert_eq!(project.read("Main.kt"), TIDY.as_bytes());
    assert_eq!(project.read("Large.kt"), large.as_bytes());
}

#[test]
fn a_file_that_is_nested_too_deeply_is_not_called_invalid() {
    let deep = format!("val a = {}1{}\n", "(".repeat(5000), ")".repeat(5000));
    let project = Project::new(&[("Deep.kt", deep.as_bytes()), ("Main.kt", MESSY.as_bytes())]);
    for _ in 0..2 {
        let (code, text) = project.rasp(&["lint", "."]);
        assert_eq!(code, Some(2), "{text}");
        assert!(text.contains("could not lint Deep.kt"), "{text}");
        assert!(text.contains("nested too deeply"), "{text}");
        assert!(!text.contains("Not a valid"), "{text}");
    }
    for args in [
        &["fmt", "--check", "."][..],
        &["lint", "--fix", "."],
        &["fmt", "."],
    ] {
        let (code, text) = project.rasp(args);
        assert_eq!(code, Some(2), "{args:?}: {text}");
        assert!(text.contains("Deep.kt"), "{args:?}: {text}");
        assert!(text.contains("nested too deeply"), "{args:?}: {text}");
    }
    assert_eq!(project.read("Deep.kt"), deep.as_bytes());
}

#[test]
fn a_rule_that_crashes_is_named_and_the_other_rules_still_run() {
    let source = "fun a() {\n    if (b)\n        //\n    else c( )\n    val  d = 1\n}\n";
    let project = Project::new(&[("Crash.kt", source.as_bytes())]);
    for _ in 0..2 {
        let (code, text) = project.rasp(&["lint", "."]);
        assert_eq!(code, Some(2), "{text}");
        assert!(text.contains("standard/no-multi-spaces"), "{text}");
        assert!(text.contains("could not lint Crash.kt"), "{text}");
        assert!(text.contains("multiline-if-else"), "{text}");
    }
    let (code, text) = project.rasp(&["fmt", "."]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("multiline-if-else"), "{text}");
    assert_eq!(project.read("Crash.kt"), source.as_bytes());
}

#[test]
fn a_fix_over_the_limit_is_named_although_the_lint_is_not() {
    let source = "val  a=1\n".repeat(6000);
    let mut named = false;
    for memory in (1..64).step_by(3) {
        let config = format!("[limits]\nmemory = {memory}\n");
        let project = Project::new(&[
            ("rasp.toml", config.as_bytes()),
            ("Main.kt", source.as_bytes()),
        ]);
        let (code, text) = project.rasp(&["lint", "--fix", "."]);
        let is_fixed = project.read("Main.kt") != source.as_bytes();
        let is_named = text.contains("could not fix its files: Main.kt: ktlint used more than");
        assert!(is_fixed != is_named, "{memory} {code:?}: {text}");
        assert_eq!(code == Some(2), is_named, "{memory} {code:?}: {text}");
        if is_fixed {
            break;
        }
        named = true;
    }
    assert!(named);
}

#[test]
fn an_unreadable_config_is_named_once() {
    let project = Project::new(&[
        (".editorconfig", b"[*.kt]\nindent_size\n"),
        ("A.kt", MESSY.as_bytes()),
        ("B.kt", MESSY.as_bytes()),
        ("C.kt", MESSY.as_bytes()),
    ]);
    let (code, text) = project.rasp(&["fmt", "."]);
    assert_eq!(code, Some(2), "{text}");
    assert_eq!(text.matches(".editorconfig").count(), 1, "{text}");
    for args in [&["lint", "."][..], &["lint", "--fix", "."]] {
        let (code, text) = project.rasp(args);
        assert_eq!(code, Some(2), "{args:?}: {text}");
        assert!(text.contains("✗ incomplete"), "{text}");
        assert!(text.contains("could not lint A.kt"), "{text}");
    }
    assert_eq!(project.read("A.kt"), MESSY.as_bytes());
}
