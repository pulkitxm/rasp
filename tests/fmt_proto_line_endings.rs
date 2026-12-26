use std::process::Command;

const SOURCE: &str = "syntax=\"proto3\"; // a\r\npackage a; // b\r\n/* c */\r\nmessage A {\r\n  int32 b = 1; // d\r\n}\r\n";
const WANT: &str =
    "syntax = \"proto3\"; // a\npackage a; // b\n/* c */\nmessage A {\n  int32 b = 1; // d\n}\n";

fn official(name: &str) -> bool {
    let found = std::env::var_os(name).is_some();
    assert!(
        found || std::env::var_os("CI").is_none(),
        "{name} must point at the official tool in CI"
    );
    found
}

#[test]
fn a_proto_file_with_windows_line_endings_gets_one_kind_of_line_ending() {
    if !official("RASP_PARITY_BUF") {
        return;
    }
    for copies in [1, 3] {
        let project = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(project.path().join(".git")).unwrap();
        for copy in 0..copies {
            std::fs::write(project.path().join(format!("{copy}.proto")), SOURCE).unwrap();
        }
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .arg("fmt")
            .current_dir(project.path())
            .env("RASP_NO_CACHE", "1")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        for copy in 0..copies {
            let text = std::fs::read_to_string(project.path().join(format!("{copy}.proto")));
            assert_eq!(text.unwrap(), WANT);
        }
    }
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
