#[path = "support/reference.rs"]
mod reference;

use std::path::Path;
use std::process::{Command, Output, Stdio};

use reference::official;

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (name, text) in files {
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    dir
}

fn without_tools(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env_remove("GITHUB_ACTIONS")
        .env_remove("RASP_RUBOCOP")
        .env_remove("RASP_DART")
        .env("PATH", dir)
        .output()
        .unwrap()
}

fn shown(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

const RUBY: &str = "RuboCop is not installed, so Ruby files were not ";
const DART: &str = "the Dart SDK is not installed, so Dart files were not ";

#[test]
fn a_named_file_without_its_tool_is_a_failure() {
    let dir = project(&[
        ("a.rb", "def  a\nend\n"),
        ("b.dart", "void  main() {}\n"),
        ("c.json", "{ \"a\": 1 }\n"),
    ]);
    for args in [&["fmt"][..], &["fmt", "--check"], &["lint"]] {
        for (file, message) in [("a.rb", RUBY), ("b.dart", DART)] {
            let output = without_tools(dir.path(), &[args, &[file]].concat());
            let text = shown(&output);
            assert_eq!(output.status.code(), Some(2), "{args:?} {file}: {text}");
            assert!(text.contains(message), "{args:?} {file}: {text}");
            assert!(!text.contains("no problems"), "{args:?} {file}: {text}");
        }
    }
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--stdin-filepath", "a.rb"])
        .current_dir(dir.path())
        .env_remove("RASP_RUBOCOP")
        .env("PATH", dir.path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdin.take());
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(2), "{}", shown(&output));
    assert!(shown(&output).contains(RUBY), "{}", shown(&output));
}

#[test]
fn a_whole_project_without_a_tool_names_the_language_and_never_looks_clean() {
    let dir = project(&[
        ("a.rb", "def  a\nend\n"),
        ("b.dart", "void  main() {}\n"),
        ("c.json", "{ \"a\": 1 }\n"),
    ]);
    for args in [&["fmt", "--check"][..], &["lint"], &["lint", "."]] {
        let output = without_tools(dir.path(), args);
        let text = shown(&output);
        assert_eq!(output.status.code(), Some(0), "{args:?}: {text}");
        for message in [RUBY, DART] {
            let warning = format!("warning: {message}");
            assert_eq!(text.matches(&warning).count(), 1, "{args:?}: {text}");
        }
        assert!(!text.contains("no problems"), "{args:?}: {text}");
    }
    let output = without_tools(dir.path(), &["lint", "--output-format", "json"]);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["summary"]["complete"], false, "{report}");
    let failed = report["failed"].as_array().unwrap();
    let tools: Vec<&str> = failed.iter().filter_map(|f| f["tool"].as_str()).collect();
    assert_eq!(tools, ["RuboCop", "the Dart SDK"], "{report}");
    assert!(failed.iter().all(|f| f["problem"] == "notFound"));
}

#[test]
fn a_ruby_file_with_broken_syntax_is_not_reported_as_formatted() {
    let Some(rubocop) = official("RASP_PARITY_RUBOCOP", "rubocop") else {
        return;
    };
    let broken = "def  total(\r\n  1";
    let dir = project(&[
        ("broken.rb", broken),
        ("empty.rb", ""),
        ("messy.rb", "\u{feff}def  name\n  '\u{e9}'\nend\n"),
        ("newer.rb", "h = { a:, b: 1 }\n"),
        ("skipped.rb", "class <%= name %>\nend\n"),
    ]);
    let rasp = |args: &[&str], stdin: Stdio| {
        Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(dir.path())
            .env("RASP_RUBOCOP", &rubocop)
            .stdin(stdin)
            .output()
            .unwrap()
    };
    let config = |version: &str| {
        let text = format!(
            "AllCops:\n  NewCops: disable\n  TargetRubyVersion: {version}\n  Exclude:\n    - skipped.rb\n"
        );
        std::fs::write(dir.path().join(".rubocop.yml"), text).unwrap();
    };
    config("2.7");
    let at = "broken.rb  could not be parsed at line ";
    let newer = "newer.rb  could not be parsed at line 1: unexpected token tCOMMA (read as Ruby 2.7, set by TargetRubyVersion)";
    for args in [&["fmt", "--check"][..], &["fmt"], &["fmt"]] {
        let output = rasp(args, Stdio::null());
        let text = shown(&output);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {text}");
        assert!(text.contains(at), "{args:?}: {text}");
        assert!(text.contains(newer), "{args:?}: {text}");
        assert!(!text.contains("skipped.rb"), "{args:?}: {text}");
        assert!(!text.contains("empty.rb"), "{args:?}: {text}");
    }
    let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();
    assert_eq!(read("broken.rb"), broken);
    assert!(
        read("messy.rb").contains("def name"),
        "{}",
        read("messy.rb")
    );

    let source = std::fs::File::open(dir.path().join("broken.rb")).unwrap();
    let output = rasp(&["fmt", "--stdin-filepath", "broken.rb"], source.into());
    assert_eq!(output.status.code(), Some(2), "{}", shown(&output));
    assert!(output.stdout.is_empty(), "{}", shown(&output));

    config("3.3");
    std::fs::remove_file(dir.path().join("broken.rb")).unwrap();
    let output = rasp(&["fmt", "--check"], Stdio::null());
    assert_eq!(output.status.code(), Some(0), "{}", shown(&output));
}
