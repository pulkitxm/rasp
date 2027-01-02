#![cfg(feature = "python")]

use std::path::Path;
use std::process::Command;

fn write(root: &Path, files: &[(&str, &str)]) {
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

fn findings(files: &[(&str, &str)], args: &[&str]) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), files);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["deadcode", "--reporter", "json"])
        .args(args)
        .current_dir(dir.path())
        .env("RASP_NO_CACHE", "1")
        .env_remove("VIRTUAL_ENV")
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let mut found: Vec<String> = report["python"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|finding| {
            format!(
                "{}:{} {}",
                finding["file"].as_str().unwrap().replace('\\', "/"),
                finding["line"],
                finding["message"].as_str().unwrap()
            )
        })
        .collect();
    found.sort();
    found
}

const PROJECT: (&str, &str) = ("pyproject.toml", "[tool.other]\n");

#[test]
fn a_condition_that_always_holds_and_is_unreachable_itself_is_reported_twice() {
    let code =
        "def f():\n    if True:\n        return 1\n    if True:\n        return 2\n\n\nf()\n";
    assert_eq!(
        findings(&[PROJECT, ("a.py", code)], &[]),
        [
            "a.py:2 redundant if-condition",
            "a.py:4 redundant if-condition",
            "a.py:4 unreachable code after 'if'"
        ]
    );
}

#[test]
fn a_decorator_in_parentheses_starts_at_its_expression() {
    let code = "import functools\n\n\n@(\n    functools.cache\n)\ndef idle():\n    return 1\n";
    assert_eq!(
        findings(&[PROJECT, ("a.py", code)], &[]),
        ["a.py:5 unused function 'idle'"]
    );
}

#[test]
fn carriage_returns_alone_end_lines() {
    assert_eq!(
        findings(&[PROJECT, ("a.py", "x = 1\rprint(x)\rimport os\r")], &[]),
        ["a.py:3 unused import 'os'"]
    );
}

#[test]
fn a_named_folder_follows_the_vulture_settings_of_the_current_one() {
    let files = [
        (
            "pyproject.toml",
            "[tool.vulture]\nignore_names = [\"legacy_*\"]\npaths = [\"other\"]\n",
        ),
        (
            "src/a.py",
            "def legacy_one():\n    return 1\n\n\ndef idle():\n    return 2\n",
        ),
        ("other/b.py", "import os\n"),
    ];
    assert_eq!(
        findings(&files, &["src"]),
        ["src/a.py:5 unused function 'idle'"]
    );
    let mut own = files.to_vec();
    own.push(("src/pyproject.toml", "[tool.vulture]\nignore_names = []\n"));
    assert_eq!(
        findings(&own, &["src"]),
        [
            "src/a.py:1 unused function 'legacy_one'",
            "src/a.py:5 unused function 'idle'"
        ]
    );
}

#[test]
fn installed_packages_are_not_part_of_a_project() {
    assert_eq!(
        findings(
            &[
                PROJECT,
                ("a.py", "import os\n"),
                (".venv/pyvenv.cfg", "home = /usr/bin\n"),
                (".venv/lib/python3.14/site-packages/b.py", "import os\n"),
                ("web/node_modules/node-gyp/c.py", "import os\n"),
            ],
            &[]
        ),
        ["a.py:1 unused import 'os'"]
    );
}

#[test]
fn files_beside_a_nested_project_are_analyzed_too() {
    let files = [
        ("api/pyproject.toml", "[tool.other]\n"),
        (
            "api/a.py",
            "from scripts import helper\n\n\ndef idle():\n    return helper()\n",
        ),
        (
            "scripts/__init__.py",
            "def helper():\n    return 1\n\n\ndef spare():\n    return 2\n",
        ),
    ];
    let expected = [
        "api/a.py:4 unused function 'idle'",
        "scripts/__init__.py:5 unused function 'spare'",
    ];
    assert_eq!(findings(&files, &[]), expected);
    assert_eq!(findings(&files, &["--lang", "python"]), expected);
}

