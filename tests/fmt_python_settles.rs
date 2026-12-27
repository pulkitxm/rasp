#![cfg(feature = "python")]

use std::path::Path;
use std::process::Command;

const SOURCE: &str = r#"with ((a, b)):
    pass

with ((a,)):
    pass

double = [
    a
    for a in # why
    ((b))
]

allowed = (
    ".com"  # shops
    in command.script or ".edu" in command.script  # schools
)

text = first(second((
    f"""
    {a}
"""
)))
"#;

const SETTLED: &str = r#"with a, b:
    pass

with (
    a,
):
    pass

double = [
    a
    for a in (b)  # why
]

allowed = (
    ".com"  # shops
    in command.script
    or ".edu" in command.script  # schools
)

text = first(
    second(
        (
            f"""
    {a}
"""
        )
    )
)
"#;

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

fn notebook(code: &str) -> String {
    let cell = serde_json::json!({
        "cell_type": "code",
        "execution_count": null,
        "id": "a",
        "metadata": {},
        "outputs": [],
        "source": code.trim_end().split_inclusive('\n').collect::<Vec<_>>(),
    });
    let notebook = serde_json::json!({
        "cells": [cell],
        "metadata": {"language_info": {"name": "python"}},
        "nbformat": 4,
        "nbformat_minor": 5,
    });
    serde_json::to_string_pretty(&notebook).unwrap() + "\n"
}

#[test]
fn a_script_settles_in_one_run() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    let file = dir.path().join("a.py");
    std::fs::write(&file, SOURCE).unwrap();
    assert_eq!(fmt(dir.path(), &["a.py"]), Some(0));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), SETTLED);
    assert_eq!(fmt(dir.path(), &["--check", "a.py"]), Some(0));
}

#[test]
fn a_notebook_settles_in_one_run() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    let file = dir.path().join("a.ipynb");
    std::fs::write(&file, notebook(SOURCE)).unwrap();
    assert_eq!(fmt(dir.path(), &["a.ipynb"]), Some(0));
    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let lines = written["cells"][0]["source"].as_array().unwrap().iter();
    let code: String = lines.map(|line| line.as_str().unwrap()).collect();
    assert_eq!(code, SETTLED.trim_end());
    assert_eq!(fmt(dir.path(), &["--check", "a.ipynb"]), Some(0));
}

#[test]
fn a_script_that_never_settles_stays_as_written() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    let file = dir.path().join("a.py");
    let source = "def f():\n    pass\n# fmt: off\n\n# fmt: on\n\ndef g():\n    pass\n";
    std::fs::write(&file, source).unwrap();
    assert_eq!(fmt(dir.path(), &["a.py"]), Some(2));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), source);
}
