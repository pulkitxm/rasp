#![cfg(feature = "js")]

use std::io::Write as _;
use std::process::{Command, Output, Stdio};

fn formatted(name: &str, source: &str) -> Output {
    let dir = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--stdin-filepath", name])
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
        .write_all(source.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn a_style_between_html_comment_marks_stays_as_written() {
    let source = "\
<style>
  <!--
  a { color: red }
  -->
</style>
";
    let out = formatted("page.html", source);
    assert!(out.status.success());
    assert_eq!(String::from_utf8(out.stdout).unwrap(), source);
}

#[test]
fn a_stylesheet_with_html_comment_marks_is_left_alone() {
    for source in ["<!-- a{} -->\n", "a{}\n-->\n", "@media print{<!-- a{} }\n"] {
        let out = formatted("page.css", source);
        assert_eq!(out.status.code(), Some(2), "{source}");
        assert!(out.stdout.is_empty(), "{source}");
        assert!(String::from_utf8(out.stderr).unwrap().contains("`<!--`"));
    }
}

#[test]
fn the_same_characters_elsewhere_are_no_marks() {
    let source = "/* <!-- */\n.a-->.b{content:\"-->\"}\n";
    let out = formatted("page.css", source);
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "/* <!-- */\n.a-- > .b {\n  content: \"-->\";\n}\n"
    );
}
