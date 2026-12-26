use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const HEX: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
const MANIFEST: &str = "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
const RUST: &str = "pub fn first(all: &[u8]) -> bool {\n    return all.is_empty();\n}\n";
const PHP: &str = "<?php\n$a = array(1, 2);\necho $a[0];\n";
const RUBY: &str = "x  = \"a\"\nputs x\n";
const SQL: &str = "SELECT a  from t\n";
const GO: &str = "package a\n\nfunc  a( ) {}\n";
const PROTO: &str = "syntax = \"proto3\";\nmessage A {string a=1;}\n";

fn official(name: &str) -> Option<PathBuf> {
    let found = std::env::var_os(name).map(PathBuf::from);
    assert!(
        found.is_some() || std::env::var_os("CI").is_none(),
        "{name} must point at the official tool in CI"
    );
    found
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (name, text) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn rasp(dir: &Path, arguments: &[&str], env: &[(&str, PathBuf)]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(arguments)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env("CARGO_TARGET_DIR", dir.join("target"))
        .env_remove("GITHUB_ACTIONS")
        .envs(env.iter().map(|(name, value)| (name, value)))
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

fn only_the_free_file_changes(
    arguments: &[&str],
    others: &[(&str, &str)],
    (free, listed, source): (&str, &str, &str),
    env: &[(&str, PathBuf)],
) {
    let name = Path::new(listed).file_name().unwrap().to_str().unwrap();
    let list = Path::new(listed).with_file_name("SHA256SUMS");
    let sums = format!("{HEX}  {name}\n");
    let mut files = others.to_vec();
    files.extend([(free, source), (listed, source)]);
    files.push((list.to_str().unwrap(), &sums));
    let dir = project(&files);
    let output = rasp(dir.path(), arguments, env);
    let said = text(&output);
    let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();
    assert_ne!(read(free), source, "{said}");
    assert_eq!(read(listed), source, "{said}");
    assert_ne!(output.status.code(), Some(0), "{said}");
    assert!(said.contains(name), "{said}");
    for reason in ["cannot write", "could not save"] {
        assert!(!said.contains(reason), "{said}");
    }
}

#[test]
fn clippy_leaves_a_listed_file_alone() {
    let others = [
        ("Cargo.toml", MANIFEST),
        ("src/lib.rs", "pub mod free;\npub mod listed;\n"),
    ];
    let files = ("src/free.rs", "src/listed.rs", RUST);
    only_the_free_file_changes(&["lint", "--fix"], &others, files, &[]);
}

#[test]
fn mago_leaves_a_listed_file_alone() {
    if official("RASP_PARITY_MAGO").is_none() {
        return;
    }
    only_the_free_file_changes(
        &["lint", "--fix"],
        &[],
        ("free.php", "listed.php", PHP),
        &[],
    );
}

#[test]
fn the_built_in_cops_leave_a_listed_file_alone() {
    let files = ("free.rb", "listed.rb", RUBY);
    only_the_free_file_changes(&["lint", "--fix"], &[], files, &[]);
}

#[test]
fn rubocop_leaves_a_listed_file_alone() {
    let Some(rubocop) = official("RASP_PARITY_RUBOCOP") else {
        return;
    };
    let cop = "module Example
  class Old < RuboCop::Cop::Base
    extend RuboCop::Cop::AutoCorrector

    def on_send(node)
      return unless node.method?(:old)

      add_offense(node, message: 'Write new.') { |corrector| corrector.replace(node, 'new') }
    end
  end
end
";
    let others = [
        (
            ".rubocop.yml",
            "require: ./cops.rb\nAllCops:\n  NewCops: disable\n  Exclude: [cops.rb]\n",
        ),
        ("cops.rb", cop),
    ];
    only_the_free_file_changes(
        &["lint", "--fix"],
        &others,
        ("free.rb", "listed.rb", "old\n"),
        &[("RASP_RUBOCOP", rubocop)],
    );
}

#[test]
fn the_sql_linter_leaves_a_listed_file_alone() {
    let files = ("free.sql", "listed.sql", SQL);
    only_the_free_file_changes(&["lint", "--fix"], &[], files, &[]);
}

#[test]
fn the_formatters_leave_a_listed_file_alone() {
    for files in [
        ("free.go", "listed.go", GO),
        ("free.proto", "listed.proto", PROTO),
        ("free.rs", "listed.rs", "fn  main( ) {}\n"),
        ("free.rb", "listed.rb", "x  =  1\n"),
        ("free.php", "listed.php", "<?php\n$a   =  1 ;\n"),
        ("free.sql", "listed.sql", "select  a,b from t where x=1\n"),
    ] {
        only_the_free_file_changes(&["fmt"], &[], files, &[]);
        only_the_free_file_changes(&["fmt", files.0, files.1], &[], files, &[]);
    }
}
