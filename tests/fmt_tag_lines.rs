#![allow(clippy::unwrap_used, reason = "a failed step should stop the test")]

use std::path::Path;
use std::process::Command;

const TAILS: &[&str] = &[
    "- > [a]:\n</b>\n|-|\n</b>\n  a\n</b>\n [a]:\n</b>\n",
    "> [a]:\n<br>\nword\n> more\n<br>\n",
    "- [a]: b\n text\n<br>\n<br>\n",
    ">> [a]: b\n> text\n<br>\n<br>\n",
    "</b>\na\n  <br>\n> |-|\n<br>\n",
    "</b>\n  [a]:\n<br>\n> |-|\n> a\n</b>\n",
    "\n> - [a]: b\n> |-|\n<br>\n</b>\n",
    "\n> [a]: b\na\n<br>\n> > a\n<br>\n",
    "> > [a]: b\n> a\n> <br>\n<br>\n",
];

fn rasp(root: &Path, args: &[&str]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stderr).into_owned();
    (output.status.code(), text)
}

fn formatted(files: &[(String, String)]) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (name, text) in files {
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    for args in [&["fmt"][..], &["fmt", "--check"]] {
        let (code, text) = rasp(dir.path(), args);
        assert_eq!(code, Some(0), "{args:?}: {text}");
    }
    let read = |(name, _): &(String, String)| std::fs::read_to_string(dir.path().join(name));
    files.iter().map(|file| read(file).unwrap()).collect()
}

#[test]
fn many_tag_lines_in_a_long_file_are_formatted_like_in_a_short_one() {
    let long = "Some words of ordinary text that take a while to read.\n".repeat(4_000);
    let documents = |before: &str| -> Vec<(String, String)> {
        let tags = "> x\n<br>\n".repeat(30);
        TAILS
            .iter()
            .enumerate()
            .map(|(at, tail)| (format!("{at}.md"), format!("{before}\n{tags}{tail}")))
            .collect()
    };
    let short = formatted(&documents("Some words.\n"));
    for (at, (one, other)) in short.iter().zip(formatted(&documents(&long))).enumerate() {
        let one = one.strip_prefix("Some words.\n").unwrap();
        let other = other.strip_prefix(long.as_str()).unwrap();
        assert_eq!(other, one, "{:?}", TAILS.get(at));
    }
}
