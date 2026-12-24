#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use std::process::Command;

use prettier::assert_matches_prettier;

const BLOCK_COMMENTS: &str = "@if $a, $b /* é */ , {
  a: b;
}
@each $a in b, c /* d */, {
  a: b;
}
@while $a, $b/* c */, {
  a: b;
}
";

const LINE_COMMENTS: &str = "@if $a, $b // c
, {
  a: b;
}
@each $a in b, c // é
, {
  a: b;
}
@while $a, $b // c
, {
  a: b;
}
";

fn format(source: &str) -> String {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    std::fs::create_dir_all(dir.path().join(".git")).unwrap_or_else(|error| panic!("{error}"));
    let path = dir.path().join("input.scss");
    std::fs::write(&path, source).unwrap_or_else(|error| panic!("{error}"));
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("fmt")
        .current_dir(dir.path())
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn a_block_comment_before_a_trailing_comma_follows_the_values() {
    for name in ["input.scss", "input.css"] {
        assert_matches_prettier(name, BLOCK_COMMENTS);
        let endings = BLOCK_COMMENTS.trim_end().replace('\n', "\r\n");
        assert_matches_prettier(name, &endings);
    }
}

#[test]
fn a_line_comment_before_a_trailing_comma_leaves_the_brace_alone() {
    let expected = LINE_COMMENTS.replace("\n, {", "\n{");
    assert_eq!(format(LINE_COMMENTS), expected);
    assert_eq!(format(&expected), expected);
}

#[test]
fn a_line_comment_before_the_comma_of_a_list_of_one_goes_behind_the_comma() {
    let formatted = format("@if $a // c\n, { a: b }");
    assert_eq!(formatted, "@if $a, // c\n{\n  a: b;\n}\n");
    assert_eq!(format(&formatted), formatted);
}
