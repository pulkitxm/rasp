use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const UGLY: &str = "x  =  1\nputs  \"a\"\n";
const LAID_OUT: &str = "x = 1\nputs \"a\"\n";
const CONFIG: &str = "AllCops:\n  NewCops: disable\n  SuggestExtensions: false\n";
const SWALLOWED: [&str; 10] = [
    "-A --",
    "-A --cache-root",
    "-A -o",
    "--autocorrect-all --auto-gen-config --",
    "-A # --",
    "--list_enabled_cops_for",
    "--l-e-c-f",
    "-A --cache_root",
    "-a --c-r",
    "-A --explain",
];
const DROPPED: [&str; 6] = [
    "-aD",
    "--autocorrect-all",
    "-x",
    "--auto-gen-config",
    "--init",
    "--cache true --cache-root .",
];

fn official() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("RASP_PARITY_RUBOCOP") {
        return Some(PathBuf::from(path));
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "RASP_PARITY_RUBOCOP must point at the official rubocop in CI"
    );
    None
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("a project");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    write(&root, ".rubocop.yml", CONFIG);
    for (rel, text) in files {
        write(&root, rel, text);
    }
    (dir, root)
}

fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let bytes = std::fs::read(&path).unwrap();
                drop(files.insert(path, bytes));
            }
        }
    }
    files
}

fn rasp(root: &Path, rubocop: &Path, args: &[&str], options: Option<&str>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(args)
        .current_dir(root)
        .env("RASP_RUBOCOP", rubocop)
        .env("RASP_CACHE_DIR", root.parent().unwrap().join("cache"))
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("RUBOCOP_CACHE_ROOT")
        .env_remove("RUBOCOP_OPTS");
    if let Some(options) = options {
        _ = command.env("RUBOCOP_OPTS", options);
    }
    command.output().unwrap()
}

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn places(options: &str) -> [(Option<String>, Option<&str>); 2] {
    [(Some(options.to_owned()), None), (None, Some(options))]
}

#[test]
fn options_that_take_the_arguments_of_rasp_stop_the_run_and_write_nothing() {
    let Some(rubocop) = official() else {
        return;
    };
    for options in SWALLOWED {
        for (file, env) in places(options) {
            let (_dir, root) = project(&[("lib/a.rb", UGLY)]);
            if let Some(file) = &file {
                write(&root, ".rubocop", file);
            }
            let before = snapshot(&root);
            for args in [
                &["lint", "."][..],
                &["fmt", "--check", "."],
                &["fmt", "."],
                &["lint", "--fix", "."],
                &["lint", "lib/a.rb"],
                &["fmt", "lib/a.rb"],
            ] {
                let output = rasp(&root, &rubocop, args, env);
                let said = said(&output);
                assert!(!output.status.success(), "{options} {args:?}: {said}");
                assert!(
                    said.contains("rasp did not run RuboCop"),
                    "{options} {args:?}: {said}"
                );
                assert_eq!(snapshot(&root), before, "{options} {args:?}: {said}");
            }
        }
    }
}

#[test]
fn options_that_ask_rubocop_to_write_write_nothing() {
    let Some(rubocop) = official() else {
        return;
    };
    for options in DROPPED {
        for (file, env) in places(options) {
            let (_dir, root) = project(&[("lib/a.rb", UGLY)]);
            if let Some(file) = &file {
                write(&root, ".rubocop", file);
            }
            let before = snapshot(&root);
            let check = rasp(&root, &rubocop, &["fmt", "--check", "."], env);
            assert_eq!(check.status.code(), Some(1), "{options}: {}", said(&check));
            assert_eq!(snapshot(&root), before, "{options}: {}", said(&check));
            let lint = rasp(&root, &rubocop, &["lint", "."], env);
            assert!(
                said(&lint).contains("Layout/ExtraSpacing"),
                "{options}: {}",
                said(&lint)
            );
            assert_eq!(snapshot(&root), before, "{options}: {}", said(&lint));
            let format = rasp(&root, &rubocop, &["fmt", "."], env);
            assert!(format.status.success(), "{options}: {}", said(&format));
            let after = std::fs::read_to_string(root.join("lib/a.rb")).unwrap();
            assert_eq!(after.replace("\r\n", "\n"), LAID_OUT, "{options}");
            assert_eq!(snapshot(&root).len(), before.len(), "{options}");
        }
    }
}

