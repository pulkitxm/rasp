use std::process::Command;

#[test]
fn go_and_javascript_files_are_linted_together_without_a_go_toolchain() {
    let project = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(project.path().join(name), text).unwrap();
    write("go.mod", "module example.com/a\n");
    write("a.go", "package a\n");
    write("a.js", "debugger;\n");
    for args in [
        &["lint"][..],
        &["lint", "--output-format", "json"],
        &["lint", "--threads", "1"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .env_remove("RASP_GO")
            .env("PATH", project.path().join("no-programs"))
            .current_dir(project.path())
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!stderr.contains("panicked"), "{args:?}: {stderr}");
        assert!(stdout.contains("no-debugger"), "{args:?}: {stdout}{stderr}");
    }
}
