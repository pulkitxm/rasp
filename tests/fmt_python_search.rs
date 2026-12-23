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
        if formatted && !rel.ends_with(".toml") && !rel.ends_with("/.md") {
            assert_eq!(fmt(single.path(), &[rel]).0, Some(0), "{rel}");
        }
    }
    let (whole, single) = (texts(whole.path()), texts(single.path()));
    for (((rel, before), whole), single) in FILES.iter().zip(&whole).zip(&single) {
        if !rel.ends_with(".toml") {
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
fn ruff_does_not_search_the_project_a_second_time() {
    let dir = project();
    let searches = |args: &[&str]| {
        let (_, stdout, stderr) = fmt(dir.path(), args);
        assert!(stdout.contains("top.py"), "{stdout}{stderr}");
        stderr.matches("Included path via").count()
    };
    assert_eq!(searches(&["--check", "-v"]), 0);
    assert_eq!(searches(&["-v", "--diff"]), 0);
}
