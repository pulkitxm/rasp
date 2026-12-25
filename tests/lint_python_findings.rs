#![cfg(feature = "python")]

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::{Value, json};

const UNUSED: &str = "`os` imported but unused";

const NOTEBOOK: &str = r#"{"cells":[{"cell_type":"code","execution_count":null,"id":"a","metadata":{},"outputs":[],"source":["x = 1\n","print(x)\n"]},{"cell_type":"code","execution_count":null,"id":"b","metadata":{},"outputs":[],"source":["y = 2\n","import os\n"]}],"metadata":{},"nbformat":4,"nbformat_minor":5}"#;

fn project(files: &[(&str, &[u8])]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (rel, body) in files {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }
    dir
}

fn command(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .arg("lint")
        .args(args)
        .current_dir(root)
        .env("RASP_CACHE_DIR", root.join(".cache"))
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS");
    command
}

fn rasp(root: &Path, args: &[&str]) -> Output {
    command(root, args).output().unwrap()
}

fn rasp_stdin(root: &Path, args: &[&str], input: &str) -> Output {
    let mut child = command(root, args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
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
                found["message"],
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
        ["bom.py", "ruff/F401", 1, 8, 1, 10, true, UNUSED],
        [
            "broken.py",
            "ruff/invalid-syntax",
            1,
            7,
            1,
            8,
            false,
            "Expected a parameter or the end of the parameter list"
        ],
        [
            "broken.py",
            "ruff/invalid-syntax",
            1,
            8,
            2,
            1,
            false,
            "Expected `)`, found newline"
        ],
        ["crlf.py", "ruff/F401", 2, 8, 2, 10, true, UNUSED],
        ["no newline.py", "ruff/F401", 1, 8, 1, 10, true, UNUSED],
        ["note.ipynb", "ruff/F401", 2, 8, 2, 10, true, UNUSED],
        ["types.pyi", "ruff/F401", 1, 8, 1, 10, true, UNUSED],
        ["wide.py", "ruff/F401", 1, 18, 1, 20, true, UNUSED],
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
        json!([[".tools/gen.py", "ruff/F401", 1, 8, 1, 10, true, UNUSED]])
    );
}

