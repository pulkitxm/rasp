use std::path::Path;
use std::process::{Command, Stdio};

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn lint(dir: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--format", "concise"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).into_owned()
}

const FIX: [&str; 2] = ["--fix", "--unsafe-fixes"];

fn is_kept(files: &[(&str, &str)], name: &str, importer: &str) {
    is_kept_by(files, "F401", name, &format!("{importer} imports"));
}

fn is_kept_by(files: &[(&str, &str)], rule: &str, name: &str, importer: &str) {
    let dir = project(files);
    for args in [&FIX[..], &["--fix", "--unsafe-fixes", "--no-cache"]] {
        let said = lint(dir.path(), args);
        let (path, source) = files[0];
        let left = std::fs::read_to_string(dir.path().join(path)).unwrap();
        assert_eq!(left, source, "{said}");
        let reason = format!("(kept: {importer} `{name}` from this file)");
        assert!(said.contains(rule), "{said}");
        assert!(said.contains(&reason), "{said}");
    }
}

fn is_removed(files: &[(&str, &str)], expected: &str) {
    let dir = project(files);
    let said = lint(dir.path(), &FIX);
    let left = std::fs::read_to_string(dir.path().join(files[0].0)).unwrap();
    assert_eq!(left, expected, "{said}");
}

#[test]
fn an_import_that_another_file_takes_from_here_stays() {
    let uses = "from b import f\n\nf()\n";
    is_kept(
        &[("b.py", "from a import f\n"), ("c.py", uses)],
        "f",
        "c.py",
    );
    is_kept(&[("b.py", "import f\n"), ("c.py", uses)], "f", "c.py");
    is_kept(
        &[("b.py", "from a import g as f\n"), ("c.py", uses)],
        "f",
        "c.py",
    );
}

#[test]
fn every_way_to_take_it_counts() {
    for (path, text) in [
        (
            "c.py",
            "from b import (\n    g,\n    f,\n)\n\nprint(f, g)\n",
        ),
        ("c.py", "import b\n\nb.f()\n"),
        ("c.py", "import b as other\n\nother.f()\n"),
        ("c.py", "from b import *\n\nf()\n"),
        ("c.py", "def c():\n    from b import f\n\n    return f\n"),
        ("c.pyi", "from b import f as f\n"),
    ] {
        is_kept(&[("b.py", "from a import f\n"), (path, text)], "f", path);
    }
}

#[test]
fn files_of_a_package_find_each_other() {
    for (path, text) in [
        ("shop/c.py", "from .b import f\n\nf()\n"),
        ("shop/c.py", "from . import b\n\nb.f()\n"),
        ("shop/inner/c.py", "from ..b import f\n\nf()\n"),
        ("c.py", "from shop.b import f\n\nf()\n"),
        ("c.py", "import shop.b\n\nshop.b.f()\n"),
    ] {
        is_kept(
            &[("shop/b.py", "from .a import f\n"), (path, text)],
            "f",
            path,
        );
        is_kept(
            &[("shop/b.py", "from a import f\n"), (path, text)],
            "f",
            path,
        );
    }
    let init = ("shop/__init__.py", "from a import f\n");
    is_removed(&[init, ("c.py", "from shop import f\n\nf()\n")], init.1);
}

#[test]
fn an_import_that_nobody_takes_is_removed() {
    let source = "from a import f\n\nx = 1\n";
    let expected = "x = 1\n";
    for (path, text) in [
        ("c.py", "from b import x\n\nprint(x)\n"),
        ("c.py", "from d import f\n\nf()\n"),
        ("c.py", "import b\n\nprint(b.x)\n"),
    ] {
        is_removed(&[("b.py", source), (path, text)], &format!("\n{expected}"));
    }
}

#[test]
fn only_the_import_that_is_needed_stays() {
    is_removed(
        &[
            ("b.py", "import os\nfrom a import f, g\n\nx = 1\n"),
            ("c.py", "from b import f\n\nf()\n"),
        ],
        "from a import f\n\nx = 1\n",
    );
}

#[test]
fn the_other_file_is_found_when_only_one_file_is_fixed() {
    let dir = project(&[
        ("rasp.toml", ""),
        ("shop/b.py", "from a import f\n"),
        ("web/c.py", "from shop.b import f\n\nf()\n"),
    ]);
    let said = lint(dir.path(), &["--fix", "--unsafe-fixes", "shop/b.py"]);
    let left = std::fs::read_to_string(dir.path().join("shop/b.py")).unwrap();
    assert_eq!(left, "from a import f\n", "{said}");
    assert!(said.contains("web/c.py imports `f`"), "{said}");
}

