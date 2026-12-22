#![cfg(feature = "js")]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const BLOCKS: &str = r#"a {
  grid-template-columns: 1fr
    /* one */
    2fr;
  grid-template-areas: "a b" /* one */
    "c d";
  grid-template-areas: "a b"
    /* one */ "c d";
  grid-template-areas: "a b" /* one */ "c d";
  grid-template-columns: 1fr 2fr;
}
"#;

const LINES: &str = r#"a {
  grid-template-areas: "a b"
    // one
    "c d";
  grid-template-columns: 1fr // one
    2fr;
}
"#;

const LEADING: &str = r#"a {
  grid-template-columns:
    // one
    minmax(0, 1fr)
    // two
    2fr;
  grid-template-areas: // one
    "a b"
    "c d";
  grid-template-columns:
    // one
    1fr;
}
"#;

fn prettier() -> PathBuf {
    if let Some(path) = std::env::var_os("RASP_PARITY_PRETTIER") {
        return PathBuf::from(path);
    }
    let names: &[&str] = if cfg!(windows) {
        &["prettier.cmd", "prettier.exe"]
    } else {
        &["prettier"]
    };
    std::env::var_os("PATH")
        .map_or_default(|paths| {
            std::env::split_paths(&paths)
                .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
                .collect::<Vec<_>>()
        })
        .into_iter()
        .find(|path| path.is_file())
        .unwrap_or_else(|| panic!("prettier must be installed to run the parity tests"))
}

fn format_stdin(program: &Path, prefix: &[&str], name: &str, text: &str) -> Output {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap_or_else(|error| panic!("{error}"));
    let mut child = Command::new(program)
        .args(prefix)
        .args(["--stdin-filepath", name])
        .current_dir(root)
        .env("NO_COLOR", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("{}: {error}", program.display()));
    child
        .stdin
        .take()
        .unwrap_or_else(|| panic!("no stdin"))
        .write_all(text.as_bytes())
        .unwrap_or_else(|error| panic!("{error}"));
    child
        .wait_with_output()
        .unwrap_or_else(|error| panic!("{error}"))
}

fn assert_matches_prettier(name: &str, text: &str) {
    let prettier = prettier();
    let rasp = PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    let expected = format_stdin(&prettier, &[], name, text);
    assert_eq!(
        expected.status.code(),
        Some(0),
        "prettier refused {name}: {}",
        String::from_utf8_lossy(&expected.stderr)
    );
    let actual = format_stdin(&rasp, &["fmt"], name, text);
    assert_eq!(
        actual.status.code(),
        Some(0),
        "rasp refused {name}: {}",
        String::from_utf8_lossy(&actual.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&actual.stdout),
        String::from_utf8_lossy(&expected.stdout)
    );
}

#[test]
fn a_comment_between_grid_rows_counts_as_a_row() {
    assert_matches_prettier("blocks.css", BLOCKS);
    assert_matches_prettier("blocks.scss", BLOCKS);
    assert_matches_prettier("blocks.less", BLOCKS);
    assert_matches_prettier("lines.scss", LINES);
    assert_matches_prettier("lines.less", LINES);
}

#[test]
fn an_scss_comment_before_grid_rows_is_followed_by_an_empty_line() {
    assert_matches_prettier("leading.scss", LEADING);
}

#[test]
fn formatting_again_changes_nothing() {
    let rasp = PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    for (name, text) in [
        ("blocks.css", BLOCKS),
        ("blocks.scss", BLOCKS),
        ("blocks.less", BLOCKS),
        ("lines.scss", LINES),
        ("lines.less", LINES),
        ("leading.scss", LEADING),
    ] {
        let once = format_stdin(&rasp, &["fmt"], name, text).stdout;
        let once = String::from_utf8_lossy(&once);
        let twice = format_stdin(&rasp, &["fmt"], name, &once).stdout;
        assert_eq!(String::from_utf8_lossy(&twice), once);
    }
}