#[test]
fn display_filters_of_the_project_hide_no_finding() {
    let Some(rubocop) = official() else {
        return;
    };
    let help = Command::new(&rubocop).arg("--help").output().unwrap();
    let mut filters = vec![
        "--display-only-correctable",
        "--display-only-safe-correctable",
        "--display-only-fail-level-offenses --fail-level error",
    ];
    if said(&help).contains("--max-offenses-per-cop") {
        filters.push("--max-offenses-per-cop 1");
    }
    for options in filters {
        for (file, env) in places(options) {
            let source = "def fooBar\nend\n\ndef bazQux\nend\n";
            let (_dir, root) = project(&[("lib/a.rb", source)]);
            if let Some(file) = &file {
                write(&root, ".rubocop", file);
            }
            for args in [&["lint", "."][..], &["lint", "--fix", "."]] {
                let lint = rasp(&root, &rubocop, args, env);
                let said = said(&lint);
                assert_eq!(
                    said.matches("Naming/MethodName").count(),
                    2,
                    "{options} {args:?}: {said}"
                );
            }
        }
    }
}

#[test]
fn a_layout_only_option_of_the_project_hides_no_finding() {
    let Some(rubocop) = official() else {
        return;
    };
    for options in [
        "-x",
        "-x --only Layout",
        "--only Layout -x",
        "-x --only Layout,Naming",
    ] {
        let source = "def f\n  [1,\n2]\nend\n";
        let (_dir, root) = project(&[("lib/a.rb", source), (".rubocop", options)]);
        let lint = rasp(&root, &rubocop, &["lint", "."], None);
        let said = said(&lint);
        assert!(said.contains("Layout/ArrayAlignment"), "{options}: {said}");
        assert_eq!(
            std::fs::read_to_string(root.join("lib/a.rb")).unwrap(),
            source
        );
    }
}

#[test]
fn an_option_that_ends_rubocop_before_it_reads_a_file_fails_the_run() {
    let Some(rubocop) = official() else {
        return;
    };
    for options in ["--*-completion-bash=x", "--*-completion-zsh"] {
        let (_dir, root) = project(&[("lib/a.rb", UGLY), (".rubocop", options)]);
        let before = snapshot(&root);
        for args in [
            &["lint", "."][..],
            &["lint", "--fix", "."],
            &["fmt", "--check", "."],
            &["fmt", "."],
        ] {
            let output = rasp(&root, &rubocop, args, None);
            let said = said(&output);
            assert!(!output.status.success(), "{options} {args:?}: {said}");
            assert_eq!(snapshot(&root), before, "{options} {args:?}: {said}");
        }
    }
}

#[cfg(unix)]
#[test]
fn a_fix_leaves_the_permissions_of_a_script_as_they_are() {
    use std::os::unix::fs::PermissionsExt as _;

    let Some(rubocop) = official() else {
        return;
    };
    let source = "#!/usr/bin/env ruby\n# frozen_string_literal: true\n\nx = 1\nputs x\n";
    let (_dir, root) = project(&[("lib/a.rb", source)]);
    let script = root.join("lib/a.rb");
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o644)).unwrap();
    let fixed = rasp(&root, &rubocop, &["lint", "--fix", "."], None);
    let said = said(&fixed);
    let mode = std::fs::metadata(&script).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o644, "{said}");
    assert!(said.contains("Lint/ScriptPermission"), "{said}");
}
