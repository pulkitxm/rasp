use std::process::Command;

const SCRIPT: &[u8] = b"#!/bin/sh\n# \xe9\nfoo=`date`\necho \"$foo\"\n";

#[test]
fn fix_leaves_files_that_are_not_utf8_and_fixes_the_others() {
    let project = tempfile::tempdir().unwrap();
    for (name, text) in [
        ("latin.sql", &b"-- \xe9\nselect 1\n"[..]),
        ("latin.sh", SCRIPT),
        ("plain.sql", b"SELECT a from b\n"),
        ("plain.sh", b"#!/bin/sh\nfoo=`date`\necho \"$foo\"\n"),
    ] {
        std::fs::write(project.path().join(name), text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--fix"])
        .current_dir(project.path())
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let read = |name: &str| std::fs::read(project.path().join(name)).unwrap();
    let shown = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(read("latin.sh"), SCRIPT, "{shown}");
    assert_eq!(read("latin.sql"), b"-- \xe9\nselect 1\n", "{shown}");
    assert_eq!(
        read("plain.sh"),
        b"#!/bin/sh\nfoo=$(date)\necho \"$foo\"\n",
        "{shown}"
    );
    assert_ne!(read("plain.sql"), b"SELECT a from b\n", "{shown}");
}

#[test]
fn a_report_with_a_python_file_that_is_not_utf8_is_not_complete() {
    let project = tempfile::tempdir().unwrap();
    std::fs::write(project.path().join("latin.py"), b"x = \"\xff\"\n").unwrap();
    std::fs::write(project.path().join("plain.py"), "x = 1\n").unwrap();
    let run = |format: &str| {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--output-format", format])
            .current_dir(project.path())
            .env("NO_COLOR", "1")
            .env("RASP_NO_CACHE", "1")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let shown = String::from_utf8_lossy(&output.stdout).into_owned();
        assert_eq!(output.status.code(), Some(2), "{shown}");
        shown
    };
    let json: serde_json::Value = serde_json::from_str(&run("json")).unwrap();
    assert_eq!(json["summary"]["complete"], false, "{json}");
    let failed = json["failed"].as_array().unwrap();
    assert_eq!(failed.len(), 1, "{json}");
    assert!(
        failed[0]["message"].as_str().unwrap().contains("latin.py"),
        "{json}"
    );
    let sarif: serde_json::Value = serde_json::from_str(&run("sarif")).unwrap();
    let ran = &sarif["runs"][0]["invocations"][0]["executionSuccessful"];
    assert_eq!(ran, false, "{sarif}");
    let text = run("concise");
    assert!(text.contains("incomplete"), "{text}");
}
