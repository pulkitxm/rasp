#![cfg(feature = "js")]

use std::io::Write as _;
use std::process::{Command, Stdio};

fn rasp(mode: &str, text: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::write(
        dir.path().join(".prettierrc"),
        format!("{{ \"astroCompressHTML\": \"{mode}\" }}"),
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--stdin-filepath", "input.astro"])
        .current_dir(dir.path())
        .env("NO_COLOR", "1")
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
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

const SOURCE: &str = concat!(
    "<p>\n",
    "  hello there <a href=\"https://example.org/a-rather-long-address\" rel=\"noopener noreferrer\">\n",
    "    Text</a> after it\n",
    "</p>\n",
    "<p>\n",
    "  hello there <a href=\"https://example.org/a-rather-long-address\" rel=\"noopener noreferrer\">Text\n",
    "  </a> after it\n",
    "</p>\n",
    "<a class=\"abc\">\n",
    "  some words that go on for a while until the line is longer than eighty of them</a>\n",
    "<p>\n",
    "  a line<br />\n",
    "  another line\n",
    "</p>\n",
    "<p>\n",
    "  words\n",
    "  <br /><b>bold</b>\n",
    "</p>\n",
    "<p>\n",
    "  a<b>bold</b>\n",
    "  words\n",
    "</p>\n",
    "<p>\n",
    "  words\n",
    "  <b>bold</b>\n",
    "  words\n",
    "</p>\n",
);

const EXPECTED: &str = concat!(
    "<p>\n",
    "  hello there\n",
    "  <a href=\"https://example.org/a-rather-long-address\" rel=\"noopener noreferrer\">\n",
    "    Text</a>\n",
    "  after it\n",
    "</p>\n",
    "<p>\n",
    "  hello there\n",
    "  <a\n",
    "    href=\"https://example.org/a-rather-long-address\"\n",
    "    rel=\"noopener noreferrer\"\n",
    "  >Text\n",
    "  </a>\n",
    "  after it\n",
    "</p>\n",
    "<a class=\"abc\">\n",
    "  some words that go on for a while until the line is longer than eighty of them</a>\n",
    "<p>a line<br /> another line</p>\n",
    "<p>words <br /><b>bold</b></p>\n",
    "<p>a<b>bold</b> words</p>\n",
    "<p>\n",
    "  words\n",
    "  <b>bold</b>\n",
    "  words\n",
    "</p>\n",
);

#[test]
fn html_output_keeps_the_side_of_a_tag_its_content_touches() {
    for mode in ["html", "none"] {
        assert_eq!(rasp(mode, SOURCE), EXPECTED, "{mode}");
        assert_eq!(rasp(mode, EXPECTED), EXPECTED, "second run, {mode}");
    }
}

#[test]
fn a_comment_that_ends_a_line_keeps_the_space_in_front_of_it() {
    let comment = format!("<!-- {} -->", "a long comment ".repeat(5).trim_end());
    let source = format!("<p>The first words, {comment} and the last words.</p>\n");
    let expected = format!(
        "<p>\n  The first words,{{\" \"}}\n  {comment}{{\" \"}}\n  and the last words.\n</p>\n"
    );
    assert_eq!(rasp("jsx", &source), expected);
    assert_eq!(rasp("jsx", &expected), expected);
}

#[test]
fn a_line_break_beside_a_comment_adds_no_space() {
    for source in [
        "<p>end<!-- c -->\n. More</p>\n",
        "<p>end\n<!-- c -->. More</p>\n",
    ] {
        let printed = rasp("jsx", source);
        let words = printed.replace("<!-- c -->", "");
        assert!(!words.contains("end ."), "{printed}");
        assert!(!words.contains("{\" \"}"), "{printed}");
    }
}
