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

fn settle() {
    std::thread::sleep(std::time::Duration::from_millis(2100));
}

#[track_caller]
fn same_as_fresh(root: &Path) -> Output {
    settle();
    let first = rasp(root, &[]);
    let warm = rasp(root, &[]);
    let fresh = rasp(root, &["--no-cache"]);
    for run in [&first, &warm] {
        assert_eq!(found(run), found(&fresh));
        assert_eq!(run.status.code(), fresh.status.code());
        assert_eq!(warnings(run), warnings(&fresh));
    }
    warm
}

fn checked(output: &Output) -> usize {
    String::from_utf8_lossy(&output.stderr)
        .lines()
        .filter(|line| line.contains("Checking: "))
        .count()
}

fn cache_files(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(cache_files(&path));
        } else if path
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|name| name.to_string_lossy().starts_with("rasp-"))
        {
            files.push(path);
        }
    }
    files
}

#[test]
fn an_unchanged_file_is_checked_only_once() {
    let dir = project(&[("a.py", "import os\n"), ("b.py", "x = 1\n")]);
    settle();
    assert_eq!(checked(&rasp(dir.path(), &["-v"])), 2);
    assert_eq!(checked(&rasp(dir.path(), &["-v"])), 0);
    assert_eq!(checked(&rasp(dir.path(), &["-v", "--no-cache"])), 2);
    let without = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "-v"])
        .current_dir(dir.path())
        .env("RASP_CACHE_DIR", dir.path().join(".cache"))
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap();
    assert_eq!(checked(&without), 2, "{without:?}");
    write(dir.path(), "b.py", "y = 1\n");
    assert_eq!(checked(&rasp(dir.path(), &["-v"])), 1);
    assert_eq!(checked(&rasp(dir.path(), &["-v"])), 1);
}

#[test]
fn a_damaged_cache_file_never_changes_the_report() {
    let dir = project(&[("a.py", "import os\n\nprint(undefined)\n")]);
    let first = found(&same_as_fresh(dir.path()));
    assert_eq!(first.len(), 2);
    let files = cache_files(&dir.path().join(".cache"));
    assert_ne!(files.len(), 0);
    for file in files {
        let whole = std::fs::read(&file).unwrap();
        let mut flipped: Vec<Vec<u8>> = (0..whole.len())
            .step_by(41)
            .map(|at| {
                let mut bytes = whole.clone();
                if let Some(byte) = bytes.get_mut(at) {
                    *byte ^= 1;
                }
                bytes
            })
            .collect();
        flipped.push(Vec::new());
        flipped.push(whole.iter().copied().take(100).collect());
        for bytes in flipped {
            std::fs::write(&file, bytes).unwrap();
            assert_eq!(found(&rasp(dir.path(), &[])), first);
            assert_eq!(found(&rasp(dir.path(), &[])), first);
        }
    }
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
    assert_eq!(found(&same_as_fresh(dir.path())).len(), 0);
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
    assert_eq!(found(&same_as_fresh(dir.path())).len(), 0);
    write(dir.path(), "alpha/one.py", "");
    assert_eq!(
        found(&same_as_fresh(dir.path())),
        [("a.py".to_owned(), "ruff/I001".to_owned())]
    );
    std::fs::remove_dir_all(dir.path().join("alpha")).unwrap();
    assert_eq!(found(&same_as_fresh(dir.path())).len(), 0);
}

#[test]
fn a_new_submodule_file_changes_the_import_order() {
    let dir = project(&[
        ("ruff.toml", "src = [\"src\"]\n[lint]\nselect = [\"I\"]\n"),
        ("src/alpha/keep.py", ""),
        ("a.py", "import alpha.sub\nimport requests\n"),
    ]);
    assert_eq!(found(&same_as_fresh(dir.path())).len(), 0);
    write(dir.path(), "src/alpha/sub.pyi", "");
    assert_eq!(
        found(&same_as_fresh(dir.path())),
        [("a.py".to_owned(), "ruff/I001".to_owned())]
    );
}

#[test]
fn a_warning_about_a_clean_file_is_repeated() {
    let dir = project(&[("a.py", "import os  # noqa: \n\nprint(os)\n")]);
    settle();
    let first = rasp(dir.path(), &["--quiet"]);
    assert!(first.status.success(), "{first:?}");
    for _ in 0..2 {
        let run = same_as_fresh(dir.path());
        assert_eq!(found(&run).len(), 0);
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
    settle();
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
    assert_eq!(found(&same_as_fresh(dir.path())).len(), 0);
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
    settle();
    let first = found(&rasp(dir.path(), &["--no-fix"]));
    assert_ne!(first.len(), 0);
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

#[test]
fn a_remembered_run_names_the_same_left_out_folders_and_counts_the_same_files() {
    let dir = project(&[
        ("a.py", "import os\n"),
        ("dist/b.py", "import os\n"),
        ("site-packages/c.py", "import os\n"),
        ("vendor/d.py", "import os\n"),
    ]);
    let warm = same_as_fresh(dir.path());
    let fresh = rasp(dir.path(), &["--no-cache"]);
    let report = |output: &Output| -> Value { serde_json::from_slice(&output.stdout).unwrap() };
    let (warm, fresh) = (report(&warm), report(&fresh));
    for key in ["filesChecked", "leftOut", "partlyLeftOut", "skipped"] {
        assert_eq!(warm[key], fresh[key], "{key}");
    }
    assert_eq!(warm["filesChecked"], 1);
    assert_eq!(
        warm["leftOut"],
        serde_json::json!(["site-packages", "vendor"])
    );
    assert_eq!(warm["partlyLeftOut"][0]["path"], "dist");
}

#[test]
fn a_remembered_format_check_names_the_same_left_out_folders() {
    let dir = project(&[
        ("a.py", "x = 1\n"),
        ("dist/b.py", "y = 1\n"),
        ("vendor/d.py", "z = 1\n"),
    ]);
    settle();
    let check = || {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", "--check"])
            .current_dir(dir.path())
            .env("RASP_CACHE_DIR", dir.path().join(".cache"))
            .env("NO_COLOR", "1")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        text.lines()
            .filter(|line| !line.starts_with("Scanned "))
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let first = check();
    assert!(
        first.iter().any(|line| line.contains("dist, vendor")),
        "{first:?}"
    );
    assert_eq!(check(), first);
}
