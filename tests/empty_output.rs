#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::process::Command;

#[test]
fn a_formatter_that_prints_nothing_does_not_empty_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    std::fs::create_dir_all(&root).unwrap();
    let buf = dir.path().join("buf");
    std::fs::write(&buf, "#!/bin/sh\ncat > /dev/null\n").unwrap();
    std::fs::set_permissions(&buf, std::fs::Permissions::from_mode(0o755)).unwrap();
    let text = "\u{1b}[0mmessage A {}\n";
    std::fs::write(root.join("a.proto"), text).unwrap();
    std::fs::write(root.join("blank.proto"), "\n\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--no-cache", "."])
        .current_dir(&root)
        .env("RASP_BUF", &buf)
        .output()
        .unwrap();
    let shown = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        std::fs::read_to_string(root.join("a.proto")).unwrap(),
        text,
        "{shown}"
    );
    assert_eq!(output.status.code(), Some(2), "{shown}");
    assert!(
        shown.contains("failed a.proto  the formatter printed nothing"),
        "{shown}"
    );
    assert!(!shown.contains("failed blank.proto"), "{shown}");
}