#[test]
fn a_name_in_a_string_of_another_file_counts() {
    for (path, text, how) in [
        (
            "test_c.py",
            "from unittest.mock import patch\n\n\n@patch(\"shop.b.f\")\ndef test(f):\n    pass\n",
            "names",
        ),
        (
            "test_c.py",
            "def test(monkeypatch):\n    monkeypatch.setattr('shop.b.f.g', 1)\n",
            "names",
        ),
        (
            "test_c.py",
            "from shop import b\n\n\ndef test(monkeypatch):\n    monkeypatch.setattr(b, \"f\", 1)\n",
            "imports",
        ),
        (
            "c.py",
            "import importlib\n\nimportlib.import_module(\"shop.b\").f()\n",
            "names",
        ),
        (
            "setup.py",
            "from setuptools import setup\n\nsetup(entry_points={\"console_scripts\": [\"shop = shop.b:f\"]})\n",
            "names",
        ),
        (
            "setup.cfg",
            "[options.entry_points]\nconsole_scripts =\n    shop = shop.b:f\n",
            "names",
        ),
        (
            "pyproject.toml",
            "[project]\nname = \"shop\"\nversion = \"1.0.0\"\n\n[project.scripts]\nshop = \"shop.b:f\"\n",
            "names",
        ),
    ] {
        let files = [("shop/b.py", "from shop.a import f\n"), (path, text)];
        is_kept_by(&files, "F401", "f", &format!("{path} {how}"));
    }
}

#[test]
fn a_string_about_something_else_does_not_count() {
    for text in ["X = \"shop.c.f\"\n", "X = \"f\"\n", "X = \"shop.b.g\"\n"] {
        let b = ("shop/b.py", "from shop.a import f\n\nx = 1\n");
        is_removed(&[b, ("c.py", text)], "\nx = 1\n");
    }
}

#[test]
fn a_file_from_standard_input_keeps_it_too() {
    let source = "from a import f\nfrom a import g\n";
    let dir = project(&[("b.py", source), ("c.py", "from b import f\n\nf()\n")]);
    for (name, args, expected) in [
        ("b.py", &["--fix"][..], "from a import f\n"),
        ("new.py", &["--fix"], ""),
        ("b.py", &["--fix", "--output-format", "concise"], ""),
        (
            "b.py",
            &["--diff"],
            "--- b.py\n+++ b.py\n@@ -1,2 +1 @@\n from a import f\n-from a import g\n",
        ),
    ] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--select", "F401", "--stdin-filename", name, "-"])
            .args(args)
            .current_dir(dir.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        std::io::Write::write_all(&mut stdin, source.as_bytes()).unwrap();
        drop(stdin);
        let output = child.wait_with_output().unwrap();
        let fixed = String::from_utf8_lossy(&output.stdout);
        let fixed = fixed.replace("\n\n", "\n");
        assert_eq!(fixed, expected, "{name} {args:?}");
    }
}

#[test]
fn a_fix_that_moves_or_renames_an_import_leaves_it_to_other_files() {
    let typed = "from __future__ import annotations\n\nfrom shop.a import Cup, Tea\n\n\ndef f(x: Cup, y: Tea) -> None: ...\n";
    for (rule, source, name) in [
        ("TC", typed, "Cup"),
        (
            "TC",
            "from __future__ import annotations\n\nfrom collections import OrderedDict\n\n\ndef f(x: OrderedDict) -> None: ...\n",
            "OrderedDict",
        ),
        ("UP029", "from builtins import str\n\nx = 1\n", "str"),
        ("ICN001", "import numpy\n\nx = numpy.array([])\n", "numpy"),
    ] {
        let uses = format!("from shop.b import {name}\n\nprint({name})\n");
        let config = format!("[lint]\nselect = [\"{rule}\"]\n");
        let files = [
            ("shop/b.py", source),
            ("shop/__init__.py", ""),
            (
                "shop/a.py",
                "class Cup:\n    pass\n\n\nclass Tea:\n    pass\n",
            ),
            ("c.py", &uses),
            ("ruff.toml", &config),
        ];
        is_kept_by(&files, rule, name, "c.py imports");
        let dir = project(&files[..3]);
        std::fs::write(dir.path().join("ruff.toml"), &config).unwrap();
        let said = lint(dir.path(), &FIX);
        let left = std::fs::read_to_string(dir.path().join("shop/b.py")).unwrap();
        assert_ne!(left, source, "{said}");
    }
}

#[test]
fn a_command_that_starts_the_app_counts() {
    let source = "from shop.app import app\n";
    for (path, text) in [
        ("Procfile", "web: gunicorn shop.wsgi:app --log-file -\n"),
        (
            "Dockerfile.web",
            "FROM python:3\nCMD [\"uvicorn\", \"shop.wsgi:app\"]\n",
        ),
        (
            "compose.yml",
            "services:\n  web:\n    command: gunicorn shop.wsgi:app\n",
        ),
        ("Makefile", "serve:\n\tuvicorn shop.wsgi:app\n"),
        (
            "deploy/shop.service",
            "[Service]\nExecStart=/usr/bin/gunicorn shop.wsgi:app\n",
        ),
        ("uwsgi.ini", "[uwsgi]\nmodule = shop.wsgi:app\n"),
        ("serve.sh", "FLASK_APP=shop.wsgi flask run\n"),
    ] {
        let files = [("shop/wsgi.py", source), (path, text)];
        is_kept_by(&files, "F401", "app", &format!("{path} names"));
    }
    for text in ["web: gunicorn shop.main:app\n", "web: cat shop/wsgi.py\n"] {
        is_removed(&[("shop/wsgi.py", source), ("Procfile", text)], "");
    }
}
