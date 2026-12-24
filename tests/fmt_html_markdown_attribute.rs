#![cfg(feature = "js")]

use std::io::Write as _;
use std::process::{Command, Stdio};

fn formatted(name: &str, text: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--stdin-filepath", name])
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
    assert!(output.status.success(), "{text}");
    String::from_utf8(output.stdout).unwrap()
}

const CARDS: &str = "<div class=\"cards\" markdown>\n\n- a\n- b\n\n    ---\n\n    c\n\n</div>\n";

#[test]
fn markdown_inside_an_element_stays_as_written() {
    for attribute in [
        "markdown",
        "markdown=\"1\"",
        "markdown=\"block\"",
        "markdown=\"span\"",
        "markdown=\"true\"",
    ] {
        let source = CARDS.replace("markdown", attribute);
        assert_eq!(formatted("page.html", &source), source);
        let page = format!("# Title\n\n```html\n{source}```\n");
        assert_eq!(formatted("page.md", &page), page);
    }
}

#[test]
fn the_elements_around_markdown_are_formatted() {
    let source = "<section><p  class='a'>x</p>\n<div   markdown='1'>\n- a\n- b\n</div><div markdown></div></section>\n";
    let expected = "<section>\n  <p class=\"a\">x</p>\n  <div markdown=\"1\">\n- a\n- b\n</div>\n  <div markdown></div>\n</section>\n";
    assert_eq!(formatted("page.html", source), expected);
    assert_eq!(formatted("page.html", expected), expected);
}

#[test]
fn elements_with_another_markdown_attribute_are_formatted() {
    assert_eq!(
        formatted("page.html", "<div markdown=\"0\">\n- a\n- b\n</div>\n"),
        "<div markdown=\"0\">- a - b</div>\n"
    );
    assert_eq!(
        formatted(
            "page.vue",
            "<template>\n<div markdown>\n- a\n- b\n</div>\n</template>\n"
        ),
        "<template>\n  <div markdown>- a - b</div>\n</template>\n"
    );
}
