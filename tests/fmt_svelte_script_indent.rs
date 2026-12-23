#![cfg(all(feature = "markup", feature = "js"))]

use std::io::Write as _;
use std::process::{Command, Output, Stdio};

fn run(text: &str) -> Output {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--stdin-filepath", "a.svelte"])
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
    child.wait_with_output().unwrap()
}

fn rasp(text: &str) -> String {
    let output = run(text);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn check(source: &str, expected: &str) {
    assert_eq!(rasp(source), expected);
    assert_eq!(rasp(expected), expected, "second run");
}

#[test]
fn a_script_of_one_broken_statement_keeps_the_indentation_of_its_lines() {
    check(
        r#"<script>
  const message = "a message that is long enough to need a line of its own, always";
</script>
"#,
        r#"<script>
  const message =
    "a message that is long enough to need a line of its own, always";
</script>
"#,
    );
}

#[test]
fn a_script_in_another_language_keeps_the_indentation_of_its_lines() {
    check(
        r#"<script lang="coffee">
  greet = ->
    print "hi"
</script>
"#,
        r#"<script lang="coffee">
  greet = ->
    print "hi"
</script>
"#,
    );
}

#[test]
fn a_script_that_does_not_parse_fails_with_its_place_in_the_file() {
    let output = run("<script>
    interface Entry {
        name: string;
    }
</script>
");
    assert_eq!(output.status.code(), Some(2));
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(said.contains("a.svelte") && said.contains("2:14"), "{said}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "");
}