#[test]
fn fixing_leaves_only_what_cannot_be_fixed() {
    let dir = project(&[("a.py", b"import os\nprint(missing)\n")]);
    let output = rasp(dir.path(), &["--fix", "--output-format", "json"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(
        json!(places(&report(&output))),
        json!([[
            "a.py",
            "ruff/F821",
            1,
            7,
            1,
            14,
            false,
            "Undefined name `missing`"
        ]])
    );
    let fixed = std::fs::read_to_string(dir.path().join("a.py")).unwrap();
    assert_eq!(fixed, "print(missing)\n");
}

#[test]
fn preview_findings_keep_their_codes() {
    let dir = project(&[("a.py", b"import os\n"), ("b.py", b"def f(:\n")]);
    let args = ["--preview", "--select", "F", "--output-format", "json"];
    let rules: Vec<Value> = places(&report(&rasp(dir.path(), &args)))
        .iter()
        .map(|found| found[1].clone())
        .collect();
    assert!(rules.contains(&json!("ruff/F401")), "{rules:?}");
    assert!(rules.contains(&json!("ruff/syntax")), "{rules:?}");
}

#[test]
fn silent_and_statistics_keep_the_exit_code() {
    let dir = project(&[("a.py", b"import os\n")]);
    for (args, printed) in [(["--silent"], ""), (["--statistics"], "F401")] {
        let output = rasp(dir.path(), &args);
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        let text = String::from_utf8_lossy(&output.stdout);
        assert_eq!(text.is_empty(), printed.is_empty(), "{args:?}: {text}");
        assert!(text.contains(printed), "{args:?}: {text}");
    }
}

#[test]
fn a_notebook_fixed_because_of_the_config_keeps_its_wide_numbers_and_sorted_keys() {
    let notebook = r#"{"cells":[{"cell_type":"code","execution_count":null,"id":"a","metadata":{"z":123456789012345678901234567890,"a":1},"outputs":[],"source":["import os\n","x = 1\n"]}],"metadata":{"b":1,"a":2},"nbformat":4,"nbformat_minor":5}"#;
    let fixed = |files: &[(&str, &[u8])], args: &[&str]| {
        let dir = project(files);
        let output = rasp(dir.path(), args);
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        std::fs::read_to_string(dir.path().join("note.ipynb")).unwrap()
    };
    let by_flag = fixed(&[("note.ipynb", notebook.as_bytes())], &["--fix"]);
    let by_config = fixed(
        &[
            ("note.ipynb", notebook.as_bytes()),
            ("ruff.toml", b"fix = true\n"),
        ],
        &[],
    );
    assert_eq!(by_config, by_flag);
    assert!(!by_flag.contains("import os"), "{by_flag}");
    assert!(
        by_flag.contains("123456789012345678901234567890"),
        "{by_flag}"
    );
    let place = |key: &str| by_flag.find(key).unwrap();
    assert!(place("\"a\": 1") < place("\"z\": 1234"), "{by_flag}");
}

#[test]
fn a_report_file_names_what_fixing_stdin_left_over() {
    let source = "import os\nprint(missing)\n";
    let notebook = r#"{"cells":[{"cell_type":"code","execution_count":null,"id":"a","metadata":{"z":1,"wide":123456789012345678901234567890,"a":2},"outputs":[],"source":["import os\n","print(missing)\n"]}],"metadata":{},"nbformat":4,"nbformat_minor":5}"#;
    for (name, input) in [("a.py", source), ("a.ipynb", notebook)] {
        let dir = project(&[]);
        let args = [
            "--stdin-filename",
            name,
            "--fix",
            "--output-format",
            "json",
            "-o",
            "report.json",
        ];
        let output = rasp_stdin(dir.path(), &args, input);
        assert_eq!(output.status.code(), Some(1), "{name}: {output:?}");
        let stdout = String::from_utf8_lossy(&output.stdout);
        let fixed = rasp_stdin(dir.path(), &args[..3], input);
        let fixed = String::from_utf8_lossy(&fixed.stdout);
        assert!(stdout.starts_with(&*fixed), "{name}: {stdout}");
        assert_eq!(stdout.matches("Checked").count(), 1, "{name}: {stdout}");
        assert!(stdout.contains("print(missing)"), "{name}: {stdout}");
        assert!(!stdout.contains("import os"), "{name}: {stdout}");
        let written = std::fs::read(dir.path().join("report.json")).unwrap();
        let report: Value = serde_json::from_slice(&written).unwrap();
        assert_eq!(
            json!(places(&report)),
            json!([[
                name,
                "ruff/F821",
                1,
                7,
                1,
                14,
                false,
                "Undefined name `missing`"
            ]]),
            "{name}"
        );
    }
}

#[test]
fn a_notebook_fixed_by_config_against_no_fix_keeps_its_numbers() {
    let notebook = r#"{"cells":[{"cell_type":"code","execution_count":null,"id":"a","metadata":{"z":1,"wide":123456789012345678901234567890,"a":2},"outputs":[],"source":["import os\n","print(1)\n"]}],"metadata":{},"nbformat":4,"nbformat_minor":5}"#;
    let dir = project(&[
        ("a.ipynb", notebook.as_bytes()),
        ("ruff.toml", b"fix-only = true\n"),
    ]);
    let output = rasp(dir.path(), &["--no-fix"]);
    let after = std::fs::read_to_string(dir.path().join("a.ipynb")).unwrap();
    assert!(!after.contains("import os"), "{output:?}\n{after}");
    assert!(after.contains("123456789012345678901234567890"), "{after}");
    assert!(after.find("\"a\": 2") < after.find("\"z\": 1"), "{after}");
}

#[test]
fn a_warning_about_the_ruff_config_is_shown() {
    let dir = project(&[("a.py", b"x = 1\n"), ("ruff.toml", b"select = [\"F\"]\n")]);
    let output = rasp(dir.path(), &[]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("top-level linter settings are deprecated"),
        "{stderr}"
    );
}

#[test]
fn a_broken_config_that_the_command_line_replaces_does_not_stop_the_run() {
    let dir = project(&[
        ("a.py", b"import os\n"),
        ("ruff.toml", b"unknown = 1\n"),
        ("good/ruff.toml", b"[lint]\nselect = [\"F\"]\n"),
    ]);
    for args in [
        &["--isolated"][..],
        &["--config", "good/ruff.toml"],
        &["--isolated", "--fix"],
        &["--config", "good/ruff.toml", "--fix"],
    ] {
        std::fs::write(dir.path().join("a.py"), "import os\nprint(missing)\n").unwrap();
        let output = rasp(dir.path(), &[args, &["--output-format", "json"]].concat());
        assert_eq!(output.status.code(), Some(1), "{args:?}: {output:?}");
        assert_eq!(report(&output)["failed"], json!([]), "{args:?}");
    }
}

#[test]
fn a_project_folder_named_like_a_script_still_reports_a_broken_ruff_config() {
    let dir = project(&[
        ("discord.py/a.js", b"debugger;\n"),
        ("discord.py/pyproject.toml", b"[tool.ruff]\nunknown = 1\n"),
    ]);
    let output = rasp(&dir.path().join("discord.py"), &["--output-format", "json"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
}
