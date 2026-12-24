#![cfg(feature = "js")]

use std::process::Command;

#[test]
fn a_heading_keeps_its_hashes() {
    for (source, expected) in [
        ("# # #\n", "# # #\n"),
        ("# a # #\n", "# a # #\n"),
        ("# a \\#\n", "# a \\#\n"),
        ("# a#\n", "# a#\n"),
        ("# a #\n", "# a\n"),
        ("# https://example.com # #\n", "# https://example.com # #\n"),
    ] {
        let project = tempfile::tempdir().unwrap();
        let path = project.path().join("a.md");
        std::fs::write(&path, source).unwrap();
        for _ in 0..2 {
            let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
                .args(["fmt", "--no-cache", "a.md"])
                .current_dir(project.path())
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                expected,
                "{source:?}"
            );
        }
    }
}
