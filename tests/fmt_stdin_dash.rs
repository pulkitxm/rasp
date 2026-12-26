#![cfg(all(feature = "js", feature = "python"))]

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};

fn fmt(dir: &Path, args: &[&str], source: &str) -> Output {
    rasp("fmt", dir, args, source)
}

fn rasp(command: &str, dir: &Path, args: &[&str], source: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg(command)
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let written = child.stdin.take().unwrap().write_all(source.as_bytes());
    let out = child.wait_with_output().unwrap();
    assert!(written.is_ok() || !out.status.success(), "{out:?}");
    out
}

#[test]
fn a_dash_after_the_path_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    for (name, source, expected) in [
        ("notes.md", "*  a\n*  b\n", "- a\n- b\n"),
        ("notes.md", "*  a\r\n*  b", "- a\n- b\n"),
        ("with space/é.md", "*  é\n", "- é\n"),
        ("list.yml", "a:   1\nb:\n    - c\n", "a: 1\nb:\n  - c\n"),
        (
            "data.json",
            "{\"a\":true,\"b\":null}\n",
            "{ \"a\": true, \"b\": null }\n",
        ),
        ("empty.md", "", ""),
        ("code.py", "x  =  'a'\n", "x = \"a\"\n"),
        ("code.pyw", "x  =  'a'\n", "x = \"a\"\n"),
        ("CODE.PY", "x  =  'a'\n", "x = \"a\"\n"),
        ("CODE.PYW", "x  =  'a'\n", "x = \"a\"\n"),
        ("code.pyi", "x  :  int\n", "x: int\n"),
    ] {
        for args in [
            vec!["--stdin-filepath", name],
            vec!["--stdin-filepath", name, "-"],
            vec!["-", "--stdin-filepath", name],
            vec!["--stdin-filename", name, "-"],
            vec!["--stdin-filepath", name, "--", "-"],
        ] {
            let out = fmt(dir.path(), &args, source);
            assert!(out.status.success(), "{args:?}: {out:?}");
            assert_eq!(String::from_utf8(out.stdout).unwrap(), expected, "{args:?}");
        }
    }
}

#[test]
fn a_name_no_formatter_handles_is_refused_and_not_read_as_python() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("deploy"), "#!/bin/sh\n1,2\n").unwrap();
    for name in ["Dockerfile", "data.csv", "deploy", "unknown.zzz", ".env"] {
        for args in [
            vec!["--stdin-filepath", name],
            vec!["--stdin-filepath", name, "-"],
        ] {
            let out = fmt(dir.path(), &args, "1,2,3\n");
            assert_eq!(out.status.code(), Some(2), "{args:?}: {out:?}");
            assert!(out.stdout.is_empty(), "{args:?}: {out:?}");
            let error = String::from_utf8(out.stderr).unwrap();
            assert!(error.contains(name), "{args:?}: {error}");
        }
    }
}

#[test]
fn a_python_script_without_an_extension_is_python() {
    let dir = tempfile::tempdir().unwrap();
    let source = "#!/usr/bin/env python3\nx  =  1\n";
    std::fs::write(dir.path().join("manage"), source).unwrap();
    for args in [
        vec!["--stdin-filepath", "manage"],
        vec!["--stdin-filepath", "manage", "-"],
    ] {
        let out = fmt(dir.path(), &args, source);
        assert!(out.status.success(), "{args:?}: {out:?}");
        assert_eq!(out.stdout, b"#!/usr/bin/env python3\nx = 1\n", "{args:?}");
    }
}

#[test]
fn a_dash_keeps_the_check_of_the_language_of_the_path() {
    let dir = tempfile::tempdir().unwrap();
    for (source, code) in [("- a\n", 0), ("*  a\n", 1)] {
        let out = fmt(
            dir.path(),
            &["--check", "--stdin-filepath", "notes.md", "-"],
            source,
        );
        assert_eq!(out.status.code(), Some(code), "{out:?}");
    }
}

#[test]
fn a_dash_without_a_path_is_still_python() {
    let dir = tempfile::tempdir().unwrap();
    let out = fmt(dir.path(), &["-"], "x  =  'a'\n");
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"x = \"a\"\n");
}

