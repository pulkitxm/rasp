#![cfg(feature = "js")]

use std::path::Path;
use std::process::{Command, Output};

fn fmt(folder: &Path, file: &str, text: &str) -> (Output, String) {
    let path = folder.join(file);
    std::fs::write(&path, text).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--no-cache", file])
        .current_dir(folder)
        .output()
        .unwrap();
    (output, std::fs::read_to_string(&path).unwrap())
}

fn assert_formats(file: &str, cases: &[(&str, &str)]) {
    let folder = tempfile::tempdir().unwrap();
    for (source, expected) in cases {
        for (source, expected) in [
            ((*source).to_owned(), *expected),
            (source.replace('\n', "\r\n"), *expected),
            ((*expected).to_owned(), *expected),
        ] {
            let (output, written) = fmt(folder.path(), file, &source);
            assert!(output.status.success(), "{source:?}\n{output:?}");
            assert_eq!(written, expected, "{source:?}");
        }
    }
}

#[test]
fn an_empty_key_keeps_its_question_mark() {
    assert_formats(
        "a.yaml",
        &[
            ("?   \n:   b\n", "?\n: b\n"),
            ("a:\n    ?\n    : b\n", "a:\n  ?\n  : b\n"),
            ("a:\n ? #", "a:\n  ? #\n"),
            ("?  # c\n:  b\n", "? # c\n: b\n"),
            ("?\n# c\n:  b\n", "?\n# c\n: b\n"),
            ("? # d\n# c\n:  b\n", "? # d\n# c\n: b\n"),
            ("- ?\n- ?   # c\n- a\n", "- ?\n- ? # c\n- a\n"),
            ("?\n:  a: b\n   c: d\n", "?\n: a: b\n  c: d\n"),
            ("{? : b}\n", "{ ? : b }\n"),
            ("[? : b]\n", "[? : b]\n"),
            ("?\n?  a\n", "?\na:\n"),
            (":   b\n", ": b\n"),
        ],
    );
}

#[test]
fn a_key_over_several_lines_never_turns_into_another_one() {
    assert_formats(
        "a.yaml",
        &[
            ("{?C\n  t: 1}\n", "{\n  ?C\n  t: 1,\n}\n"),
            ("{x\n:: []}\n", "{\n  x\n  :: [],\n}\n"),
            (
                "a:\n - {?x\n  y: 1}\n",
                "a:\n  - {\n      ?x\n      y: 1,\n    }\n",
            ),
            (
                "a:\n b:\n  - {?x\n\n   y: 1, c: d}\n",
                "a:\n  b:\n    - {\n        ?x\n\n        y: 1,\n        c: d,\n      }\n",
            ),
            ("{?C\n  t: # c\n  1}\n", "{\n  ?C\n  t: # c\n    1,\n}\n"),
            ("{?C\n  t # c\n  :  1}\n", "{\n  ?C\n  t: # c\n    1,\n}\n"),
            ("{C\n  t: 1}\n", "{\n  ? C\n    t\n  : 1,\n}\n"),
        ],
    );
}

#[test]
fn a_comment_below_a_key_of_several_lines_stays_out_of_it() {
    assert_formats(
        "a.yaml",
        &[
            ("? |\n k\n# c", "? |\n  k\n# c\n"),
            (
                "a:\n  ? |\n    k\n  # c\n  b:  1\n",
                "a:\n  ? |\n    k\n  # c\n  b: 1\n",
            ),
            ("- ? >\n    k\n# c\n-  b\n", "- ? >\n    k\n# c\n- b\n"),
            ("? - |\n    k\n# c\nb:  1\n", "? - |\n    k\n# c\nb: 1\n"),
            ("? a: |\n    k\n# c\nb:  1\n", "? a: |\n    k\n# c\nb: 1\n"),
        ],
    );
}

#[test]
fn a_colon_that_ends_a_key_or_an_alias_stays_what_it_is() {
    assert_formats(
        "a.yaml",
        &[
            ("!!set\n::", "!!set\n::\n"),
            ("!!set\n? a\n? b\n", "!!set\n? a\n? b\n"),
            ("a:  &b c\nd:\n  *b\n", "a: &b c\nd: *b\n"),
            ("a:  &b c\nd:\n  *b :\n", "a: &b c\nd:\n  *b :\n"),
        ],
    );
    let folder = tempfile::tempdir().unwrap();
    let source = "a:  &b c\nd:\n  *b:\n";
    let (output, written) = fmt(folder.path(), "a.yaml", source);
    assert!(!output.status.success(), "{output:?}");
    assert_eq!(written, source);
}

#[test]
fn a_second_byte_order_mark_stays() {
    assert_formats(
        "a.yaml",
        &[
            ("\u{feff}\u{feff}a:   b\n", "\u{feff}\u{feff}a: b\n"),
            ("\u{feff}a:   b\n", "\u{feff}a: b\n"),
            (" \u{feff}-\n b\n", "--- \u{feff}-\nb\n"),
            ("---  \u{feff}\n", "--- \u{feff}\n"),
            (" --- \u{2028}\n", " --- \u{2028}\n"),
            ("a: |\n    \u{feff}b\n", "a: |\n  \u{feff}b\n"),
            ("a:  b\n---\n\u{feff}c: d\n", "a: b\n---\n\u{feff}c: d\n"),
        ],
    );
    let folder = tempfile::tempdir().unwrap();
    for source in [
        " \u{feff}a:  b\n",
        "---\n \u{feff}a:  b\n",
        "# c\n \u{feff}-\n b\n",
        "\r\u{feff}",
        "# c\n\u{feff}\n",
    ] {
        let (output, written) = fmt(folder.path(), "a.yaml", source);
        assert!(!output.status.success(), "{source:?}\n{output:?}");
        assert_eq!(written, source);
        let shown = String::from_utf8_lossy(&output.stderr).into_owned();
        let shown = format!("{shown}{}", String::from_utf8_lossy(&output.stdout));
        assert!(shown.contains("byte order mark"), "{shown}");
    }
}

#[test]
fn a_toml_key_of_two_numbers_may_start_with_a_zero() {
    assert_formats(
        "a.toml",
        &[
            ("[0.1]\na  = 1\n", "[0.1]\na = 1\n"),
            ("v  = { 0.1 = 0.5 }\n", "v = { 0.1 = 0.5 }\n"),
            (
                "v  = { 0.1 = 0.5, a = [0.5, { 0.2.0 = -0.5 }] }\nw = 0.5\n",
                "v = { 0.1 = 0.5, a = [0.5, { 0.2.0 = -0.5 }] }\nw = 0.5\n",
            ),
            ("[ 0\t.0 ]\n", "[0.0]\n"),
            ("[versions.0.10]\na  = 1\n", "[versions.0.10]\na = 1\n"),
            ("[[00.0]]\n0.1  = 2\n", "[[00.0]]\n0.1 = 2\n"),
        ],
    );
    let folder = tempfile::tempdir().unwrap();
    for source in [
        "v  = { 0.1 = 00.5 }\n",
        "a  = 00.5\n",
        "0.1  = 00.5\n",
        "[0.1\n",
        "[[0.1]\n",
    ] {
        let (output, written) = fmt(folder.path(), "a.toml", source);
        assert!(!output.status.success(), "{source:?}\n{output:?}");
        assert_eq!(written, source);
    }
}

#[test]
fn a_directive_keeps_both_of_its_signs() {
    assert_formats("a.yaml", &[("%%a b\n---\nc:  d\n", "%%a b\n---\nc: d\n")]);
}
