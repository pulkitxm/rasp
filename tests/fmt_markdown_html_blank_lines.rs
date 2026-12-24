#![cfg(feature = "js")]

#[path = "support/reference.rs"]
mod reference;

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use reference::official;

const SOURCES: &[&str] = &[
    "- a\n  <!--\n  text\n  \n  more\n  --> tail\n",
    "- a\n  <!--\n  text\n\n  more\n  --> tail\n",
    "- a\n  - b\n    <!--\n    text\n\n    more\n    --> tail\n",
    "> <!--\n> text\n>\n> more\n> --> tail\n",
    "> - a\n>   <!--\n>   text\n>\n>   more\n>   --> tail\n",
    "- a\n  <!--\n  text\n  \n  more\n  -->\n",
];

fn format_stdin(program: &Path, prefix: &[&str], text: &str) -> Output {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap_or_else(|error| panic!("{error}"));
    let mut child = Command::new(program)
        .args(prefix)
        .args(["--stdin-filepath", "guide.md"])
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

fn formatted(program: &Path, prefix: &[&str], text: &str) -> String {
    let output = format_stdin(program, prefix, text);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{} refused {text:?}: {}",
        program.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn blank_lines_in_html_blocks_inside_containers_match_prettier_and_stay_put() {
    let Some(prettier) = official("RASP_PARITY_PRETTIER", "prettier") else {
        return;
    };
    let rasp = PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    for source in SOURCES {
        let once = formatted(&rasp, &["fmt"], source);
        assert_eq!(once, formatted(&prettier, &[], source), "{source:?}");
        assert_eq!(
            formatted(&rasp, &["fmt"], &once),
            once,
            "second pass of {source:?}"
        );
    }
}