#[test]
fn an_extension_mapped_to_python_formats_only_the_input() {
    let dir = tempfile::tempdir().unwrap();
    let other = dir.path().join("other.md");
    let script = dir.path().join("other.py");
    std::fs::write(&other, "*  a\n").unwrap();
    std::fs::write(&script, "x  =  1\n").unwrap();
    for dash in [None, Some("-")] {
        let mut args = vec!["--extension", "foo:python", "--stdin-filepath", "a.foo"];
        args.extend(dash);
        let out = fmt(dir.path(), &args, "x  =  'a'\n");
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, b"x = \"a\"\n", "{args:?}");
        assert_eq!(std::fs::read_to_string(&other).unwrap(), "*  a\n");
        assert_eq!(std::fs::read_to_string(&script).unwrap(), "x  =  1\n");
    }
}

#[test]
fn lint_refuses_input_of_another_language_instead_of_reading_it_as_python() {
    let dir = tempfile::tempdir().unwrap();
    for (name, source) in [
        ("notes.md", "#a\n"),
        ("a.js", "var a = 1\n"),
        ("data.json", "{\"a\": 1}\n"),
        ("query.sql", "select 1\n"),
        ("run.sh", "a=1\n"),
        ("Dockerfile", "a\n"),
        ("NOTES.MD", "a\n"),
        ("A.JS", "var a = 1\n"),
        ("N.IPYNB", "{\"cells\": []}\n"),
        ("data.csv", "1,2\n"),
        ("a.lua", "print(a)\n"),
        ("pnpm-lock.yaml", "lockfileVersion: 9\n"),
        ("package-lock.json", "{}\n"),
        ("poetry.lock", "[a]\n"),
        (".gitignore", "#a\n"),
        ("sub/.env", "A=1\n"),
    ] {
        for args in [
            vec!["--stdin-filename", name],
            vec!["--stdin-filename", name, "-"],
        ] {
            let out = rasp("lint", dir.path(), &args, source);
            assert_eq!(out.status.code(), Some(2), "{args:?}: {out:?}");
            assert!(out.stdout.is_empty(), "{args:?}: {out:?}");
            let error = String::from_utf8(out.stderr).unwrap();
            assert!(error.contains(name), "{args:?}: {error}");
        }
    }
}

#[test]
fn lint_reads_python_from_stdin() {
    let dir = tempfile::tempdir().unwrap();
    let script = "#!/usr/bin/env python3\nimport os\n";
    std::fs::write(dir.path().join("manage"), script).unwrap();
    for args in [
        vec!["-"],
        vec!["--stdin-filename", "a.py", "-"],
        vec!["--stdin-filename", "a.pyw", "-"],
        vec!["--stdin-filename", "A.PY", "-"],
        vec!["--stdin-filename", "stdin", "-"],
        vec!["--stdin-filename", "new_script"],
        vec!["--stdin-filename", "SConstruct", "-"],
        vec!["--stdin-filename", "manage", "-"],
        vec![
            "--extension",
            "foo:python",
            "--stdin-filename",
            "a.foo",
            "-",
        ],
    ] {
        let out = rasp("lint", dir.path(), &args, script);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {out:?}");
        assert!(
            String::from_utf8_lossy(&out.stdout).contains("F401"),
            "{args:?}: {out:?}"
        );
    }
}

#[test]
fn an_extension_mapped_in_the_config_is_python() {
    let dir = tempfile::tempdir().unwrap();
    let nested = dir.path().join("nested");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::write(
        nested.join("ruff.toml"),
        "extension = { foo = \"python\" }\n",
    )
    .unwrap();
    for args in [
        vec!["--stdin-filepath", "nested/a.foo"],
        vec!["--stdin-filepath", "nested/a.foo", "-"],
        vec![
            "--config",
            "extension = { foo = \"python\" }",
            "--stdin-filepath",
            "a.foo",
            "-",
        ],
    ] {
        let out = rasp("fmt", dir.path(), &args, "x  =  'a'\n");
        assert!(out.status.success(), "{args:?}: {out:?}");
        assert_eq!(out.stdout, b"x = \"a\"\n", "{args:?}");
    }
    let out = fmt(
        dir.path(),
        &["--stdin-filepath", "a.foo", "-"],
        "x  =  'a'\n",
    );
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let out = rasp(
        "lint",
        dir.path(),
        &["--stdin-filename", "nested/a.foo", "-"],
        "import os\n",
    );
    assert_eq!(out.status.code(), Some(1), "{out:?}");
}

