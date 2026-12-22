use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const CONFIG: &str = "AllCops:\n  NewCops: enable\n  SuggestExtensions: false\n";
const MESSY: &str = "foo( 1 )\n";

fn project(files: &[(&str, &[u8])]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for (rel, bytes) in files {
        std::fs::write(root.join(rel), bytes).unwrap();
    }
    (dir, root)
}

fn rasp(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("PATH", root)
        .env("RASP_OFFLINE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn read(root: &Path, rel: &str) -> Vec<u8> {
    std::fs::read(root.join(rel)).unwrap()
}

fn assert_left_alone(source: &[u8], args: &[&str], message: &str) {
    let (_dir, root) = project(&[(".rubocop.yml", CONFIG.as_bytes()), ("a.rb", source)]);
    let shown = text(&rasp(&root, args));
    assert!(shown.contains(message), "{shown}");
    assert_eq!(read(&root, "a.rb"), source, "{shown}");
}

#[test]
fn ruby_needs_no_other_program() {
    let (_dir, root) = project(&[
        (".rubocop.yml", CONFIG.as_bytes()),
        ("a.rb", MESSY.as_bytes()),
    ]);
    let shown = text(&rasp(&root, &["lint", "."]));
    assert!(
        shown.contains("rubocop/Layout/SpaceInsideParens"),
        "{shown}"
    );
    let output = rasp(&root, &["fmt", "."]);
    assert!(output.status.success(), "{}", text(&output));
    assert_eq!(read(&root, "a.rb"), b"foo(1)\n");
    let again = rasp(&root, &["fmt", "--check", "."]);
    assert!(again.status.success(), "{}", text(&again));
    drop(rasp(&root, &["lint", "--fix", "."]));
    assert_eq!(read(&root, "a.rb"), b"foo(1)\n");
}

#[test]
fn a_syntax_error_leaves_the_file_alone() {
    assert_left_alone(
        b"foo( 1\n",
        &["fmt", "."],
        "a.rb  1:7: unexpected token $end",
    );
    assert_left_alone(b"foo( 1\n", &["lint", "--fix", "."], "rubocop/Lint/Syntax");
}

#[test]
fn a_file_for_a_newer_ruby_waits_for_the_version_of_the_project() {
    let source = b"def a(&)\n  b( & )\nend\n";
    let (_dir, root) = project(&[(".rubocop.yml", CONFIG.as_bytes()), ("a.rb", source)]);
    for args in [["fmt", "--check", "."].as_slice(), &["fmt", "."]] {
        let output = rasp(&root, args);
        let shown = text(&output);
        assert!(output.status.success(), "{shown}");
        assert!(shown.contains("newer than Ruby 2.7 (default)"), "{shown}");
        assert_eq!(read(&root, "a.rb"), source, "{shown}");
    }
    std::fs::write(root.join(".ruby-version"), "3.4.1\n").unwrap();
    let output = rasp(&root, &["fmt", "."]);
    assert!(output.status.success(), "{}", text(&output));
    assert_eq!(read(&root, "a.rb"), b"def a(&)\n  b(&)\nend\n");
}

#[test]
fn a_layout_correction_that_changes_the_code_is_not_applied() {
    let config = format!("{CONFIG}Layout/ClassStructure:\n  Enabled: true\n");
    let source = b"class A\n  def b; end\n\n  C = 1\nend\n";
    let (_dir, root) = project(&[(".rubocop.yml", config.as_bytes()), ("a.rb", source)]);
    let shown = text(&rasp(&root, &["fmt", "."]));
    let message = "the layout corrections would change what the code does";
    assert!(shown.contains(message), "{shown}");
    assert_eq!(read(&root, "a.rb"), source, "{shown}");
}

#[test]
fn a_file_in_another_encoding_is_checked_but_never_written() {
    let source = b"# encoding: iso-8859-1\n\nfoo( '\xe9' )\n";
    assert_left_alone(source, &["fmt", "."], "could not be read as UTF-8 text");
    assert_left_alone(source, &["lint", "."], "rubocop/Layout/SpaceInsideParens");
    assert_left_alone(source, &["lint", "--fix", "."], "it is not UTF-8 text");
}

#[test]
fn files_that_the_project_leaves_out_are_left_alone() {
    for lists in [
        "  Exclude:\n    - a.rb\n",
        "  Include:\n    - lib/**/*.rb\n",
    ] {
        let config = format!("{CONFIG}{lists}");
        let (_dir, root) = project(&[
            (".rubocop.yml", config.as_bytes()),
            ("a.rb", MESSY.as_bytes()),
        ]);
        for args in [&["fmt", "."][..], &["lint", "."], &["lint", "--fix", "."]] {
            let output = rasp(&root, args);
            assert!(output.status.success(), "{}", text(&output));
            assert!(!text(&output).contains("rubocop/"), "{}", text(&output));
            assert_eq!(read(&root, "a.rb"), MESSY.as_bytes());
        }
    }
}

#[test]
fn extensions_that_do_not_run_are_named() {
    let config = format!("plugins:\n  - rubocop-rails\nrequire:\n  - ./cops.rb\n{CONFIG}");
    let (_dir, root) = project(&[
        (".rubocop.yml", config.as_bytes()),
        ("a.rb", b"foo # rubocop:disable Rails/Output\n"),
    ]);
    for command in ["fmt", "lint"] {
        let shown = text(&rasp(&root, &[command, "."]));
        let warning = "the cops from rubocop-rails, ./cops.rb were left out";
        assert!(shown.contains(warning), "{shown}");
        assert!(!shown.contains("rubocop/Lint"), "{shown}");
    }
}

#[test]
fn a_broken_configuration_is_reported() {
    let config = format!("{CONFIG}Layout/LineLength:\n  - 80\n");
    let (_dir, root) = project(&[
        (".rubocop.yml", config.as_bytes()),
        ("a.rb", MESSY.as_bytes()),
    ]);
    for args in [&["fmt", "."][..], &["lint", "a.rb"]] {
        let output = rasp(&root, args);
        let shown = text(&output);
        assert!(!output.status.success(), "{shown}");
        assert!(shown.contains("is not a Hash"), "{shown}");
        assert_eq!(read(&root, "a.rb"), MESSY.as_bytes());
    }
}

#[test]
fn settings_without_effect_are_named() {
    let config = format!("{CONFIG}  UseProjectIndex: true\n");
    let (_dir, root) = project(&[
        (".rubocop.yml", config.as_bytes()),
        (
            ".rubocop",
            b"--display-cop-names --only Lint\n--fail-level=W\n",
        ),
        ("a.rb", b"foo\n"),
    ]);
    for command in ["fmt", "lint"] {
        let shown = text(&rasp(&root, &[command, "."]));
        assert!(
            shown.contains("options from .rubocop, so --only had no effect"),
            "{shown}"
        );
        assert!(shown.contains("UseProjectIndex"), "{shown}");
    }
}
