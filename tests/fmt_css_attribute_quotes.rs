#![cfg(feature = "js")]

#[path = "support/reference.rs"]
mod reference;

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use reference::official;

const CSS: &str = r#"input[type=\"submit\"] {
  color: red;
}
a[title=\'x\'] {
  color: red;
}
a[data-x=it\'s] {
  color: red;
}
a[data-x=plain] {
  color: red;
}
a[data-x="already"] {
  color: red;
}
"#;

fn format_stdin(program: &Path, prefix: &[&str], name: &str, text: &str) -> Output {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap_or_else(|error| panic!("{error}"));
    let mut child = Command::new(program)
        .args(prefix)
        .args(["--stdin-filepath", name])
        .current_dir(root)
        .env("NO_COLOR", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("{}: {error}", program.display()));
    child
        .stdin
        .take()
        .unwrap_or_else(|| panic!("no stdin"))
        .write_all(text.as_bytes())
        .unwrap_or_else(|error| panic!("{error}"));
    child
        .wait_with_output()
        .unwrap_or_else(|error| panic!("{error}"))
}

fn assert_matches_prettier(name: &str, text: &str) -> Option<String> {
    let prettier = official("RASP_PARITY_PRETTIER", "prettier")?;
    let rasp = PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    let expected = format_stdin(&prettier, &[], name, text);
    assert_eq!(
        expected.status.code(),
        Some(0),
        "prettier refused {name}: {}",
        String::from_utf8_lossy(&expected.stderr)
    );
    let actual = format_stdin(&rasp, &["fmt"], name, text);
    assert_eq!(
        actual.status.code(),
        Some(0),
        "rasp refused {name}: {}",
        String::from_utf8_lossy(&actual.stderr)
    );
    let actual = String::from_utf8_lossy(&actual.stdout).into_owned();
    assert_eq!(actual, String::from_utf8_lossy(&expected.stdout));
    Some(actual)
}

#[test]
fn an_attribute_value_with_an_escaped_quote_stays_as_written() {
    for name in ["a.css", "a.scss", "a.less"] {
        let Some(once) = assert_matches_prettier(name, CSS) else {
            return;
        };
        assert_eq!(
            assert_matches_prettier(name, &once).unwrap(),
            once,
            "{name} changed on a second pass"
        );
    }
}
