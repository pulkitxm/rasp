#![cfg(target_os = "linux")]

use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt as _;
use std::path::Path;
use std::process::Command;

const FILES: &[(&str, &str)] = &[
    ("js", "debugger;\n"),
    ("mjs", "debugger;\n"),
    ("ts", "let a: number = 1;\ndebugger;\n"),
    ("tsx", "export const a: number = 1;\ndebugger;\n"),
    ("vue", "<script>\ndebugger;\n</script>\n"),
    ("py", "import os\n"),
    ("sql", "SELECT a from b;\n"),
];

fn name(stem: &[u8], ext: &str) -> OsString {
    let mut name = stem.to_vec();
    name.push(b'.');
    name.extend_from_slice(ext.as_bytes());
    OsString::from_vec(name)
}

fn project(stem: &[u8]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (ext, text) in FILES {
        std::fs::write(dir.path().join(name(stem, ext)), text).unwrap();
    }
    dir
}

fn is_time(word: &str) -> bool {
    word.strip_suffix('s').is_some_and(|number| {
        let number = number.trim_end_matches(['m', '\u{b5}']);
        number.starts_with(|first: char| first.is_ascii_digit()) && number.parse::<f64>().is_ok()
    })
}

fn rasp(root: &Path, cache: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("HOME", cache)
        .env("XDG_CONFIG_HOME", cache)
        .env("RASP_CACHE_DIR", cache)
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    let mut lines: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| {
            let words = line.split(' ').filter(|word| !is_time(word));
            words.collect::<Vec<_>>().join(" ")
        })
        .collect();
    lines.sort_unstable();
    format!("{:?}\n{}", output.status.code(), lines.join("\n"))
}

#[test]
fn a_file_is_linted_whatever_the_bytes_of_its_name() {
    let plain = project("n\u{fffd}".as_bytes());
    let raw = project(b"n\xff");
    let cache = tempfile::tempdir().unwrap();
    let args = ["lint", "--output-format", "concise"];
    let expected = rasp(plain.path(), cache.path(), &args);
    for (ext, _) in FILES {
        assert!(expected.contains(&format!(".{ext}:")), "{ext}: {expected}");
    }
    for _ in 0..3 {
        assert_eq!(rasp(raw.path(), cache.path(), &args), expected);
    }
}

#[test]
fn two_names_that_look_the_same_keep_their_own_findings() {
    let dir = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for clean in [&b"n\xfe"[..], "n\u{fffd}".as_bytes()] {
        std::fs::write(dir.path().join(name(clean, "sql")), "SELECT a FROM b;\n").unwrap();
    }
    std::fs::write(dir.path().join(name(b"n\xff", "sql")), "SELECT a from b;\n").unwrap();
    for _ in 0..3 {
        let lint = rasp(
            dir.path(),
            cache.path(),
            &["lint", "--output-format", "concise"],
        );
        assert_eq!(lint.matches("CP01").count(), 1, "{lint}");
        let fmt = rasp(dir.path(), cache.path(), &["fmt", "--check"]);
        assert_eq!(fmt.matches("would reformat").count(), 1, "{fmt}");
    }
}

#[test]
fn a_name_that_is_not_utf8_is_spelled_too() {
    let dir = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::write(
        dir.path()
            .join(name(&[&b"rec"[..], b"ieve\xff"].concat(), "txt")),
        "a\n",
    )
    .unwrap();
    let spell = rasp(dir.path(), cache.path(), &["spell"]);
    assert!(spell.contains("receive"), "{spell}");
}

#[test]
fn a_script_with_such_a_name_is_reported_and_the_others_are_linted() {
    let dir = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for stem in [&b"plain"[..], b"n\xff"] {
        let script = dir.path().join(name(stem, "sh"));
        std::fs::write(script, "#!/bin/sh\necho $1\n").unwrap();
    }
    let folder = dir.path().join(name(b"d\xff", "d"));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("Makefile"), "a:\n\techo $$b\n").unwrap();
    for _ in 0..3 {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--output-format", "concise"])
            .current_dir(dir.path())
            .env("RASP_CACHE_DIR", cache.path())
            .env_remove("RASP_SHELLCHECK")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stdout.contains("plain.sh:2:6"), "{stdout}{stderr}");
        assert!(
            stdout.contains("d\u{fffd}.d/Makefile:2:7"),
            "{stdout}{stderr}"
        );
        assert_eq!(output.status.code(), Some(2), "{stdout}{stderr}");
        assert!(
            stderr.contains("cannot read n\u{fffd}.sh")
                && stderr.contains("not valid UTF-8; rename it, or exclude it"),
            "{stdout}{stderr}"
        );
    }
}

