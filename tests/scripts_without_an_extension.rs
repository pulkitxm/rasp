use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const SHELL: &str = "#!/bin/sh\nif true; then\necho   $1\nfi\n";
const TIDY_SHELL: &str = "#!/bin/sh\nif true; then\n\techo $1\nfi\n";
const PYTHON: &str = "#!/usr/bin/env python3\nimport os\nx  =  1\n";
const TIDY_PYTHON: &str = "#!/usr/bin/env python3\nimport os\n\nx = 1\n";
const RUBY: &str = "#!/usr/bin/env ruby\nputs  'a'\n";
const TIDY_RUBY: &str = "#!/usr/bin/env ruby\nputs 'a'\n";
const NODE: &str = "#!/usr/bin/env node\ndebugger\nconst a  =  1\n";
const TIDY_NODE: &str = "#!/usr/bin/env node\ndebugger;\nconst a = 1;\n";
const PHP: &str = "#!/usr/bin/env php\n<?php\n\n$a=array(1,2);\n";
const PERL: &str = "#!/usr/bin/perl\nprint   1;\n";
const WRAPPER: &str = "#!/bin/sh\necho   1\n";

const FILES: [(&str, &str); 7] = [
    ("hooks/pre-commit", SHELL),
    ("bin/manage", PYTHON),
    ("bin/task", RUBY),
    ("bin/serve", NODE),
    ("bin/console", PHP),
    ("bin/report", PERL),
    ("gradlew", WRAPPER),
];

