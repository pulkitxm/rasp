#![cfg(feature = "js")]

use std::io::Write as _;
use std::process::{Command, Stdio};

fn rasp(name: &str, text: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--stdin-filepath", name])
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

#[test]
fn a_textarea_at_the_edge_of_an_inline_element_keeps_its_gaps() {
    let glued = "<p>x<b><textarea>a\nb</textarea></b>y</p>\n";
    assert_eq!(
        rasp("glued.html", glued),
        "<p>\n  x<b\n    ><textarea>\na\nb</textarea></b\n  >y\n</p>\n"
    );
    let spaced = "<p><b>x<textarea>a</textarea> </b><i>y</i></p>\n";
    assert_eq!(
        rasp("spaced.html", spaced),
        spaced.replace("<p>", "<p>\n  ").replace("</p>", "\n</p>")
    );
}

#[test]
fn a_vue_select_keeps_the_space_beside_it() {
    let source = "<template>\n  <p><b>a</b> <select></select> <i>b</i></p>\n</template>\n";
    assert_eq!(rasp("gaps.vue", source), source);
    let broken = "<template>\n  <p>\n    <b>a</b>\n    <select></select>\n    <i>b</i>\n  </p>\n</template>\n";
    assert_eq!(rasp("lines.vue", broken), broken);
}
