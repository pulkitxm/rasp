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
    child
        .stdin
        .take()
        .unwrap()
        .write_all(source.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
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
    std::fs::write(dir.path().join("notes"), "1,2\n").unwrap();
    for name in ["Dockerfile", "data.csv", "notes", "unknown.zzz"] {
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
        ("data.csv", "1,2\n"),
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