#[test]
fn a_broken_ruff_config_does_not_stop_the_other_languages() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("ruff.toml"), "line-length = \"wide\"\n").unwrap();
    let out = fmt(dir.path(), &["--stdin-filepath", "notes.md", "-"], "*  a\n");
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"- a\n");
}

#[cfg(unix)]
#[test]
fn a_path_that_is_the_input_itself_is_never_read_to_find_its_language() {
    let dir = tempfile::tempdir().unwrap();
    let source = "#!/usr/bin/env python3\nimport os\n";
    for name in ["/dev/stdin", "/dev/fd/0"] {
        let out = fmt(dir.path(), &["--stdin-filepath", name], source);
        assert_eq!(out.status.code(), Some(2), "{name}: {out:?}");
        let out = fmt(dir.path(), &["--stdin-filepath", name, "-"], source);
        assert_eq!(String::from_utf8(out.stdout).unwrap(), source, "{name}");
        let out = rasp("lint", dir.path(), &["--stdin-filename", name, "-"], source);
        assert_eq!(out.status.code(), Some(1), "{name}: {out:?}");
        assert!(
            String::from_utf8_lossy(&out.stdout).contains("F401"),
            "{name}: {out:?}"
        );
    }
}

#[test]
fn lint_from_stdin_checks_only_the_input_and_changes_no_file() {
    let dir = tempfile::tempdir().unwrap();
    let query = "select   a,b from t\n";
    let script = "const a = 1;\nif (!!a) {\n  console.log(a);\n}\n";
    std::fs::write(dir.path().join("rasp.toml"), "").unwrap();
    std::fs::write(dir.path().join("query.sql"), query).unwrap();
    std::fs::write(dir.path().join("a.js"), script).unwrap();
    for args in [
        vec!["--fix", "-"],
        vec!["--fix", "--stdin-filename", "a.py", "-"],
        vec!["--fix", "--line-length", "90", "--stdin-filename", "a.py"],
    ] {
        let out = rasp("lint", dir.path(), &args, "import os\nx = 1\n");
        assert!(out.status.success(), "{args:?}: {out:?}");
        assert_eq!(
            String::from_utf8(out.stdout).unwrap(),
            "x = 1\n",
            "{args:?}"
        );
    }
    let report = dir.path().join("report.json");
    let out = rasp(
        "lint",
        dir.path(),
        &[
            "--output-format",
            "json",
            "--output-file",
            "report.json",
            "--stdin-filename",
            "a.py",
            "-",
        ],
        "import os\n",
    );
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let report = std::fs::read_to_string(report).unwrap();
    assert!(report.contains("F401"), "{report}");
    assert!(!report.contains("query.sql"), "{report}");
    assert!(!report.contains("a.js"), "{report}");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("query.sql")).unwrap(),
        query
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("a.js")).unwrap(),
        script
    );
}

#[test]
fn a_flag_that_chooses_files_is_refused_with_stdin() {
    let dir = tempfile::tempdir().unwrap();
    assert!(
        Command::new("git")
            .args(["init", "-q"])
            .current_dir(dir.path())
            .status()
            .unwrap()
            .success()
    );
    let other = "import os\nx  =  1\n";
    std::fs::write(dir.path().join("other.py"), other).unwrap();
    assert!(
        Command::new("git")
            .args(["add", "other.py"])
            .current_dir(dir.path())
            .status()
            .unwrap()
            .success()
    );
    for (command, args) in [
        ("lint", vec!["--staged", "--fix", "-"]),
        ("lint", vec!["--staged", "--stdin-filename", "a.py", "-"]),
        ("fmt", vec!["--staged", "-"]),
        ("lint", vec!["--fix", "-", "other.py"]),
        ("lint", vec!["--fix", ".", "-"]),
        ("fmt", vec!["-", "other.py"]),
        ("fmt", vec!["--staged", "--stdin-filepath", "a.py"]),
        ("fmt", vec!["--staged", "--stdin-filepath", "a.md"]),
    ] {
        let out = rasp(command, dir.path(), &args, "import sys\n");
        assert_eq!(out.status.code(), Some(2), "{command} {args:?}: {out:?}");
        assert_eq!(
            std::fs::read_to_string(dir.path().join("other.py")).unwrap(),
            other
        );
    }
}

