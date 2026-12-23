#![cfg(feature = "python")]

use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (rel, body) in files {
        write(dir.path(), rel, body);
    }
    dir
}

fn write(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

fn rasp(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json"])
        .args(args)
        .current_dir(root)
        .env("RASP_CACHE_DIR", root.join(".cache"))
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn found(output: &Output) -> Vec<(String, String)> {
    let report: Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {output:?}"));
    report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|found| {
            (
                found["path"].as_str().unwrap().to_owned(),
                found["rule"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn warnings(output: &Output) -> Vec<String> {
    String::from_utf8_lossy(&output.stderr)
        .lines()
        .filter(|line| line.contains("noqa"))
        .map(str::to_owned)
        .collect()
}

#[track_caller]
fn same_as_fresh(root: &Path) -> Output {
    let warm = rasp(root, &[]);
    let fresh = rasp(root, &["--no-cache"]);
    assert_eq!(found(&warm), found(&fresh));
    assert_eq!(warm.status.code(), fresh.status.code());
    assert_eq!(warnings(&warm), warnings(&fresh));
    warm
}

#[test]
fn a_changed_nested_config_is_noticed() {
    let dir = project(&[
        ("ruff.toml", "[lint]\nselect = [\"E501\"]\n"),
        ("pkg/__init__.py", ""),
        ("pkg/sub/__init__.py", ""),
        ("pkg/sub/a.py", "import os\n"),
        ("pkg/sub/ruff.toml", "[lint]\nselect = [\"W\"]\n"),
    ]);
    assert!(found(&same_as_fresh(dir.path())).is_empty());
    write(
        dir.path(),
        "pkg/sub/ruff.toml",
        "[lint]\nselect = [\"F\"]\n",
    );
    assert_eq!(
        found(&same_as_fresh(dir.path())),
        [("pkg/sub/a.py".to_owned(), "ruff/F401".to_owned())]
    );
}

#[test]
fn a_new_module_changes_the_import_order_of_an_unchanged_file() {
    let dir = project(&[
        ("ruff.toml", "[lint]\nselect = [\"I\"]\n"),
        ("a.py", "import alpha\nimport requests\n"),
    ]);
    assert!(found(&same_as_fresh(dir.path())).is_empty());
    write(dir.path(), "alpha/one.py", "");
    assert_eq!(
        found(&same_as_fresh(dir.path())),
        [("a.py".to_owned(), "ruff/I001".to_owned())]
    );
    std::fs::remove_dir_all(dir.path().join("alpha")).unwrap();
    assert!(found(&same_as_fresh(dir.path())).is_empty());
}

#[test]
fn a_new_submodule_file_changes_the_import_order() {
    let dir = project(&[
        ("ruff.toml", "src = [\"src\"]\n[lint]\nselect = [\"I\"]\n"),
        ("src/alpha/keep.py", ""),
        ("a.py", "import alpha.sub\nimport requests\n"),
    ]);
    assert!(found(&same_as_fresh(dir.path())).is_empty());
    write(dir.path(), "src/alpha/sub.pyi", "");
    assert_eq!(
        found(&same_as_fresh(dir.path())),
        [("a.py".to_owned(), "ruff/I001".to_owned())]
    );
}

#[test]
fn a_warning_about_a_clean_file_is_repeated() {
    let dir = project(&[("a.py", "import os  # noqa: \n\nprint(os)\n")]);
    let first = rasp(dir.path(), &["--quiet"]);
    assert!(first.status.success(), "{first:?}");
    for _ in 0..2 {
        let run = same_as_fresh(dir.path());
        assert!(found(&run).is_empty());
        assert_eq!(warnings(&run).len(), 1, "{run:?}");
    }
}

#[test]
fn findings_outlive_other_changes_and_go_away_when_fixed() {
    let dir = project(&[
        ("a.py", "import os\n"),
        ("b.py", "\u{feff}x = '\u{1f600}'; import sys\r\n"),
        ("c d.py", "def broken(:\n"),
        ("e.py", "import os\nassert (1, 'x')"),
    ]);
    let first = rasp(dir.path(), &[]);
    assert_eq!(first.status.code(), Some(1));
    assert_eq!(found(&same_as_fresh(dir.path())), found(&first));
    write(dir.path(), "a.py", "x = 1\n");
    let later = same_as_fresh(dir.path());
    assert_eq!(found(&later).len(), found(&first).len() - 1);
    write(dir.path(), "a.py", "import re\n");
    assert_eq!(found(&same_as_fresh(dir.path())), found(&first));
}

#[test]
fn fixing_after_a_remembered_run_still_fixes() {
    let dir = project(&[("a.py", "import os\n\nprint(undefined)\n")]);
    let first = found(&rasp(dir.path(), &["--no-fix"]));
    assert_eq!(first.len(), 2);
    assert_eq!(found(&rasp(dir.path(), &["--no-fix"])), first);
    let fixed = rasp(dir.path(), &["--fix"]);
    assert_eq!(found(&fixed), [("a.py".to_owned(), "ruff/F821".to_owned())]);
    let after = std::fs::read_to_string(dir.path().join("a.py")).unwrap();
    assert!(!after.contains("import os"), "{after}");
    assert_eq!(found(&same_as_fresh(dir.path())), found(&fixed));
}

#[test]
fn a_file_moved_into_a_package_is_judged_again() {
    let dir = project(&[
        ("ruff.toml", "[lint]\nselect = [\"INP\"]\n"),
        ("pkg/a.py", "x = 1\n"),
    ]);
    assert_eq!(found(&same_as_fresh(dir.path())).len(), 1);
    write(dir.path(), "pkg/__init__.py", "");
    assert!(found(&same_as_fresh(dir.path())).is_empty());
    std::fs::remove_file(dir.path().join("pkg/__init__.py")).unwrap();
    assert_eq!(found(&same_as_fresh(dir.path())).len(), 1);
}

#[test]
fn a_run_from_a_subfolder_names_files_from_there() {
    let dir = project(&[("pkg/a.py", "import os\n")]);
    let above = found(&same_as_fresh(dir.path()));
    let below = found(&same_as_fresh(&dir.path().join("pkg")));
    assert_eq!(above.len(), 1);
    assert_eq!(below.len(), 1);
    assert_eq!(found(&same_as_fresh(dir.path())), above);
}

#[test]
fn a_syntax_error_keeps_its_rule_below_a_nested_preview_config() {
    let dir = project(&[
        ("ruff.toml", "[lint]\nselect = [\"F\"]\n"),
        (
            "sub/ruff.toml",
            "preview = true\n[lint]\nselect = [\"F\"]\n",
        ),
        ("sub/a.py", "def broken(:\n"),
    ]);
    let first = found(&rasp(dir.path(), &["--no-fix"]));
    assert!(!first.is_empty());
    assert_eq!(found(&same_as_fresh(dir.path())), first);
    write(
        dir.path(),
        "ruff.toml",
        "preview = true\n[lint]\nselect = [\"F\"]\n",
    );
    let after = found(&same_as_fresh(dir.path()));
    assert_eq!(found(&same_as_fresh(dir.path())), after);
    assert_ne!(after, first);
}
