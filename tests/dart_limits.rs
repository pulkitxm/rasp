use std::fmt::Write as _;
use std::path::Path;
use std::process::{Command, Output};

const MESSY: &str = "void main( ) {print('a');}\n";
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
        .env("RASP_NO_CACHE", "1")
        .env_remove("RASP_DART")
        .env("PATH", "")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn said(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr)
}

fn big(lines: usize) -> String {
    let mut text = String::new();
    for index in 0..lines {
        _ = writeln!(text, "var v{index} = f( {index} , [ {index} ] );");
    }
    text
}

#[test]
fn a_file_over_the_memory_limit_fails_the_check_and_stays_as_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let large = big(20_000);
    write(root, "rasp.toml", "[limits]\nmemory = 64\n");
    write(root, "lib/large.dart", &large);
    write(root, "lib/small.dart", TIDY);
    for args in [&["fmt", "--check", "."][..], &["fmt", "."], &["lint", "."]] {
        let output = rasp(root, args);
        let said = said(&output);
        assert_ne!(output.status.code(), Some(0), "{args:?}: {said}");
        assert!(said.contains("lib/large.dart"), "{args:?}: {said}");
        assert!(
            said.contains("more than the 64 MiB limit"),
            "{args:?}: {said}"
        );
        assert!(!said.contains("lib/small.dart"), "{args:?}: {said}");
    }
    assert_eq!(
        std::fs::read_to_string(root.join("lib/large.dart")).unwrap(),
        large
    );
}

#[test]
fn files_within_the_limit_are_formatted_under_a_tiny_total_budget() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "rasp.toml", "[limits]\ntotal_memory = 1\n");
    for index in 0..24 {
        write(root, &format!("lib/f{index}.dart"), MESSY);
    }
    write(root, "lib/large.dart", &big(2_000));
    let output = rasp(root, &["fmt", "."]);
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    for index in 0..24 {
        let found = std::fs::read_to_string(root.join(format!("lib/f{index}.dart"))).unwrap();
        assert_eq!(found, TIDY);
    }
    let large = std::fs::read_to_string(root.join("lib/large.dart")).unwrap();
    assert_ne!(large, big(2_000));
}

#[test]
fn a_file_past_the_time_limit_fails_the_check() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let slow = format!("void f() {{\n  {}b();\n}}\n", "if (a) ".repeat(3_500));
    write(root, "rasp.toml", "[limits]\ntimeout = 1\n");
    write(root, "lib/slow.dart", &slow);
    let output = rasp(root, &["fmt", "--check", "."]);
    let said = said(&output);
    assert_ne!(output.status.code(), Some(0), "{said}");
    assert!(said.contains("lib/slow.dart"), "{said}");
    assert!(said.contains("timed out after 1s"), "{said}");
}

#[test]
fn a_dart_file_that_cannot_be_read_as_text_fails_lint() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("lib")).unwrap();
    std::fs::write(root.join("lib/latin.dart"), b"var a = '\xe9';\n").unwrap();
    write(root, "lib/small.dart", TIDY);
    let output = rasp(root, &["lint", "--output-format", "json", "."]);
    let said = said(&output);
    assert_ne!(output.status.code(), Some(0), "{said}");
    assert!(said.contains("lib/latin.dart"), "{said}");
}