#[test]
fn python_files_beside_a_nested_project_of_another_language_are_analyzed() {
    let files = [
        ("web/package.json", "{\"name\":\"web\"}\n"),
        ("scripts/a.py", "import os\n"),
    ];
    assert_eq!(findings(&files, &[]), ["scripts/a.py:1 unused import 'os'"]);
}

#[test]
fn files_in_hidden_folders_count_without_a_manifest_at_the_root() {
    assert_eq!(
        findings(
            &[
                ("api/pyproject.toml", "[tool.other]\n"),
                ("api/a.py", "print(1)\n"),
                (
                    ".github/scripts/check.py",
                    "import os\nfrom tools import run\n\nrun()\n"
                ),
                (
                    "tools.py",
                    "def run():\n    return 1\n\n\ndef idle():\n    return 2\n"
                ),
            ],
            &[]
        ),
        [
            ".github/scripts/check.py:1 unused import 'os'",
            "tools.py:5 unused function 'idle'"
        ]
    );
}

#[test]
fn every_named_folder_is_analyzed() {
    let files = [
        PROJECT,
        (
            "src/a.py",
            "def used():\n    return 1\n\n\ndef idle():\n    return 2\n",
        ),
        ("scripts/b.py", "import os\nfrom a import used\n\nused()\n"),
    ];
    let expected = [
        "scripts/b.py:1 unused import 'os'",
        "src/a.py:5 unused function 'idle'",
    ];
    assert_eq!(findings(&files, &["src", "scripts"]), expected);
    assert_eq!(
        findings(&files, &["--lang", "python", "src", "scripts"]),
        expected
    );
}

#[test]
fn a_named_folder_with_a_project_of_another_language_keeps_the_python_of_the_next() {
    assert_eq!(
        findings(
            &[
                ("web/package.json", "{\"name\":\"web\"}\n"),
                ("api/pyproject.toml", "[tool.other]\n"),
                ("api/a.py", "import os\n"),
            ],
            &["web", "api"]
        ),
        ["api/a.py:1 unused import 'os'"]
    );
}

#[test]
fn a_named_python_file_is_analyzed_beside_a_package_json() {
    let files = [
        ("package.json", "{\"name\":\"web\"}\n"),
        ("a.py", "import os\n"),
    ];
    assert_eq!(findings(&files, &["a.py"]), ["a.py:1 unused import 'os'"]);
    assert_eq!(
        findings(&files, &["--lang", "js,python", "a.py"]),
        ["a.py:1 unused import 'os'"]
    );
}

#[test]
fn a_notebook_with_magics_keeps_its_imports() {
    let cell = |source: &str| serde_json::json!({ "cell_type": "code", "metadata": {}, "outputs": [], "execution_count": null, "source": source });
    let notebook = serde_json::json!({
        "cells": [
            cell("%%bash\npip install -q requests\n"),
            cell("files = !ls\nfiles?\n"),
            cell("%%time\nimport requests\n"),
            cell("if files:\n    %matplotlib inline\nimport missing\n"),
            cell("%%writefile helper.py\nimport written\n"),
        ],
        "metadata": { "language_info": { "name": "python" } },
        "nbformat": 4,
        "nbformat_minor": 5
    });
    assert_eq!(
        findings(
            &[
                (
                    "pyproject.toml",
                    "[project]\nname = \"demo\"\ndependencies = [\"requests\"]\n"
                ),
                ("a.ipynb", &notebook.to_string()),
            ],
            &[]
        ),
        [
            "a.ipynb:11 'written' imported but missing from the dependency definitions",
            "a.ipynb:9 'missing' imported but missing from the dependency definitions",
        ]
    );
}

#[test]
fn a_python_file_that_does_not_parse_is_named_with_its_line() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        &[
            ("pyproject.toml", "[project]\nname = \"shop\"\n"),
            ("old.py", "import os\n\nprint \"total\", 1\n"),
        ],
    );
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("deadcode")
        .current_dir(dir.path())
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(said.contains(" at 3:7"), "{said}");
    assert!(!said.contains("byte range"), "{said}");
}
