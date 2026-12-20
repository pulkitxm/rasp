use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let status = Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .status()
        .unwrap();
    assert!(status.success());
    for (rel, text) in files {
        std::fs::write(dir.path().join(rel), text).unwrap();
    }
    dir
}

fn fmt(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("fmt")
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_TOOLS_DIR", root.join(".tools"))
        .env("RASP_CACHE_DIR", root.join(".cache"))
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn array(output: &Output) -> Vec<Value> {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let value: Value = serde_json::from_str(&stdout).unwrap_or_else(|error| {
        panic!(
            "stdout is not one JSON document ({error}):\n{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        )
    });
    value.as_array().unwrap().clone()
}

fn entries(items: &[Value]) -> Vec<(String, String)> {
    items
        .iter()
        .map(|item| {
            let name = Path::new(item["filename"].as_str().unwrap())
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned();
            (name, item["code"].as_str().unwrap().to_owned())
        })
        .collect()
}

#[test]
fn check_json_covers_python_and_native_files_in_one_array() {
    let dir = project(&[
        ("m.py", "def f( x ):\n  return x+1\n"),
        ("app.ts", "const a = {b:1,\n  c:2}\n"),
        ("clean.ts", "export const ok = 1;\n"),
    ]);
    let output = fmt(dir.path(), &["--check", "--output-format", "json", "."]);
    assert_eq!(output.status.code(), Some(1));
    let items = array(&output);
    assert_eq!(
        entries(&items),
        [
            ("app.ts".to_owned(), "unformatted".to_owned()),
            ("m.py".to_owned(), "unformatted".to_owned()),
        ]
    );
    let python = items
        .iter()
        .find(|i| i["filename"].as_str().unwrap().ends_with("m.py"))
        .unwrap();
    assert!(!python["fix"].is_null());
    let native = items
        .iter()
        .find(|i| i["filename"].as_str().unwrap().ends_with("app.ts"))
        .unwrap();
    assert!(Path::new(native["filename"].as_str().unwrap()).is_absolute());
    assert_eq!(native["severity"], "error");
}

#[test]
fn check_json_without_python_is_still_an_array() {
    let dir = project(&[("app.ts", "const a = {b:1,\n  c:2}\n")]);
    let output = fmt(dir.path(), &["--check", "--output-format=json", "."]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        entries(&array(&output)),
        [("app.ts".to_owned(), "unformatted".to_owned())]
    );
    let clean = project(&[("app.ts", "export const ok = 1;\n")]);
    let output = fmt(clean.path(), &["--check", "--output-format", "json", "."]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(array(&output), Vec::<Value>::new());
}

#[test]
fn check_json_lines_prints_one_object_per_line() {
    let dir = project(&[
        ("m.py", "def f( x ):\n  return x+1\n"),
        ("app.ts", "const a = {b:1,\n  c:2}\n"),
    ]);
    let output = fmt(
        dir.path(),
        &["--check", "--output-format", "json-lines", "."],
    );
    assert_eq!(output.status.code(), Some(1));
    let stdout = String::from_utf8(output.stdout).unwrap();
    let mut lines = 0;
    for line in stdout.lines() {
        let value: Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("{e}: {line}"));
        assert!(value.is_object(), "{line}");
        lines += 1;
    }
    assert_eq!(lines, 2, "{stdout}");
}

#[test]
fn check_json_lists_files_that_could_not_be_formatted() {
    let dir = project(&[("broken.ts", "const = ;\n"), ("app.ts", "const a  =  1;\n")]);
    let output = fmt(dir.path(), &["--check", "--output-format", "json", "."]);
    assert_eq!(output.status.code(), Some(2));
    let items = array(&output);
    assert!(
        entries(&items).contains(&("broken.ts".to_owned(), "failed-to-format".to_owned())),
        "{items:?}"
    );
    assert!(String::from_utf8_lossy(&output.stderr).contains("broken.ts"));
}
