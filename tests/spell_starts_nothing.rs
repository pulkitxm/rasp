#![cfg(all(unix, feature = "spell"))]

use std::os::unix::fs::PermissionsExt as _;
use std::process::Command;

#[test]
fn kotlin_is_spelled_without_starting_java() {
    let folder = tempfile::tempdir().unwrap();
    let (project, java, started) = (
        folder.path().join("project"),
        folder.path().join("java"),
        folder.path().join("started"),
    );
    std::fs::create_dir_all(&project).unwrap();
    let word = ["t", "eh"].concat();
    std::fs::write(project.join("a.kt"), format!("// {word} end\n")).unwrap();
    let script = format!("#!/bin/sh\n: > '{}'\n", started.display());
    std::fs::write(&java, script).unwrap();
    std::fs::set_permissions(&java, std::fs::Permissions::from_mode(0o755)).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("spell")
        .current_dir(&project)
        .env("RASP_JAVA", &java)
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(said.contains("a.kt"), "{said}");
    assert!(!started.exists(), "java was started to spell a.kt");
}
