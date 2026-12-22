use std::path::{Path, PathBuf};
use std::process::Command;

const UNSAFE: &str = "fun f() {\n    if (a)\n        //\n    else {\n        b()\n    }\n}\n";

const BARS: &str = "fun f(x: Any) =\n    when (x) {\n        1 -> x is Int\n            || x is Long\n        else -> false\n    }\n";

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for (name, text) in files {
        std::fs::write(root.join(name), text).unwrap();
    }
    (dir, root)
}

fn rasp(root: &Path, args: &[&str]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("PATH", root.join("empty"))
        .env_remove("JAVA_HOME")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    (output.status.code(), text.into_owned())
}

fn read(root: &Path, name: &str) -> String {
    std::fs::read_to_string(root.join(name)).unwrap()
}

#[test]
fn kotlin_is_formatted_and_linted_without_java() {
    let (_dir, root) = project(&[("Main.kt", "fun  main( ){println(\"a\")}\n")]);
    let (code, text) = rasp(&root, &["lint", "."]);
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains("ktlint/standard/no-multi-spaces") && !text.contains("Java"),
        "{text}"
    );
    let (code, text) = rasp(&root, &["fmt", "."]);
    assert_eq!(code, Some(0), "{text}");
    assert_eq!(
        read(&root, "Main.kt"),
        "fun main() {\n    println(\"a\")\n}\n"
    );
    let (code, text) = rasp(&root, &["lint", "."]);
    assert_eq!(code, Some(0), "{text}");
}

#[test]
fn a_file_the_rules_would_break_is_left_as_it_was() {
    let (_dir, root) = project(&[("Unsafe.kt", UNSAFE)]);
    for args in [["fmt", "."].as_slice(), &["lint", "--fix", "."]] {
        let (code, text) = rasp(&root, args);
        assert_ne!(code, Some(0), "{text}");
        assert!(
            text.contains("would change what the code in this file does"),
            "{text}"
        );
        assert_eq!(read(&root, "Unsafe.kt"), UNSAFE);
    }
}

#[test]
fn a_line_that_starts_with_a_bar_keeps_it() {
    let bars = |text: &str| text.matches('|').count();
    for args in [["fmt", "."].as_slice(), &["lint", "--fix", "."]] {
        let (_dir, root) = project(&[("Bars.kt", BARS)]);
        let (_, text) = rasp(&root, args);
        let formatted = read(&root, "Bars.kt");
        assert_ne!(formatted, BARS, "{text}");
        assert_eq!(bars(&formatted), bars(BARS), "{formatted}");
    }
}

#[test]
fn a_syntax_error_is_reported_with_its_position() {
    let source = "fun main( {\n";
    let (_dir, root) = project(&[("Bad.kt", source)]);
    let (code, text) = rasp(&root, &["fmt", "."]);
    assert_eq!(code, Some(2), "{text}");
    assert_eq!(text.matches("1:10").count(), 1, "{text}");
    assert_eq!(read(&root, "Bad.kt"), source);
    let (code, text) = rasp(&root, &["lint", "."]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("Not a valid Kotlin file"), "{text}");
}

#[test]
fn a_release_lets_a_crash_end_one_file_only() {
    let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"));
    let manifest: toml::Table = text.unwrap().parse().unwrap();
    let profiles = manifest["profile"].as_table().unwrap();
    for (name, profile) in profiles {
        let panic = profile.get("panic").and_then(toml::Value::as_str);
        assert_ne!(panic, Some("abort"), "{name}");
    }
}
