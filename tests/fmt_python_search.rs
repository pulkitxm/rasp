use std::path::Path;
use std::process::Command;

const UGLY: &str = "x = [1,\n 2]\nif x :\n  y = 'a'\n";

const NOTEBOOK: &str = r#"{
 "cells": [
  {
   "cell_type": "code",
   "execution_count": null,
   "id": "a",
   "metadata": {"big": 123456789012345678901234567890},
   "outputs": [],
   "source": ["x=1"]
  }
 ],
 "metadata": {},
 "nbformat": 4,
 "nbformat_minor": 5
}
"#;

const FILES: &[(&str, &str)] = &[
    ("top.py", UGLY),
    ("wide/ruff.toml", "indent-width = 2\n"),
    ("wide/a.py", UGLY),
    (
        "quiet/pyproject.toml",
        "[tool.ruff.format]\nexclude = [\"left.py\"]\nquote-style = \"single\"\n",
    ),
    ("quiet/left.py", UGLY),
    ("quiet/b.pyi", UGLY),
    ("hidden/.ruff.toml", "extend-exclude = [\"gone\"]\n"),
    ("hidden/gone/c.py", UGLY),
    ("hidden/kept.py", UGLY),
    ("book.ipynb", NOTEBOOK),
    ("docs/page.md", "# Page\n\n```python\nx = 'a'\n```\n"),
    ("docs/.md", "x\n"),
];

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (rel, text) in FILES {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn fmt(root: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("fmt")
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap();
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn is_config(rel: &str) -> bool {
    Path::new(rel).extension().is_some_and(|ext| ext == "toml")
}

fn texts(root: &Path) -> Vec<String> {
    FILES
        .iter()
        .map(|(rel, _)| std::fs::read_to_string(root.join(rel)).unwrap())
        .collect()
}

#[test]
fn a_whole_project_is_formatted_like_each_of_its_files() {
    let whole = project();
    let single = project();
    assert_eq!(fmt(whole.path(), &[]).0, Some(0));
    for (rel, _) in FILES {
        let formatted = !matches!(*rel, "quiet/left.py" | "hidden/gone/c.py");
        if formatted && !is_config(rel) && !rel.ends_with("/.md") {
            assert_eq!(fmt(single.path(), &[rel]).0, Some(0), "{rel}");
        }
    }
    let (whole, single) = (texts(whole.path()), texts(single.path()));
    for (((rel, before), whole), single) in FILES.iter().zip(&whole).zip(&single) {
        if !is_config(rel) {
            assert_eq!(whole, single, "{rel}");
        }
        if matches!(*rel, "quiet/left.py" | "hidden/gone/c.py") {
            assert_eq!(whole, before, "{rel}");
        }
    }
    assert!(whole[2].contains("  y = \"a\""), "{}", whole[2]);
    assert!(whole[5].contains("y = 'a'"), "{}", whole[5]);
    assert!(whole[9].contains("123456789012345678901234567890"));
    assert!(whole[10].contains("x = \"a\""), "{}", whole[10]);
}

#[test]
fn verbose_output_says_why_a_file_is_included_or_not() {
    let dir = project();
    let (_, _, stderr) = fmt(dir.path(), &["--check", "-v"]);
    assert!(stderr.contains("Included path via `include`"), "{stderr}");
    assert!(
        stderr.contains("Ignored path via `extend-exclude`"),
        "{stderr}"
    );
}

#[test]
fn markdown_that_is_read_as_python_still_reports_its_errors() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::create_dir_all(dir.path().join("pkg")).unwrap();
    std::fs::write(dir.path().join("pkg/a.py"), "x = 1\n").unwrap();
    std::fs::write(dir.path().join("z.md"), "x = (\n").unwrap();
    let (code, stdout, stderr) = fmt(dir.path(), &["--extension", "md:python", "z.md", "pkg"]);
    assert_eq!(code, Some(2), "{stdout}{stderr}");
    assert!(stderr.contains("Failed to parse z.md"), "{stdout}{stderr}");
}

#[test]
fn markdown_that_is_read_as_python_is_formatted_as_python_only() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    let page = dir.path().join("z.md");
    std::fs::write(&page, "*  a, b  = c\n").unwrap();
    let args = ["--extension", "md:python", "z.md"];
    let (code, stdout, stderr) = fmt(dir.path(), &["--check", args[0], args[1], args[2]]);
    assert_eq!(code, Some(1), "{stdout}{stderr}");
    assert!(
        stdout.contains("1 file would be reformatted"),
        "{stdout}{stderr}"
    );
    for _ in 0..2 {
        assert_eq!(fmt(dir.path(), &args).0, Some(0));
        assert_eq!(std::fs::read_to_string(&page).unwrap(), "*a, b = c\n");
    }
    #[cfg(unix)]
    {
        let links = tempfile::tempdir().unwrap();
        let link = links.path().join("link");
        std::os::unix::fs::symlink(dir.path(), &link).unwrap();
        std::fs::write(&page, "*  a, b  = c\n").unwrap();
        let named = link.join("z.md");
        let args = [args[0], args[1], named.to_str().unwrap()];
        assert_eq!(fmt(dir.path(), &args).0, Some(0));
        assert_eq!(std::fs::read_to_string(&page).unwrap(), "*a, b = c\n");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_folder_named_like_markdown_that_cannot_be_read_is_named() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().unwrap();
    let locked = dir.path().join("notes.md");
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::create_dir_all(&locked).unwrap();
    std::fs::write(dir.path().join("a.py"), "x = 1\n").unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    let readable = std::fs::read_dir(&locked).is_ok();
    let (code, stdout, stderr) = fmt(dir.path(), &["--check"]);
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    if readable {
        assert_eq!(code, Some(0), "{stdout}{stderr}");
    } else {
        assert_eq!(code, Some(2), "{stdout}{stderr}");
        assert!(
            stdout.contains("notes.md") || stderr.contains("notes.md"),
            "{stdout}{stderr}"
        );
    }
}

fn cached(root: &Path, cache: &Path, args: &[&str]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("fmt")
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RUFF_CACHE_DIR", cache)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    (output.status.code(), text)
}

fn cache_files(cache: &Path) -> Vec<std::ffi::OsString> {
    let mut found = Vec::new();
    let mut dirs = vec![cache.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            if entry.path().is_dir() {
                dirs.push(entry.path());
            } else if entry.file_name().to_string_lossy().parse::<u64>().is_ok() {
                found.push(entry.file_name());
            }
        }
    }
    found.sort();
    found
}

