use std::path::Path;
use std::process::{Command, Output};

const TIDY: &str = "void main() {\n  print('a');\n}\n";

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn rasp(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("PATH", "")
        .env_remove("RASP_DART")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn said(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr)
}

#[test]
fn a_newer_language_version_is_said_once_in_each_run() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for (package, version) in [("one", "3.15"), ("two", "3.16")] {
        let pubspec = format!("name: {package}\nenvironment:\n  sdk: ^{version}.0\n");
        write(root, &format!("{package}/pubspec.yaml"), &pubspec);
        for file in ["a", "b"] {
            write(root, &format!("{package}/lib/{file}.dart"), TIDY);
        }
    }
    for args in [
        &["fmt", "--check", "."][..],
        &["fmt", "--check", "."],
        &["fmt", "."],
        &["lint", "."],
    ] {
        let said = said(&rasp(root, args));
        assert_eq!(
            said.matches("language version 3.16").count(),
            1,
            "{args:?}: {said}"
        );
        assert!(!said.contains("language version 3.15"), "{args:?}: {said}");
    }
}

#[test]
fn the_newest_known_language_version_is_not_mentioned() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "pubspec.yaml",
        "name: a\nenvironment:\n  sdk: ^3.14.0\n",
    );
    write(root, "lib/a.dart", TIDY);
    for args in [&["fmt", "--check", "."][..], &["lint", "."]] {
        let said = said(&rasp(root, args));
        assert!(!said.contains("language version"), "{args:?}: {said}");
    }
}

#[cfg(windows)]
#[test]
fn an_upper_case_extension_is_checked_on_windows() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "lib/A.DART", "void main( ) {}\n");
    let output = rasp(dir.path(), &["fmt", "--check", "."]);
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    assert!(said(&output).contains("A.DART"), "{}", said(&output));
}