fn project(config: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join("rasp.toml"), config).unwrap();
    for (name, text) in FILES {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn command(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("XDG_CONFIG_HOME");
    command
}

fn shown(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
    .replace('\\', "/")
}

fn read(root: &Path, name: &str) -> String {
    std::fs::read_to_string(root.join(name)).unwrap()
}

fn assert_formatted(root: &Path) {
    for (name, tidy) in [
        ("hooks/pre-commit", TIDY_SHELL),
        ("bin/manage", TIDY_PYTHON),
        ("bin/task", TIDY_RUBY),
        ("bin/serve", TIDY_NODE),
        ("bin/report", PERL),
        ("gradlew", WRAPPER),
    ] {
        assert_eq!(read(root, name), tidy, "{name}");
    }
    assert!(read(root, "bin/console").contains("$a = array(1, 2);"));
}

fn found(root: &Path, args: &[&str]) -> Vec<(String, String)> {
    let output = command(root, args).output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {}", shown(&output)));
    let diagnostics = report["diagnostics"].as_array().unwrap();
    let mut found: Vec<(String, String)> = diagnostics
        .iter()
        .map(|item| {
            let text = |key: &str| item[key].as_str().unwrap().replace('\\', "/");
            (text("path"), text("rule"))
        })
        .collect();
    found.sort_unstable();
    found.dedup();
    found
}

fn has(found: &[(String, String)], path: &str, rule: &str) -> bool {
    found.iter().any(|(at, name)| at == path && name == rule)
}

#[test]
fn a_run_over_the_project_formats_them_once() {
    let dir = project("");
    let output = command(dir.path(), &["fmt"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", shown(&output));
    assert_formatted(dir.path());
    let output = command(dir.path(), &["fmt", "--check"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", shown(&output));
}

#[test]
fn a_named_script_is_formatted() {
    let dir = project("");
    for (name, tidy) in [
        ("hooks/pre-commit", TIDY_SHELL),
        ("bin/manage", TIDY_PYTHON),
        ("bin/task", TIDY_RUBY),
        ("bin/serve", TIDY_NODE),
    ] {
        let output = command(dir.path(), &["fmt", name]).output().unwrap();
        assert_eq!(output.status.code(), Some(0), "{name}: {}", shown(&output));
        assert_eq!(read(dir.path(), name), tidy, "{name}");
    }
    let output = command(dir.path(), &["fmt", "bin/report"])
        .output()
        .unwrap();
    let text = shown(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert!(text.contains("rasp has no formatter for it"), "{text}");
}

#[test]
fn a_script_from_stdin_is_formatted() {
    let dir = project("");
    for (text, tidy) in [(SHELL, TIDY_SHELL), (RUBY, TIDY_RUBY), (NODE, TIDY_NODE)] {
        let mut child = command(dir.path(), &["fmt", "--stdin-filepath", "tools/new"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(0), "{}", shown(&output));
        assert_eq!(String::from_utf8_lossy(&output.stdout), tidy);
    }
}

#[test]
fn the_settings_of_the_language_count() {
    let dir = project("[fmt]\noff = [\"shfmt\"]\n\n[fmt.javascript]\nsemi = false\n");
    let output = command(dir.path(), &["fmt"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", shown(&output));
    assert_eq!(read(dir.path(), "hooks/pre-commit"), SHELL);
    assert_eq!(read(dir.path(), "bin/serve"), TIDY_NODE.replace(';', ""));
}

#[test]
fn ruff_settings_choose_among_the_python_scripts() {
    let dir = project("");
    std::fs::write(
        dir.path().join("ruff.toml"),
        "include = [\"tools/**/*.py\"]\n",
    )
    .unwrap();
    std::fs::create_dir_all(dir.path().join("tools")).unwrap();
    std::fs::write(dir.path().join("tools/run"), PYTHON).unwrap();
    let output = command(dir.path(), &["fmt"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", shown(&output));
    assert_eq!(read(dir.path(), "bin/manage"), PYTHON);
    assert_eq!(read(dir.path(), "tools/run"), TIDY_PYTHON);
}

#[test]
fn lint_reads_them_in_a_project_and_by_name() {
    let dir = project("");
    let all = found(dir.path(), &["lint", "--format", "json"]);
    for (path, rule) in [
        ("hooks/pre-commit", "shellcheck/SC2086"),
        ("bin/manage", "ruff/F401"),
        ("bin/task", "rubocop/Layout/ExtraSpacing"),
        ("bin/serve", "oxlint/eslint/no-debugger"),
        ("bin/console", "mago/array-style"),
    ] {
        assert!(has(&all, path, rule), "{path} {rule}: {all:?}");
        let named = found(dir.path(), &["lint", "--format", "json", path]);
        assert!(has(&named, path, rule), "{path} {rule}: {named:?}");
        assert!(named.iter().all(|(at, _)| at == path), "{named:?}");
    }
    for (path, _) in &all {
        assert!(
            !["bin/report", "gradlew"].contains(&path.as_str()),
            "{all:?}"
        );
    }
}

#[test]
fn check_uses_the_rules_of_their_language() {
    let dir = project("preset = \"none\"\n\n[rules]\ndebug-leftovers = \"error\"\n");
    std::fs::write(
        dir.path().join("bin/manage"),
        "#!/usr/bin/env python3\nbreakpoint()\n",
    )
    .unwrap();
    let all = found(dir.path(), &["check", "--format", "json"]);
    let expected =
        ["bin/manage", "bin/serve"].map(|path| (path.to_owned(), "debug-leftovers".to_owned()));
    assert_eq!(all, expected);
}

#[test]
fn a_name_that_tells_the_language_counts_more_than_the_first_line() {
    let dir = project("");
    let root = dir.path();
    let image = "#!/usr/bin/env python3\nFROM python:3.13\nCMD exec serve\n";
    for name in ["Dockerfile", "app/Containerfile"] {
        std::fs::create_dir_all(root.join("app")).unwrap();
        std::fs::write(root.join(name), image).unwrap();
        let found = found(root, &["lint", "--output-format", "json", name]);
        assert!(has(&found, name, "hadolint/DL3025"), "{name}: {found:?}");
        assert!(
            found.iter().all(|(_, rule)| !rule.starts_with("ruff/")),
            "{name}: {found:?}"
        );
    }
    std::fs::write(
        root.join("Makefile"),
        "#!/usr/bin/env python3\nall:\n\techo a\n",
    )
    .unwrap();
    let output = command(root, &["fmt", "--check", "."]).output().unwrap();
    let said = shown(&output);
    for name in ["Dockerfile", "Containerfile", "Makefile"] {
        assert!(!said.contains(name), "{name}: {said}");
    }
}
