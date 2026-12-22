use std::process::Command;

fn formatted(source: &str) -> String {
    let project = tempfile::tempdir().unwrap();
    let path = project.path().join("a.md");
    std::fs::write(&path, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--no-cache", "a.md"])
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
fn a_tab_after_a_number_counts_as_one_space() {
    for (source, expected) in [
        ("1.\ta\n", "1. a\n"),
        ("1.\ta\n2.\tb\n", "1. a\n2. b\n"),
        ("10.\ta\n", "10. a\n"),
        ("1.\ta\n\n    b\n", "1. a\n\n   b\n"),
        ("> 1.\ta\n", "> 1. a\n"),
        ("1. \ta\n", "1.  a\n"),
        ("1.  a\n", "1.  a\n"),
    ] {
        assert_eq!(formatted(source), expected, "{source:?}");
        assert_eq!(formatted(expected), expected, "{expected:?}");
    }
}