#[test]
fn a_wrong_flag_beside_stdin_is_named_and_changes_no_file() {
    let dir = tempfile::tempdir().unwrap();
    let script = "const a = 1;\nif (!!a) {\n  console.log(a);\n}\n";
    std::fs::write(dir.path().join("a.js"), script).unwrap();
    let args = ["--fix", "--line-length", "wide", "--stdin-filename", "a.py"];
    let out = rasp("lint", dir.path(), &args, "import os\n");
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("--line-length"),
        "{out:?}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("a.js")).unwrap(),
        script
    );
}

#[test]
fn a_notebook_with_a_shouted_extension_is_never_read_as_a_script() {
    let dir = tempfile::tempdir().unwrap();
    let source = "{\"cells\": [], \"metadata\": {}, \"nbformat\": 4, \"nbformat_minor\": 5}\n";
    let out = fmt(dir.path(), &["--stdin-filepath", "N.IPYNB"], source);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
}

#[test]
fn a_mapping_in_the_config_of_a_parent_folder_counts() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(
        dir.path().join("ruff.toml"),
        "extension = { bzl = \"python\", md = \"python\" }\n",
    )
    .unwrap();
    let out = fmt(&sub, &["--stdin-filepath", "a.bzl", "-"], "x  =  'a'\n");
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"x = \"a\"\n");
    for name in ["a.bzl", "a.md"] {
        let args = ["--select", "F", "--stdin-filename", name, "-"];
        let out = rasp("lint", &sub, &args, "import os\n");
        assert_eq!(out.status.code(), Some(1), "{name}: {out:?}");
    }
}

#[test]
fn a_path_that_begins_with_a_dash_is_a_path() {
    let dir = tempfile::tempdir().unwrap();
    let out = fmt(dir.path(), &["--stdin-filepath=-notes.md"], "*  a\n");
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"- a\n");
}

#[test]
fn a_broken_config_elsewhere_does_not_touch_a_report_on_stdin() {
    let dir = tempfile::tempdir().unwrap();
    let bad = dir.path().join("bad");
    std::fs::create_dir_all(&bad).unwrap();
    std::fs::write(bad.join("ruff.toml"), "line-length = \"wide\"\n").unwrap();
    std::fs::write(bad.join("b.py"), "x = 1\n").unwrap();
    let args = ["-o", "r.json", "--stdin-filename", "a.py", "-"];
    let out = rasp("lint", dir.path(), &args, "x = 1\n");
    assert!(out.status.success(), "{out:?}");
    let report = std::fs::read_to_string(dir.path().join("r.json")).unwrap();
    assert!(!report.contains("bad/ruff.toml"), "{report}");
}

#[cfg(unix)]
#[test]
fn a_named_stream_is_still_linted_and_formatted() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("input");
    std::fs::write(dir.path().join("a.js"), "export const a = 1;\n").unwrap();
    std::fs::write(dir.path().join("a.sql"), "select 1\n").unwrap();
    for source in [
        "import os\nx  =  1\n",
        "#!/usr/bin/python3\nimport os\nx  =  1\n",
    ] {
        std::fs::write(&input, source).unwrap();
        for args in [
            vec!["lint", "/dev/stdin"],
            vec!["lint", "/dev/stdin", "a.js"],
            vec!["lint", "/dev/stdin", "a.sql"],
            vec!["fmt", "--check", "/dev/stdin"],
        ] {
            let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
                .args(&args)
                .current_dir(dir.path())
                .stdin(std::fs::File::open(&input).unwrap())
                .output()
                .unwrap();
            assert_ne!(out.status.code(), Some(0), "{args:?}: {out:?}");
            let said = String::from_utf8_lossy(&out.stderr);
            assert!(
                !said.contains("no linter") && !said.contains("not linted"),
                "{args:?}: {out:?}"
            );
        }
    }
}

