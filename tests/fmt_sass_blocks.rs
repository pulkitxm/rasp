#![cfg(feature = "js")]

use std::io::Write as _;
use std::process::{Command, Stdio};

fn rasp(name: &str, config: &str, text: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::write(dir.path().join(".prettierrc"), config).unwrap();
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

const SASS: &str = "\
<style lang=\"sass\">
.a
  color: red
  .b
    color: blue
</style>
";

const NESTED: &str = "\
<div>
  <style lang=\"sass\">
.a
  color: red
  </style>
</div>
";

#[test]
fn an_astro_block_in_indented_sass_stays_at_the_start_of_the_line() {
    assert_eq!(rasp("a.astro", "{}", SASS), SASS);
    assert_eq!(rasp("a.astro", "{}", NESTED), NESTED);
}

#[test]
fn a_vue_block_in_indented_sass_stays_at_the_start_of_the_line() {
    assert_eq!(
        rasp("a.vue", r#"{"vueIndentScriptAndStyle": true}"#, SASS),
        SASS
    );
    let indented = "<style lang=\"sass\">\n  .a\n    color: red\n</style>\n";
    let dedented = "<style lang=\"sass\">\n.a\n  color: red\n</style>\n";
    assert_eq!(rasp("a.vue", "{}", indented), dedented);
}

#[test]
fn other_astro_styles_are_still_indented() {
    assert_eq!(
        rasp(
            "a.astro",
            "{}",
            "<style lang=\"scss\">\n.a { color: red }\n</style>\n"
        ),
        "<style lang=\"scss\">\n  .a {\n    color: red;\n  }\n</style>\n"
    );
}
