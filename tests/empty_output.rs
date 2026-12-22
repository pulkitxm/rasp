#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::process::Command;

#[test]
fn a_formatter_that_prints_nothing_does_not_empty_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    std::fs::create_dir_all(&root).unwrap();
    let terraform = dir.path().join("terraform");
    std::fs::write(&terraform, "#!/bin/sh\ncat > /dev/null\n").unwrap();
    std::fs::set_permissions(&terraform, std::fs::Permissions::from_mode(0o755)).unwrap();
    let text = "locals {\na = 1\n}\n";
    std::fs::write(root.join("a.tf"), text).unwrap();
    std::fs::write(root.join("blank.tf"), "\n\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--no-cache", "."])
        .current_dir(&root)
        .env("RASP_TERRAFORM", &terraform)
        .output()
        .unwrap();
    let shown = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        std::fs::read_to_string(root.join("a.tf")).unwrap(),
        text,
        "{shown}"
    );
    assert_eq!(output.status.code(), Some(2), "{shown}");
    assert!(
        shown.contains("failed a.tf  the formatter printed nothing"),
        "{shown}"
    );
    assert!(!shown.contains("failed blank.tf"), "{shown}");
}
