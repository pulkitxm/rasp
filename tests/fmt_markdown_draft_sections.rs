#![cfg(feature = "js")]

use std::io::Write as _;
use std::process::{Command, Stdio};

const DRAFT: &str = "---
title: A

--- abstract

Text.

--- middle

# One

--- back
";

const FORMATTED: &str = "---
title: A
--- abstract

Text.

--- middle

# One

--- back
";

fn format(text: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--stdin-filepath", "a.md"])
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(0));
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn the_section_name_after_the_front_matter_of_a_draft_stays_on_its_line() {
    assert_eq!(format(DRAFT), FORMATTED);
    assert_eq!(format(FORMATTED), FORMATTED);
}

#[test]
fn another_word_after_the_dashes_ends_no_front_matter() {
    let text = "***\n\ntext\n--- other\nmore\n";
    assert_eq!(format("---\ntext\n--- other\nmore\n"), text);
    assert_eq!(format(text), text);
}