#[test]
fn the_config_of_a_parent_folder_applies_to_stdin_as_it_does_to_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(
        dir.path().join("ruff.toml"),
        "[format]\nquote-style = \"single\"\n[lint]\nselect = [\"F\"]\nignore = [\"F401\"]\n",
    )
    .unwrap();
    let source = "import os\n\nx = \"a\"\n";
    for name in ["a.py", "./a.py", "../sub/a.py"] {
        let out = fmt(&sub, &["--stdin-filepath", name], source);
        assert_eq!(
            String::from_utf8(out.stdout).unwrap(),
            "import os\n\nx = 'a'\n",
            "{name}"
        );
        let out = rasp("lint", &sub, &["--stdin-filename", name], source);
        assert!(out.status.success(), "{name}: {out:?}");
    }
    std::fs::write(sub.join("a.py"), source).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "a.py"])
        .current_dir(&sub)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        std::fs::read_to_string(sub.join("a.py")).unwrap(),
        "import os\n\nx = 'a'\n"
    );
}

#[test]
fn an_extension_mapped_to_markdown_is_not_python() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("ruff.toml"),
        "extension = { md = \"markdown\", foo = \"markdown\" }\n",
    )
    .unwrap();
    for name in ["a.md", "a.foo"] {
        let out = rasp("lint", dir.path(), &["--stdin-filename", name], "# t\n");
        assert_eq!(out.status.code(), Some(2), "{name}: {out:?}");
    }
    let out = fmt(dir.path(), &["--stdin-filepath", "a.foo"], "x  =  1\n");
    assert_eq!(out.status.code(), Some(2), "{out:?}");
}

#[test]
fn the_python_version_of_a_parent_folder_applies_to_stdin() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(
        dir.path().join("pyproject.toml"),
        "[project]\nname = \"a\"\nversion = \"1\"\nrequires-python = \">=3.8\"\n",
    )
    .unwrap();
    let source = "match x:\n    case 1:\n        pass\n";
    std::fs::write(sub.join("a.py"), source).unwrap();
    for args in [vec!["a.py"], vec!["--stdin-filename", "a.py", "-"]] {
        let out = rasp("lint", &sub, &args, source);
        assert!(
            String::from_utf8_lossy(&out.stdout).contains("Python 3.8"),
            "{args:?}: {out:?}"
        );
    }
}

#[test]
fn a_file_beside_stdin_is_named_and_not_dropped() {
    let dir = tempfile::tempdir().unwrap();
    for file in ["b.md", "b.py"] {
        std::fs::write(dir.path().join(file), "x  =  1\n").unwrap();
    }
    for (command, args) in [
        ("fmt", ["--check", "--stdin-filepath", "a.md", "b.md"]),
        ("fmt", ["--check", "--stdin-filepath", "a.py", "b.py"]),
        ("lint", ["--no-cache", "--stdin-filename", "a.py", "b.py"]),
    ] {
        let out = rasp(command, dir.path(), &args, "");
        assert_eq!(out.status.code(), Some(2), "{command} {args:?}: {out:?}");
        let error = String::from_utf8(out.stderr).unwrap();
        assert!(error.contains(args[3]), "{command} {args:?}: {error}");
    }
}

#[test]
fn a_report_file_on_stdin_never_misses_a_finding() {
    let dir = tempfile::tempdir().unwrap();
    let source = "import os\nprint(undefined)\n";
    let report = dir.path().join("r.json");
    for config in ["", "fix = true\n", "fix-only = true\n"] {
        std::fs::write(dir.path().join("ruff.toml"), config).unwrap();
        for flag in ["--fix", "--fix-only", "--diff"] {
            let args = [flag, "-o", "r.json", "--stdin-filename", "a.py", "-"];
            let out = rasp("lint", dir.path(), &args, source);
            assert_eq!(out.status.code(), Some(2), "{flag}: {out:?}");
            assert!(!report.exists(), "{flag}");
        }
        let args = ["-o", "r.json", "--output-format", "json", "-"];
        let out = rasp("lint", dir.path(), &args, source);
        assert_eq!(out.status.code(), Some(1), "{config}: {out:?}");
        let text = std::fs::read_to_string(&report).unwrap();
        assert!(text.contains("F401") && text.contains("F821"), "{text}");
        std::fs::remove_file(&report).unwrap();
    }
}

