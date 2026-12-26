use std::process::Command;

fn official(name: &str) -> bool {
    let found = std::env::var_os(name).is_some();
    assert!(
        found || std::env::var_os("CI").is_none(),
        "{name} must point at the official tool in CI"
    );
    found
}

#[test]
fn an_unfinished_field_keeps_its_equals_sign() {
    if !official("RASP_PARITY_BUF") {
        return;
    }
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join(".git")).unwrap();
    let path = project.path().join("a.proto");
    let source = "message A {\n  m\n  D=\n}\n";
    for source in [source, "+package\n", "-d p\n", "option(meson)=</*trailing"] {
        std::fs::write(&path, source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", "--no-cache"])
            .current_dir(project.path())
            .output()
            .unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), source);
        assert_eq!(output.status.code(), Some(2));
    }
}
