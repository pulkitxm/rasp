use std::path::Path;
use std::process::Command;

const SOURCE: &str = "def f():
\t\"\"\"Text.

\tExample::

\t\t\tfirst = second(third_argument, fourth_argument, fifth_argument, sixth_one)
\t\"\"\"
";

const SETTLED: &str = "def f():
    \"\"\"Text.

    Example::

                           first = second(
                               third_argument,
                               fourth_argument,
                               fifth_argument,
                               sixth_one,
                           )
    \"\"\"
";

fn fmt(root: &Path, args: &[&str]) -> Option<i32> {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("fmt")
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
        .status
        .code()
}

#[test]
fn code_in_a_docstring_with_tabs_settles_in_one_run() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::write(
        dir.path().join("ruff.toml"),
        "[format]\ndocstring-code-format = true\n",
    )
    .unwrap();
    let file = dir.path().join("a.py");
    std::fs::write(&file, SOURCE).unwrap();
    assert_eq!(fmt(dir.path(), &["a.py"]), Some(0));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), SETTLED);
    assert_eq!(fmt(dir.path(), &["--check", "a.py"]), Some(0));
}

#[test]
fn code_in_a_docstring_of_a_notebook_settles_in_one_run() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::write(
        dir.path().join("ruff.toml"),
        "[format]\ndocstring-code-format = true\n",
    )
    .unwrap();
    let notebook = serde_json::json!({
        "cells": [{
            "cell_type": "code", "execution_count": null, "id": "a",
            "metadata": {}, "outputs": [], "source": SOURCE
        }],
        "metadata": { "language_info": { "name": "python" } },
        "nbformat": 4,
        "nbformat_minor": 5
    });
    let file = dir.path().join("a.ipynb");
    std::fs::write(&file, notebook.to_string()).unwrap();
    assert_eq!(fmt(dir.path(), &["a.ipynb"]), Some(0));
    let written = std::fs::read_to_string(&file).unwrap();
    assert!(written.contains("first = second(\\n"), "{written}");
    assert_eq!(fmt(dir.path(), &["--check", "a.ipynb"]), Some(0));
}