#[test]
fn a_name_without_an_extension_is_python_for_both_commands_behind_a_dash() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["SConstruct", "wscript", "stdin", "<stdin>", "new_script"] {
        let out = fmt(dir.path(), &["--stdin-filename", name, "-"], "x  =  'a'\n");
        assert!(out.status.success(), "{name}: {out:?}");
        assert_eq!(out.stdout, b"x = \"a\"\n", "{name}");
        let out = fmt(dir.path(), &["--stdin-filepath", name], "x  =  'a'\n");
        assert_eq!(out.status.code(), Some(2), "{name}: {out:?}");
    }
}

#[test]
fn a_script_of_another_language_is_refused_by_lint() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("deploy"), "#!/bin/sh\na=1\n").unwrap();
    let out = rasp(
        "lint",
        dir.path(),
        &["--stdin-filename", "deploy", "-"],
        "a=1\n",
    );
    assert_eq!(out.status.code(), Some(2), "{out:?}");
}

#[test]
fn a_name_that_goes_up_and_down_follows_the_config_of_its_own_folder() {
    let dir = tempfile::tempdir().unwrap();
    let deep = dir.path().join("w/sub/deep");
    std::fs::create_dir_all(&deep).unwrap();
    std::fs::create_dir_all(dir.path().join("w/other")).unwrap();
    let quotes = |style: &str| format!("[format]\nquote-style = \"{style}\"\n");
    std::fs::write(dir.path().join("ruff.toml"), quotes("single")).unwrap();
    std::fs::write(dir.path().join("w/sub/ruff.toml"), quotes("double")).unwrap();
    let args = ["--stdin-filepath", "../../other/a.py"];
    let out = fmt(&deep, &args, "x = \"a\"\n");
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "x = 'a'\n");
}

#[cfg(target_os = "linux")]
#[test]
fn files_in_shared_memory_keep_their_own_language() {
    let Ok(dir) = tempfile::tempdir_in("/dev/shm") else {
        return;
    };
    for (name, source) in [
        ("run.sh", "a='x'\n"),
        (".env", "A='x'\n"),
        ("notes.txt", "a='x'\n"),
        ("plain", "a='x'\n"),
    ] {
        let path = dir.path().join(name);
        std::fs::write(&path, source).unwrap();
        let out = fmt(dir.path(), &[path.to_str().unwrap()], "");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains('"'), "{name}: {text} {out:?}");
    }
}

#[test]
fn rules_that_depend_on_the_python_version_follow_a_parent_folder() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(
        dir.path().join("pyproject.toml"),
        "[project]\nname = \"a\"\nversion = \"1\"\nrequires-python = \">=3.8\"\n",
    )
    .unwrap();
    let source = "from typing import List\n\nx: List[int] = []\n";
    for (select, code) in [("FA100", 1), ("UP006", 0)] {
        let args = ["--select", select, "--stdin-filename", "a.py"];
        let out = rasp("lint", &sub, &args, source);
        assert_eq!(out.status.code(), Some(code), "{select}: {out:?}");
    }
}

#[test]
fn a_file_outside_the_folder_does_not_follow_the_config_of_the_folder() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::create_dir_all(dir.path().join("other")).unwrap();
    std::fs::write(
        sub.join("ruff.toml"),
        "[format]\nquote-style = \"single\"\n",
    )
    .unwrap();
    for (name, expected) in [("../other/a.py", "x = \"a\"\n"), ("a.py", "x = 'a'\n")] {
        let out = fmt(&sub, &["--stdin-filepath", name], "x  =  \"a\"\n");
        assert_eq!(String::from_utf8(out.stdout).unwrap(), expected, "{name}");
    }
}
