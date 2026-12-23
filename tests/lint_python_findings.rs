#![cfg(feature = "python")]

use std::path::Path;
use std::process::{Command, Output};

use serde_json::{Value, json};

const NOTEBOOK: &str = r#"{"cells":[{"cell_type":"code","execution_count":null,"id":"a","metadata":{},"outputs":[],"source":["x = 1\n","print(x)\n"]},{"cell_type":"code","execution_count":null,"id":"b","metadata":{},"outputs":[],"source":["y = 2\n","import os\n"]}],"metadata":{},"nbformat":4,"nbformat_minor":5}"#;

fn project(files: &[(&str, &[u8])]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(".git")).unwrap();
    for (rel, body) in files {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }
    dir
}

fn rasp(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("lint")
        .args(args)
        .current_dir(root)
        .env("RASP_CACHE_DIR", root.join(".cache"))
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn report(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("{error}: {output:?}"))
}

fn places(report: &Value) -> Vec<Value> {
    report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|found| {
            json!([
                found["path"],
                found["rule"],
                found["line"],
                found["column"],
                found["end_line"],
                found["end_column"],
                found["fixable"],
            ])
        })
        .collect()
}

#[test]
fn every_kind_of_python_file_reports_its_findings_cold_and_warm() {
    let dir = project(&[
        ("bom.py", b"\xef\xbb\xbfimport os\n"),
        ("broken.py", b"def f(:\n    pass\n"),
        ("clean.py", b"x = 1\n"),
        ("crlf.py", b"x = 1\r\nimport os\r\n"),
        ("empty.py", b""),
        ("no newline.py", b"import os"),
        ("note.ipynb", NOTEBOOK.as_bytes()),
        ("types.pyi", b"import os\n"),
        ("wide.py", "é = \"日本\"; import os\n".as_bytes()),
    ]);
    let expected = json!([
        ["bom.py", "ruff/F401", 1, 8, 1, 10, true],
        ["broken.py", "ruff/invalid-syntax", 1, 7, 1, 8, false],
        ["crlf.py", "ruff/F401", 2, 8, 2, 10, true],
        ["no newline.py", "ruff/F401", 1, 8, 1, 10, true],
        ["note.ipynb", "ruff/F401", 2, 8, 2, 10, true],
        ["types.pyi", "ruff/F401", 1, 8, 1, 10, true],
        ["wide.py", "ruff/F401", 1, 18, 1, 20, true],
    ]);
    for run in ["cold", "warm"] {
        let output = rasp(dir.path(), &["--output-format", "json", "--select", "F"]);
        assert_eq!(output.status.code(), Some(1), "{run}: {output:?}");
        let report = report(&output);
        assert_eq!(json!(places(&report)), expected, "{run}");
        assert_eq!(report["failed"], json!([]), "{run}");
    }
}

#[test]
fn a_broken_ruff_config_is_a_failure_and_not_a_clean_run() {
    let dir = project(&[
        ("a.py", b"import os\n"),
        ("ruff.toml", b"[lint]\nselect = [\"NOPE\"]\n"),
    ]);
    let output = rasp(dir.path(), &["--output-format", "json"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(
        output.stdout.windows(4).any(|part| part == b"ruff"),
        "{output:?}"
    );
}

#[test]
fn python_only_in_a_hidden_folder_is_linted() {
    let dir = project(&[(".tools/gen.py", b"import os\n")]);
    let output = rasp(dir.path(), &["--output-format", "json"]);
    let report = report(&output);
    assert_eq!(
        json!(places(&report)),
        json!([[".tools/gen.py", "ruff/F401", 1, 8, 1, 10, true]])
    );
}

#[test]
fn fixing_leaves_only_what_cannot_be_fixed() {
    let dir = project(&[("a.py", b"import os\nprint(missing)\n")]);
    let output = rasp(dir.path(), &["--fix", "--output-format", "json"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(
        json!(places(&report(&output))),
        json!([["a.py", "ruff/F821", 1, 7, 1, 14, false]])
    );
    let fixed = std::fs::read_to_string(dir.path().join("a.py")).unwrap();
    assert_eq!(fixed, "print(missing)\n");
}
