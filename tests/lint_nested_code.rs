use std::process::Command;

#[test]
fn deeply_nested_code_does_not_end_a_lint_run() {
    const DEEP: usize = 20_000;
    const LESS_DEEP: usize = 5_000;
    let dir = tempfile::tempdir().unwrap();
    let nested = |open: &str, close: &str, levels: usize| {
        format!("x({}{});\n", open.repeat(levels), close.repeat(levels))
    };
    for (name, text) in [
        ("concat.js", format!("x({}'a');\n", "'a' +\n".repeat(DEEP))),
        ("array.js", nested("[", "]", LESS_DEEP)),
        ("plain.js", "debugger;\n".to_owned()),
    ] {
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json"])
        .current_dir(dir.path())
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{said}");
    let shown = String::from_utf8_lossy(&output.stdout);
    assert!(shown.contains("no-debugger"), "{shown}{said}");
}
