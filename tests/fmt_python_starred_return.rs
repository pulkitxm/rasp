#![cfg(feature = "python")]

use std::path::Path;
use std::process::{Command, Output};

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (rel, body) in files {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }
    dir
}

fn rasp(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("RASP_CACHE_DIR", root.join(".cache"))
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn said(output: &Output) -> String {
    let text = |bytes: &[u8]| -> String {
        String::from_utf8_lossy(bytes)
            .lines()
            .filter(|line| !line.contains("debug build") && !line.starts_with("Scanned"))
            .flat_map(|line| [line, "\n"])
            .collect()
    };
    format!(
        "{:?}\n{}{}",
        output.status.code(),
        text(&output.stdout),
        text(&output.stderr)
    )
}

#[test]
fn a_file_that_the_layout_would_break_stays_as_written() {
    let text = format!(
        "def f(*args):\n    return*\"{} *\"\n\nx  = 1\n",
        "long ".repeat(20)
    );
    let place = project(&[("star.py", &text), ("ugly.py", "x  = 1\n")]);
    for _ in 0..2 {
        let output = rasp(place.path(), &["fmt"]);
        let said = said(&output);
        assert_eq!(output.status.code(), Some(2), "{said}");
        assert!(
            said.contains("star.py:2:11: Starred expression cannot be used here"),
            "{said}"
        );
        assert_eq!(
            std::fs::read_to_string(place.path().join("star.py")).unwrap(),
            text
        );
        assert_eq!(
            std::fs::read_to_string(place.path().join("ugly.py")).unwrap(),
            "x = 1\n"
        );
    }
}

#[test]
fn a_notebook_that_the_layout_would_break_stays_as_written() {
    let cell = |source: &str| {
        serde_json::json!({
            "cell_type": "code",
            "execution_count": null,
            "id": format!("cell-{}", source.len()),
            "metadata": {},
            "outputs": [],
            "source": [source],
        })
    };
    let star = format!("def f():\n    return*\"{}\"", "long ".repeat(25));
    let text = serde_json::json!({
        "cells": [cell("x  = 1"), cell(&star)],
        "metadata": {"language_info": {"name": "python"}},
        "nbformat": 4,
        "nbformat_minor": 5,
    })
    .to_string();
    let place = project(&[("star.ipynb", &text)]);
    for _ in 0..2 {
        let output = rasp(place.path(), &["fmt"]);
        let said = said(&output);
        assert_eq!(output.status.code(), Some(2), "{said}");
        assert!(said.contains("star.ipynb"), "{said}");
        assert!(
            said.contains("Starred expression cannot be used here"),
            "{said}"
        );
        assert_eq!(
            std::fs::read_to_string(place.path().join("star.ipynb")).unwrap(),
            text
        );
    }
}
