#![cfg(feature = "js")]

use std::process::Command;

fn formatted(source: &str) -> String {
    let project = tempfile::tempdir().unwrap();
    let path = project.path().join("a.scss");
    std::fs::write(&path, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--no-cache", "a.scss"])
        .current_dir(project.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    std::fs::read_to_string(&path).unwrap()
}

#[test]
fn a_comment_behind_a_value_in_parens_does_not_break_the_value() {
    let source = "\
$a: linear-gradient(
  // For better antialiasing
  rgba(theme-color.$primary, 0) 100% // Not transparent, as that is rgba(0, 0, 0, 0)
);
";
    assert_eq!(formatted(source), source);
}
