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
fn a_line_of_dashes_before_the_section_name_ends_the_front_matter() {
    assert_eq!(
        format("---\na:   b\n---\n\n--- abstract\n\nText.\n"),
        "---\na: b\n---\n\n--- abstract\n\nText.\n"
    );
    assert_eq!(
        format("---\na:   b\n--- note_One\nText.\n"),
        "---\na: b\n--- note_One\n\nText.\n"
    );
}

#[test]
fn a_page_that_opens_with_a_rule_is_no_draft() {
    let page = "---\n\nSome prose.\n\n--- back\n";
    assert_eq!(format(page), "***\n\nSome prose.\n\n--- back\n");
}