#[test]
fn a_terraform_file_with_such_a_name_is_linted() {
    let dir = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    let file = dir.path().join(name(b"n\xff", "tf"));
    std::fs::write(file, "variable \"unused\" {}\n").unwrap();
    for _ in 0..2 {
        let lint = rasp(
            dir.path(),
            cache.path(),
            &["lint", "--output-format", "concise"],
        );
        assert!(lint.contains("terraform_unused_declarations"), "{lint}");
    }
}

#[test]
fn a_file_named_on_the_command_line_is_the_only_one_linted() {
    let dir = project(b"n\xff");
    let cache = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("other.sql"), "SELECT a from b;\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "concise"])
        .arg(name(b"n\xff", "sql"))
        .current_dir(dir.path())
        .env("RASP_CACHE_DIR", cache.path())
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("n\u{fffd}.sql:1:10"), "{stdout}");
    assert!(!stdout.contains("other.sql"), "{stdout}");
}

#[test]
fn a_test_file_is_known_as_one_whatever_its_name() {
    let cache = tempfile::tempdir().unwrap();
    let config = r#"{ "plugins": ["vitest"], "rules": { "vitest/no-focused-tests": "error" } }"#;
    let results = ["n\u{fffd}".as_bytes(), b"n\xff"].map(|stem| {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        std::fs::write(dir.path().join(".oxlintrc.json"), config).unwrap();
        std::fs::write(
            dir.path().join(name(stem, "test.ts")),
            "it.only('a', () => {});\n",
        )
        .unwrap();
        rasp(
            dir.path(),
            cache.path(),
            &["lint", "--output-format", "concise"],
        )
    });
    assert!(results[0].contains("no-focused-tests"), "{}", results[0]);
    assert_eq!(results[0], results[1]);
}

#[test]
fn dead_code_is_the_same_whatever_the_bytes_of_the_names() {
    let cache = tempfile::tempdir().unwrap();
    let results = ["n\u{fffd}".as_bytes(), b"n\xff"].map(|stem| {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::write(root.join("package.json"), r#"{ "main": "index.ts" }"#).unwrap();
        std::fs::write(root.join("index.ts"), "export const a = 1;\n").unwrap();
        std::fs::write(
            root.join(name(stem, "ts")),
            "export enum Unused { A }\nlet b = <number>1;\n",
        )
        .unwrap();
        std::fs::write(root.join(name(stem, "d.ts")), "declare const c: number;\n").unwrap();
        rasp(root, cache.path(), &["deadcode"])
    });
    assert!(results[0].contains(".ts"), "{}", results[0]);
    assert_eq!(results[0], results[1]);
}

#[test]
fn kotlin_and_java_files_with_such_a_name_are_formatted() {
    let dir = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (ext, before, after) in [
        ("kt", "fun  a() = 1\n", "fun a() = 1\n"),
        ("java", "class  A {}\n", "class A {}\n"),
    ] {
        let file = dir.path().join(name(b"n\xff", ext));
        std::fs::write(&file, before).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", "."])
            .current_dir(dir.path())
            .env("HOME", cache.path())
            .env("RASP_CACHE_DIR", cache.path())
            .env("RASP_JAVA", "/bin/false")
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stderr}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), after, "{stderr}");
    }
}

#[test]
fn a_swift_file_in_such_a_folder_follows_the_settings_there() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for folder in [&b"plain"[..], b"n\xff"] {
        let folder = dir.path().join(OsString::from_vec(folder.to_vec()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("a.swift"), "let b = a as! Int\n").unwrap();
        std::fs::write(
            folder.join(".swiftlint.yml"),
            "disabled_rules: [force_cast]\n",
        )
        .unwrap();
    }
    let cache = tempfile::tempdir().unwrap();
    for _ in 0..2 {
        let found = rasp(dir.path(), cache.path(), &["lint"]);
        assert!(!found.contains("force_cast"), "{found}");
    }
}
