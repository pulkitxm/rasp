#![cfg(unix)]

#[path = "support/fake_formatter.rs"]
mod fake_formatter;

use std::process::Command;

#[test]
fn a_formatter_that_prints_nothing_does_not_empty_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    std::fs::create_dir_all(&root).unwrap();
    let formatter = fake_formatter::that_prints(dir.path(), "cat > /dev/null");
    let text = "\u{1b}[0mclass A {}\n";
    std::fs::write(root.join("A.java"), text).unwrap();
    std::fs::write(root.join("Blank.java"), "\n\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--no-cache", "."])
        .current_dir(&root)
        .env(fake_formatter::VARIABLE, &formatter)
        .output()
        .unwrap();
    let shown = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        std::fs::read_to_string(root.join("A.java")).unwrap(),
        text,
        "{shown}"
    );
    assert_eq!(output.status.code(), Some(2), "{shown}");
    assert!(
        shown.contains("failed A.java  the formatter printed nothing"),
        "{shown}"
    );
    assert!(!shown.contains("failed Blank.java"), "{shown}");
}
