#![cfg(feature = "js")]

use std::io::Write as _;
use std::process::{Command, Stdio};

fn format(text: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--stdin-filepath", "a.yaml"])
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{text:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn colons_at_the_end_of_a_flow_entry_are_kept() {
    for (source, expected) in [
        ("a: [1.2.3.4, 001:db8::]\n", "a: [1.2.3.4, 001:db8::]\n"),
        ("a: [fe80::, b]\n", "a: [fe80::, b]\n"),
        ("a: {x::, b: 1}\n", "a: { x::, b: 1 }\n"),
        ("a: [? b::]\n", "a: [b::]\n"),
        ("a: [&x b::]\n", "a: [&x b::]\n"),
        ("a: [b:]\n", "a: [? b]\n"),
        ("a: [b:: c]\n", "a: [b:: c]\n"),
        ("a: [b::  , c:: ]\n", "a: [b:: , c:: ]\n"),
        ("a: {b: 1, c:: }\n", "a: { b: 1, c:: }\n"),
    ] {
        assert_eq!(format(source), expected, "{source:?}");
        assert_eq!(format(expected), expected);
    }
}

#[test]
fn a_comment_between_a_key_and_its_empty_value_does_not_stop_rasp() {
    for (source, expected) in [
        (
            "  k0:\n    ? k2\n    # c\n    : \n",
            "k0:\n  ? k2\n  # c\n  :\n",
        ),
        ("    ?\n     #\n    :\n", "?\n  #\n:\n"),
        ("?\n# c\n:\n", "?\n# c\n:\n"),
        (
            "? a\n  # inside\n# outside\n:\nb: 1\n",
            "? a\n  # inside\n# outside\n:\nb: 1\n",
        ),
    ] {
        assert_eq!(format(source), expected, "{source:?}");
        assert_eq!(format(expected), expected);
    }
}

#[test]
fn a_comment_after_a_key_that_is_a_block_scalar_does_not_become_its_text() {
    for (source, expected) in [
        (
            "? |-\n    a\n  # note\n:\nb: 1\n",
            "? |-\n  a\n# note\n:\nb: 1\n",
        ),
        (
            "? |\n    a\n  # note\n: v\nb: 1\n",
            "? |\n  a\n# note\n: v\nb: 1\n",
        ),
        (
            "? |\n    a\n  # note\n: # more\nb: 1\n",
            "? |\n  a\n# note\n: # more\nb: 1\n",
        ),
        ("? |\n  a\n: # e\nb: 1\n", "? |\n  a\n: # e\nb: 1\n"),
        ("? |\n  a\n# x\n", "? |\n  a\n# x\n"),
        ("? |-\n  a\n:\n  # post\n", "? |-\n  a\n:\n  # post\n"),
        (
            "? | # head\n  a\n: # e\nb: 1\n",
            "? | # head\n  a\n: # e\nb: 1\n",
        ),
        ("? - |\n    a\n  # n\n: b\n", "? - |\n    a\n# n\n: b\n"),
    ] {
        assert_eq!(format(source), expected, "{source:?}");
        assert_eq!(format(expected), expected);
    }
}

#[test]
fn an_entry_with_an_empty_key_stays_an_entry_of_its_own() {
    for (source, expected) in [
        ("? |\n  a\n?\nb: 1\n", "? |\n  a\n?\nb: 1\n"),
        ("? k0 # c\n?\n", "? k0 # c\n?\n"),
        ("? |2\n  a\n?\n: b\n", "? |2\n  a\n?\n: b\n"),
        ("? a\n?   # c\n", "a:\n? # c\n"),
        ("? a\n# c\n:\n?\n", "? a\n# c\n:\n?\n"),
        (
            "# prettier-ignore\n? a\n?\n: b\n",
            "# prettier-ignore\n? a\n?\n: b\n",
        ),
        ("\u{feff}?\n: b\n", "\u{feff}?\n: b\n"),
        ("? |+\n  a\n:\n\nb: 1\n", "? |+\n  a\n:\n\nb: 1\n"),
        (": b\n", ": b\n"),
    ] {
        assert_eq!(format(source), expected, "{source:?}");
        assert_eq!(format(expected), expected);
    }
}
