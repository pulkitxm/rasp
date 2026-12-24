#![cfg(all(feature = "js", feature = "python"))]

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};

fn fmt(dir: &Path, args: &[&str], source: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("fmt")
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
        ("notes.md", "*  a\r\n*  b", "- a\r\n- b\r\n"),
        ("with space/é.md", "*  é\n", "- é\n"),
        ("list.yml", "a:   1\nb:\n    - c\n", "a: 1\nb:\n  - c\n"),
        (
            "data.json",
            "{\"a\":true,\"b\":null}\n",
            "{ \"a\": true, \"b\": null }\n",
        ),
        ("Dockerfile", "from a\n", "FROM a\n"),
        ("unknown.zzz", "x  =  1\n", "x  =  1\n"),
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
