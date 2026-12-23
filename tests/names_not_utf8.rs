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
        .filter(|line| !line.contains(" errors, "))
        .map(str::to_owned)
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
    std::fs::write(dir.path().join(name(b"n\xfe", "sql")), "SELECT a FROM b;\n").unwrap();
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
    std::fs::write(dir.path().join(name(b"recieve\xff", "txt")), "a\n").unwrap();
    let spell = rasp(dir.path(), cache.path(), &["spell"]);
    assert!(spell.contains("receive"), "{spell}");
}