#[test]
fn a_whole_run_and_a_named_file_share_ruffs_cache() {
    let dir = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::write(dir.path().join("a.py"), "x = 1\n").unwrap();
    std::fs::write(dir.path().join("b.py"), "x = 1\n").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(2300));
    assert_eq!(cached(dir.path(), cache.path(), &["--check"]).0, Some(0));
    let whole = cache_files(cache.path());
    assert_eq!(whole.len(), 1);
    assert_eq!(
        cached(dir.path(), cache.path(), &["--check", "a.py"]).0,
        Some(0)
    );
    assert_eq!(cache_files(cache.path()), whole);
}

#[test]
fn files_in_a_folder_named_like_markdown_are_formatted_with_its_settings() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::create_dir_all(dir.path().join("notes.md")).unwrap();
    std::fs::write(dir.path().join("a.py"), UGLY).unwrap();
    std::fs::write(dir.path().join("notes.md/ruff.toml"), "indent-width = 2\n").unwrap();
    std::fs::write(dir.path().join("notes.md/b.py"), UGLY).unwrap();
    std::fs::write(dir.path().join("notes.md/c.md"), "# c\n").unwrap();
    let (code, stdout, stderr) = fmt(dir.path(), &["--check"]);
    assert_eq!(code, Some(1), "{stdout}{stderr}");
    assert!(stdout.contains("a.py"), "{stdout}{stderr}");
    let shown = stdout.replace('\\', "/");
    assert!(shown.contains("notes.md/b.py"), "{stdout}{stderr}");
    assert!(stdout.contains("\n3 +   y = \"a\""), "{stdout}{stderr}");
}

#[test]
fn one_file_that_is_too_deep_leaves_the_others_formatted() {
    let dir = project();
    let deep = format!("x = {}{}\n", "(".repeat(3_000), ")".repeat(3_000));
    std::fs::write(dir.path().join("deep.py"), &deep).unwrap();
    let (code, stdout, stderr) = fmt(dir.path(), &[]);
    assert_eq!(code, Some(2), "{stdout}{stderr}");
    assert!(stderr.contains("deep.py"), "{stdout}{stderr}");
    let whole = project();
    assert_eq!(fmt(whole.path(), &[]).0, Some(0));
    assert_eq!(texts(dir.path()), texts(whole.path()));
    let left = std::fs::read_to_string(dir.path().join("deep.py")).unwrap();
    assert_eq!(left, deep);
}

#[test]
fn a_target_after_two_dashes_is_formatted() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::write(dir.path().join("a.py"), "x=1\n").unwrap();
    let (code, stdout, stderr) = fmt(dir.path(), &["--", "a.py"]);
    assert_eq!(code, Some(0), "{stdout}{stderr}");
    let text = std::fs::read_to_string(dir.path().join("a.py")).unwrap();
    assert_eq!(text, "x = 1\n");
}
