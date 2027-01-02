use std::io::{Read as _, Write as _};
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

const LEFT_OUT: &str = "SELECT a  from c\n";

const ISSUES: &str = "https://github.com/pulkitxm/rasp/issues";

fn binary() -> PathBuf {
    std::env::var_os("RASP_CRASH_BINARY")
        .map_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_rasp")), PathBuf::from)
}

#[cfg(unix)]
#[path = "support/signals.rs"]
mod signals;

struct Project {
    folder: tempfile::TempDir,
    scratch: tempfile::TempDir,
}

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let project = Self {
            folder: tempfile::tempdir().unwrap(),
            scratch: tempfile::tempdir().unwrap(),
        };
        for (name, text) in files {
            let path = project.path(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        project
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.path(name)).unwrap()
    }

    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(binary());
        _ = command
            .args(arguments)
            .current_dir(self.folder.path())
            .env("RASP_NO_CACHE", "1")
            .env("NO_COLOR", "1")
            .env("TMPDIR", self.scratch.path())
            .env("TMP", self.scratch.path())
            .env("TEMP", self.scratch.path())
            .env_remove("CI")
            .env_remove("GITHUB_ACTIONS")
            .env_remove("RASP_CRASH_DETAILS");
        command
    }

    fn rasp(&self, arguments: &[&str], crashes: &str) -> Output {
        let output = self
            .command(arguments)
            .env("RASP_CRASH_ON", crashes)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let left: Vec<PathBuf> = std::fs::read_dir(self.scratch.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                let is_empty =
                    || std::fs::read_dir(path).is_ok_and(|mut inside| inside.next().is_none());
                !(cfg!(windows) && is_empty())
            })
            .collect();
        assert_eq!(left, Vec::<PathBuf>::new(), "{}", text(&output));
        output
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn text(output: &Output) -> String {
    format!("{}{}", stdout(output), stderr(output))
}

fn times(output: &Output, wanted: &str) -> usize {
    text(output).matches(wanted).count()
}

fn json(output: &Output) -> serde_json::Value {
    serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {}", text(output)))
}

fn findings(report: &serde_json::Value) -> Vec<(String, String)> {
    report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|found| {
            (
                found["path"].as_str().unwrap().to_owned(),
                found["rule"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn assert_left_out(output: &Output, engine: &str, file: &str) {
    assert_eq!(output.status.code(), Some(2), "{}", text(output));
    let line = text(output)
        .lines()
        .find(|line| line.contains(engine) && line.contains(file) && line.contains("crashed"))
        .map(str::to_owned);
    assert!(line.is_some(), "{engine} {file}: {}", text(output));
    assert_eq!(times(output, ISSUES), 1, "{}", text(output));
    assert_eq!(times(output, "panicked"), 0, "{}", text(output));
    assert_eq!(times(output, "astral"), 0, "{}", text(output));
}

#[test]
fn a_file_that_crashes_sqruff_leaves_every_other_file_checked() {
    let project = Project::new(&[
        ("bad.sql", LEFT_OUT),
        ("good.sql", "SELECT a  from b\n"),
        ("a.py", "import os\nx=1\n"),
        ("a.js", "debugger\n"),
    ]);
    let output = project.rasp(&["lint", "--output-format", "json", "."], "sqruff=bad.sql");
    assert_left_out(&output, "sqruff", "bad.sql");
    let report = json(&output);
    let found = findings(&report);
    for (path, rule) in [
        ("good.sql", "sqruff/CP01"),
        ("a.py", "ruff/F401"),
        ("a.js", "oxlint/eslint/no-debugger"),
    ] {
        assert_eq!(
            found
                .iter()
                .filter(|(at, id)| at == path && id == rule)
                .count(),
            1,
            "{found:?}"
        );
    }
    assert_eq!(report["summary"]["complete"], false);
    assert!(report["failed"].to_string().contains("bad.sql"));
    assert!(!found.iter().any(|(path, _)| path == "bad.sql"));

    let output = project.rasp(&["fmt", "."], "sqruff fix=bad.sql");
    assert_left_out(&output, "sqruff", "bad.sql");
    assert_eq!(project.read("bad.sql"), LEFT_OUT);
    assert_eq!(project.read("good.sql"), "SELECT a FROM b\n");
    assert_eq!(project.read("a.py"), "import os\n\nx = 1\n");
    assert_eq!(project.read("a.js"), "debugger;\n");
    assert!(
        stdout(&output).contains("formatted 3 files"),
        "{}",
        text(&output)
    );
}

#[test]
fn a_file_that_crashes_the_built_in_java_and_kotlin_rules_is_left_out_alone() {
    let project = Project::new(&[
        ("Bad.java", "class Bad { int A_b; }\n"),
        ("Good.java", "class Good { int A_b; }\n"),
        ("bad.kt", "val a  = 1\n"),
        ("good.kt", "val a  = 1\n"),
    ]);
    for (engine, bad, good) in [
        ("checkstyle or pmd", "Bad.java", "Good.java"),
        ("ktlint", "bad.kt", "good.kt"),
    ] {
        let crashes = format!("{engine}={bad}");
        let lint = ["lint", "--output-format", "json", "."];
        let output = project.rasp(&lint, &crashes);
        assert_left_out(&output, engine, bad);
        let found = findings(&json(&output));
        assert!(found.iter().any(|(path, _)| path == good), "{found:?}");
        assert!(found.iter().all(|(path, _)| path != bad), "{found:?}");
    }
}

#[test]
fn sarif_and_a_report_file_say_that_a_file_was_left_out() {
    let project = Project::new(&[
        ("bad.sql", LEFT_OUT),
        ("good.sql", "SELECT a  from b\n"),
        ("a.py", "import os\n"),
    ]);
    let output = project.rasp(&["lint", "--output-format", "sarif", "."], "sqruff=bad.sql");
    assert_left_out(&output, "sqruff", "bad.sql");
    let run = &json(&output)["runs"][0];
    assert_eq!(run["invocations"][0]["executionSuccessful"], false);
    let output = project.rasp(
        &["lint", "--output-format", "json", "-o", "report.json", "."],
        "sqruff=bad.sql",
    );
    assert_left_out(&output, "sqruff", "bad.sql");
    let report: serde_json::Value = serde_json::from_str(&project.read("report.json")).unwrap();
    assert!(findings(&report).iter().any(|(path, _)| path == "good.sql"));
    assert_eq!(report["summary"]["complete"], false);
}

#[test]
fn a_crash_changes_nothing_in_the_findings_for_other_files() {
    let project = Project::new(&[
        ("one two.py", "import os\r\nimport sys\r\n"),
        ("crash.py", "import os\n"),
        ("sub/three.py", "\u{feff}import json"),
        ("é.js", "debugger\n"),
        ("crash.js", "debugger\n"),
        ("four.ts", "debugger\nvar a = 1\n"),
        ("five.sql", "SELECT a  from b\n"),
        ("crash.sql", "SELECT a  from b\n"),
        ("typo.md", concat!("t", "eh receive\n")),
        ("crash.md", concat!("t", "eh rec", "ieve\n")),
        ("todo.sh", "<<<<<<< HEAD\n=======\n>>>>>>> x\n"),
        ("crash.sh", "<<<<<<< HEAD\n=======\n>>>>>>> x\n"),
    ]);
    for (command, format, engine, file) in [
        ("lint", "--output-format", "ruff", "crash.py"),
        ("lint", "--output-format", "oxlint", "crash.js"),
        ("lint", "--output-format", "sqruff", "crash.sql"),
        ("spell", "--format", "spell", "crash.md"),
        ("check", "--format", "check", "crash.sh"),
    ] {
        let whole = json(&project.rasp(&[command, format, "json", "."], ""));
        let output = project.rasp(&[command, format, "json", "."], &format!("{engine}={file}"));
        assert_left_out(&output, engine, file);
        let report = json(&output);
        let expected: Vec<(String, String)> = findings(&whole)
            .into_iter()
            .filter(|(path, rule)| path != file || (command == "lint" && !rule.starts_with(engine)))
            .collect();
        assert_eq!(findings(&report), expected, "{engine}");
        assert_ne!(expected, findings(&whole), "{engine}");
        assert_eq!(report["summary"]["complete"], false, "{engine}");
        assert!(report["failed"].to_string().contains(file), "{engine}");
    }
}

#[test]
fn files_written_before_the_crash_are_still_reported() {
    let names: Vec<String> = (0..40).map(|n| format!("f{n:02}.css")).collect();
    let mut files: Vec<(&str, &str)> = names
        .iter()
        .map(|name| (name.as_str(), "a{b:c;}"))
        .collect();
    files.push(("z.css", "a{b:c;}"));
    files.push(("one.py", "x=1\n"));
    files.push(("two.py", "x=1\n"));
    files.push(("bad.py", "x = (\n"));
    let project = Project::new(&files);
    let output = project.rasp(&["fmt", "."], "the CSS formatter=z.css,ruff format=two.py");
    assert_left_out(&output, "CSS formatter", "z.css");
    assert_left_out(&output, "ruff format", "two.py");
    assert_eq!(project.read("z.css"), "a{b:c;}");
    assert_eq!(project.read("two.py"), "x=1\n");
    assert_eq!(project.read("one.py"), "x = 1\n");
    for name in &names {
        assert_eq!(project.read(name), "a {\n  b: c;\n}\n");
        assert_eq!(times(&output, name), 1, "{}", text(&output));
    }
    assert_eq!(times(&output, "bad.py"), 1, "{}", text(&output));
    assert!(
        stdout(&output).contains("formatted 41 files"),
        "{}",
        text(&output)
    );
    let again = project.rasp(&["fmt", "."], "");
    assert!(
        stdout(&again).contains("formatted 2 files"),
        "{}",
        text(&again)
    );
}

#[test]
fn fixes_made_before_the_crash_are_still_counted() {
    const WRONG: &str = concat!("They will rec", "ieve the cat and the dog.\n");
    let names: Vec<String> = (0..30).map(|n| format!("f{n:02}")).collect();
    let python: Vec<String> = names.iter().map(|name| format!("{name}.py")).collect();
    let words: Vec<String> = names.iter().map(|name| format!("{name}.md")).collect();
    let mut files: Vec<(&str, &str)> = Vec::new();
    files.extend(python.iter().map(|name| (name.as_str(), "import os\n")));
    files.extend(words.iter().map(|name| (name.as_str(), WRONG)));
    files.push(("z.py", "import os\n"));
    files.push(("z.md", WRONG));
    let project = Project::new(&files);
    let output = project.rasp(&["lint", "--fix", "z.py", "f00.py", "f01.py"], "ruff=z.py");
    assert_left_out(&output, "ruff", "z.py");
    let output = project.rasp(&["spell", "--fix", "--format", "json"], "spell=z.md");
    assert_left_out(&output, "spell", "z.md");
    assert_eq!(json(&output)["summary"]["fixesApplied"], 30);
    assert_eq!(project.read("f07.md"), WRONG.replace("ie", "ei"));
    assert_eq!(project.read("z.md"), WRONG);
    assert_eq!(project.read("z.py"), "import os\n");
    assert_eq!(project.read("f00.py"), "");
}

#[test]
fn an_engine_that_crashes_on_every_file_is_stopped_and_the_rest_goes_on() {
    let names: Vec<String> = (0..60).map(|n| format!("f{n:02}.css")).collect();
    let mut files: Vec<(&str, &str)> = names
        .iter()
        .map(|name| (name.as_str(), "a{b:c;}"))
        .collect();
    files.push(("a.js", "a\n"));
    let project = Project::new(&files);
    let output = project.rasp(&["fmt", "."], "the CSS formatter=.css");
    assert_left_out(&output, "the CSS formatter", "f00.css");
    assert_eq!(
        times(
            &output,
            "files, so it was stopped and did not finish the others"
        ),
        1,
        "{}",
        text(&output)
    );
    assert_eq!(project.read("a.js"), "a;\n");
    assert_eq!(project.read("f59.css"), "a{b:c;}");
    assert!(
        stdout(&output).contains("60 files could not be formatted"),
        "{}",
        text(&output)
    );
}

#[test]
fn a_crash_on_piped_text_prints_no_text_and_names_the_file() {
    let project = Project::new(&[]);
    for (arguments, engine) in [
        (["fmt", "--stdin-filepath", "a.css"], "the CSS formatter"),
        (["fmt", "--stdin-filepath", "a.py"], "ruff format"),
        (["lint", "--stdin-filename", "a.py"], "ruff"),
    ] {
        let mut command = project.command(&arguments);
        if arguments[0] == "lint" {
            _ = command.arg("-");
        }
        let mut child = command
            .env("RASP_CRASH_ON", format!("{engine}={}", arguments[2]))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(b"import os\n")
            .unwrap();
        let output = child.wait_with_output().unwrap();
        assert_left_out(&output, engine, arguments[2]);
        assert_eq!(stdout(&output), "", "{engine}");
        let lines = stderr(&output)
            .lines()
            .filter(|line| !line.starts_with("warning: Detected debug build"))
            .count();
        assert_eq!(lines, 1, "{}", stderr(&output));
    }
}

#[test]
fn details_show_the_place_of_the_crash() {
    let project = Project::new(&[("a.css", "a{b:c;}")]);
    let output = project
        .command(&["fmt", "."])
        .env("RASP_CRASH_ON", "the CSS formatter=a.css")
        .env("RASP_CRASH_DETAILS", "1")
        .output()
        .unwrap();
    assert!(stderr(&output).contains("lib.rs:"), "{}", text(&output));
    assert!(
        stderr(&output).contains("with a second line"),
        "{}",
        text(&output)
    );
}

#[test]
fn a_state_file_of_another_process_is_not_read() {
    let project = Project::new(&[("a.css", "a{b:c;}")]);
    let folder = project.path("rasp-crash-other");
    std::fs::create_dir_all(&folder).unwrap();
    let state = folder.join("state.json");
    std::fs::write(
        &state,
        r#"{"crashes":[["the CSS formatter","a.css","no"]],"kept":[]}"#,
    )
    .unwrap();
    let output = project
        .command(&["fmt", "a.css"])
        .env("RASP_CRASH_STATE", &folder)
        .env("RASP_CRASH_RESTARTED", "1")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", text(&output));
    assert!(state.exists());
    assert_ne!(project.read("a.css"), "a{b:c;}");
}

#[test]
fn an_analysis_of_a_whole_project_stops_and_names_the_file() {
    let project = Project::new(&[
        ("package.json", "{\"name\":\"a\",\"main\":\"a.js\"}"),
        ("a.js", "import './b.js';\n"),
        ("b.js", "export const unused = 1;\n"),
        ("c.py", "import os\n"),
        ("dist/index.html", "<html></html>\n"),
        ("locales/en.json", "{\"a\":\"a\"}\n"),
        ("locales/fr.json", "{\"a\":\"b\"}\n"),
    ]);
    for (arguments, engine, file) in [
        (&["deadcode", "."][..], "deadcode", "b.js"),
        (&["deadcode", "--lang", "python", "."], "deadcode", "c.py"),
        (&["i18n", "check"], "the i18n check", "fr.json"),
        (
            &["audit", "web", "dist", "--static-only"],
            "the site audit",
            "index.html",
        ),
    ] {
        let output = project.rasp(arguments, &format!("{engine}={file}"));
        assert_left_out(&output, engine, file);
        assert_eq!(stdout(&output), "", "{arguments:?}");
    }
}

#[test]
fn a_crash_in_loc_and_schema_leaves_out_one_file() {
    let project = Project::new(&[
        ("schema.json", "{\"type\":\"object\"}"),
        (
            "rasp.toml",
            "[[schema.mappings]]\nfiles = \"*.data.json\"\nschema = \"schema.json\"\n",
        ),
        ("a.data.json", "[]"),
        ("b.data.json", "[]"),
        ("a.rs", "fn a() {}\n"),
        ("b.rs", "fn b() {}\n"),
    ]);
    let output = project.rasp(&["loc", "--output", "json"], "the line counter=a.rs");
    assert_left_out(&output, "the line counter", "a.rs");
    let rust = &json(&output)["Rust"];
    assert_eq!(rust["reports"].as_array().unwrap().len(), 1, "{rust}");
    assert_eq!(rust["inaccurate"], true, "{rust}");
    let output = project.rasp(
        &["schema", "validate", "--format", "json"],
        "the schema check=a.data.json",
    );
    assert_left_out(&output, "the schema check", "a.data.json");
    assert!(stdout(&output).contains("b.data.json"), "{}", text(&output));
    assert_eq!(
        json(&output)["summary"]["complete"],
        false,
        "{}",
        text(&output)
    );
}

#[test]
fn a_notebook_keeps_its_wide_integers_when_another_file_crashes() {
    let notebook = "{\n \"cells\": [\n  {\n   \"cell_type\": \"code\",\n   \"execution_count\": null,\n   \"metadata\": {\"id\": 123456789012345678901234567890},\n   \"outputs\": [],\n   \"source\": [\"import os\\n\", \"x=1\"]\n  }\n ],\n \"metadata\": {},\n \"nbformat\": 4,\n \"nbformat_minor\": 5\n}\n";
    let names: Vec<String> = (0..6).map(|n| format!("n{n}.ipynb")).collect();
    let mut files: Vec<(&str, &str)> = names.iter().map(|name| (name.as_str(), notebook)).collect();
    files.push(("z.py", "x=1\n"));
    for (arguments, engine) in [
        (&["fmt", "."][..], "ruff format"),
        (&["lint", "--fix", "."], "ruff"),
    ] {
        let expected = Project::new(&files);
        assert_eq!(expected.rasp(arguments, "").status.code(), Some(0));
        for _ in 0..5 {
            let project = Project::new(&files);
            let output = project.rasp(arguments, &format!("{engine}=z.py"));
            assert_left_out(&output, engine, "z.py");
            for name in &names {
                assert_eq!(project.read(name), expected.read(name), "{arguments:?}");
                assert!(
                    project
                        .read(name)
                        .contains("123456789012345678901234567890")
                );
                assert_ne!(project.read(name), notebook, "{arguments:?}");
            }
        }
    }
}

#[test]
fn a_diff_of_fixes_is_printed_once_for_each_file() {
    let names: Vec<String> = (0..30).map(|n| format!("n{n}.py")).collect();
    let mut files: Vec<(&str, &str)> = names
        .iter()
        .map(|name| (name.as_str(), "import os\n"))
        .collect();
    files.push(("z.py", "import os\n"));
    let project = Project::new(&files);
    let output = project.rasp(&["lint", "--diff", "."], "ruff=z.py");
    assert_left_out(&output, "ruff", "z.py");
    assert_eq!(
        stdout(&output).matches("\n+++ ").count(),
        30,
        "{}",
        text(&output)
    );
}

#[test]
fn python_fixes_made_before_the_crash_are_still_counted() {
    let names: Vec<String> = (0..30).map(|n| format!("n{n}.py")).collect();
    let mut files: Vec<(&str, &str)> = names
        .iter()
        .map(|name| (name.as_str(), "import os\n"))
        .collect();
    files.push(("z.py", "import os\n"));
    let project = Project::new(&files);
    let output = project.rasp(
        &["lint", "--fix", "--output-format", "full", "."],
        "ruff=z.py",
    );
    assert_left_out(&output, "ruff", "z.py");
    assert!(
        stdout(&output).contains("Found 30 errors (30 fixed, 0 remaining)."),
        "{}",
        text(&output)
    );
    assert_eq!(project.read("z.py"), "import os\n");
    assert_eq!(project.read("n7.py"), "");
}

#[cfg(unix)]
#[test]
fn a_fix_of_clippy_is_still_counted_beside_one_that_failed() {
    let manifest = |name: &str| format!("[package]\nname = \"{name}\"\nedition = \"2024\"\n");
    let (good, bad) = (manifest("good"), manifest("bad"));
    let source = "pub fn a() -> i32 {\n    return 1;\n}\n";
    let project = Project::new(&[
        ("good/Cargo.toml", &good),
        ("good/src/lib.rs", source),
        ("bad/Cargo.toml", &bad),
        ("bad/src/lib.rs", source),
        ("z.py", "import os\n"),
    ]);
    let tools = Project::new(&[]);
    let cargo = script(
        &tools,
        "cargo",
        "case \"$1 $PWD\" in\n\
         \"clippy \"*/bad)\n\
         if test -e \"$TOOL_LOG\"; then exit 1; fi\n\
         echo > \"$TOOL_LOG\" ;;\n\
         esac\n\
         exec cargo \"$@\"\n",
    );
    let output = project
        .command(&["lint", "--fix", "--output-format", "json", "."])
        .env("RASP_CRASH_ON", "ruff=z.py")
        .env("RASP_CARGO", cargo)
        .env("TOOL_LOG", tools.path("log"))
        .output()
        .unwrap();
    assert_left_out(&output, "ruff", "z.py");
    assert_eq!(
        project.read("good/src/lib.rs"),
        "pub fn a() -> i32 {\n    1\n}\n"
    );
    assert_eq!(project.read("bad/src/lib.rs"), source);
    let summary = &json(&output)["summary"];
    assert_eq!(summary["filesFixed"], 1, "{}", text(&output));
    assert_eq!(summary["fixesApplied"], 1, "{}", text(&output));
}

fn piped(project: &Project, arguments: &[&str], crashes: &str, input: &str) -> Output {
    let mut child = project
        .command(arguments)
        .env("RASP_CRASH_ON", crashes)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(input.as_bytes()).unwrap();
    drop(stdin);
    child.wait_with_output().unwrap()
}

#[test]
fn files_fixed_before_the_crash_are_still_counted() {
    let mut names: Vec<String> = (0..30).map(|n| format!("n{n}.py")).collect();
    names.push("z.py".to_owned());
    let mut files: Vec<(&str, &str)> = names
        .iter()
        .map(|name| (name.as_str(), "import os\n"))
        .collect();
    let script = "const total = 1;\nexport { total as total };\n";
    files.push(("a.js", script));
    files.push(("B.kt", "val a=1\n"));
    let project = Project::new(&files);
    let args = ["lint", "--fix", "--output-format", "json", "."];
    let fixed = |project: &Project, crashes: &str| {
        let output = project.rasp(&args, crashes);
        let count = json(&output)["summary"]["filesFixed"].as_u64().unwrap();
        (count, output)
    };
    let (all, _) = fixed(&Project::new(&files), "");
    assert_eq!(all, 33);
    let (others, output) = fixed(&project, "ruff=z.py");
    assert_left_out(&output, "ruff", "z.py");
    assert_eq!(others, 32, "{}", text(&output));
    assert_eq!(project.read("z.py"), "import os\n");
    assert_eq!(project.read("n7.py"), "");
}

const FIXED_BY_EVERY_ENGINE: [(&str, &str); 8] = [
    ("a.swift", "let a = 1;\nlet b = 2;\n"),
    (
        "a.rb",
        "# frozen_string_literal: true\n\nputs \"a\"\nputs \"b\"\n",
    ),
    ("A.kt", "val a=1\nval b=2\n"),
    ("a.js", "const total = 1;\nexport { total as total };\n"),
    ("a.py", "import os\nimport sys\n"),
    ("z.py", "import os\n"),
    ("z.kt", "val a=1\n"),
    ("z.swift", "let a = 1;\n"),
];

#[test]
fn problems_fixed_before_a_crash_are_counted_once() {
    let fixed = |crashes: &str| {
        let project = Project::new(&FIXED_BY_EVERY_ENGINE);
        let output = project.rasp(&["lint", "--fix", "--output-format", "json", "."], crashes);
        let summary = json(&output)["summary"].clone();
        let count = |name: &str| summary[name].as_u64().unwrap();
        (count("filesFixed"), count("fixesApplied"), text(&output))
    };
    let (files, problems, all) = fixed("");
    assert_eq!(files, 8, "{all}");
    assert!(problems > files, "{all}");
    for (crashes, engine, file) in [
        ("ruff=z.py", "ruff", "z.py"),
        ("ktlint=z.kt", "ktlint", "z.kt"),
        ("swiftlint=z.swift", "swiftlint", "z.swift"),
    ] {
        let alone = Project::new(&[FIXED_BY_EVERY_ENGINE
            .into_iter()
            .find(|(name, _)| *name == file)
            .unwrap()]);
        let output = alone.rasp(&["lint", "--fix", "--output-format", "json", "."], "");
        let of_one = json(&output)["summary"]["fixesApplied"].as_u64().unwrap();
        let (others, solved, said) = fixed(crashes);
        assert_eq!((others, solved), (7, problems - of_one), "{engine}: {said}");
    }
}

#[test]
fn a_preview_shows_every_fix_after_a_crash() {
    for (crashes, left_out) in [
        ("ruff=z.py", "z.py"),
        ("ktlint=z.kt", "z.kt"),
        ("swiftlint=z.swift", "z.swift"),
    ] {
        let project = Project::new(&FIXED_BY_EVERY_ENGINE);
        let diff = project.path("changes.diff");
        let output = project
            .command(&["lint", "--fix", "--output-format", "json", "."])
            .env("RASP_CRASH_ON", crashes)
            .env("RASP_PREVIEW_DIFF", &diff)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{}", text(&output));
        assert_eq!(json(&output)["summary"]["filesFixed"], 7, "{crashes}");
        let diff = std::fs::read_to_string(diff).unwrap();
        for (name, before) in FIXED_BY_EVERY_ENGINE {
            let shown =
                diff.contains(&format!("+++ {name}")) || diff.contains(&format!("b/{name}"));
            assert_eq!(shown, name != left_out, "{crashes}: {name} in {diff}");
            assert_eq!(project.read(name), before, "{crashes}: {name}");
        }
    }
}

#[test]
fn an_agent_hook_still_reports_the_other_files() {
    let project = Project::new(&[
        ("a.sh", "<<<<<<< a\n=======\n>>>>>>> b\n"),
        ("bad.sh", "echo\n"),
    ]);
    let payload = serde_json::json!({
        "cwd": project.folder.path(),
        "tool_input": { "patch": "*** Update File: a.sh\n*** Update File: bad.sh\n" },
        "file_path": "a.sh",
        "path": "bad.sh",
    });
    let output = piped(
        &project,
        &["hook", "claude", "post-tool"],
        "check=bad.sh",
        &payload.to_string(),
    );
    assert_left_out(&output, "check", "bad.sh");
    assert!(text(&output).contains("a.sh:1"), "{}", text(&output));
}

#[test]
fn an_agent_that_stops_hears_of_findings_and_crashes_but_is_not_held_by_a_crash() {
    let stop = |crash: &str| {
        let project = Project::new(&[
            ("a.sh", "<<<<<<< a\n=======\n>>>>>>> b\n"),
            ("bad.sh", "echo\n"),
        ]);
        git(&project, &["init", "-q"]);
        let payload = serde_json::json!({ "cwd": project.folder.path() }).to_string();
        piped(&project, &["hook", "claude", "stop"], crash, &payload)
    };
    let output = stop("check=bad.sh");
    assert_eq!(output.status.code(), Some(0), "{}", text(&output));
    let answer = json(&output);
    assert_eq!(answer["decision"], "block");
    let reason = answer["reason"].as_str().unwrap();
    assert!(reason.contains("a.sh:1"), "{reason}");
    assert!(reason.contains("check crashed on bad.sh"), "{reason}");
    let output = stop("check=a.sh");
    assert_eq!(output.status.code(), Some(1), "{}", text(&output));
    assert_eq!(stdout(&output), "");
    assert!(text(&output).contains("check crashed on a.sh"));
}

#[test]
fn a_crash_ends_a_run_that_lints_only_files_of_other_tools() {
    for format in ["", "json", "sarif", "github"] {
        for fix in [false, true] {
            let project = Project::new(&[
                ("bad.sql", "SELECT b  from c\n"),
                ("good.sql", "SELECT a  from b\n"),
            ]);
            let mut arguments = vec!["lint"];
            if !format.is_empty() {
                arguments.extend(["--output-format", format]);
            }
            if fix {
                arguments.push("--fix");
            }
            arguments.push(".");
            let output = project.rasp(&arguments, "sqruff=bad.sql");
            assert_left_out(&output, "sqruff", "bad.sql");
            assert_eq!(
                project.read("good.sql") == "SELECT a FROM b\n",
                fix,
                "{}",
                text(&output)
            );
            assert_eq!(project.read("bad.sql"), "SELECT b  from c\n");
            if !fix {
                assert!(times(&output, "good.sql") > 0, "{}", text(&output));
            }
        }
    }
}

#[test]
fn lint_does_not_count_a_crashed_file_as_checked() {
    let project = Project::new(&[
        ("a.py", "import os\n"),
        ("b.py", "import os\n"),
        ("c.js", "debugger\n"),
        ("d.js", "debugger\n"),
        ("e.sql", "SELECT a  from b\n"),
    ]);
    for (arguments, crashes, checked) in [
        (&["."][..], "", 5),
        (&["."], "ruff=a.py,oxlint=c.js", 3),
        (&["."], "sqruff=e.sql", 4),
        (&["a.py", "b.py"], "ruff=a.py", 1),
    ] {
        let mut all = vec!["lint", "--output-format", "json"];
        all.extend(arguments);
        let output = project.rasp(&all, crashes);
        assert_eq!(
            json(&output)["filesChecked"],
            checked,
            "{crashes}: {}",
            text(&output)
        );
    }
}

#[test]
fn a_server_and_a_run_that_reads_its_input_end_when_they_crash() {
    let project = Project::new(&[("a.js", "debugger\n")]);
    let uri = if cfg!(windows) {
        format!("file:///{}", project.path("a.js").display()).replace('\\', "/")
    } else {
        format!("file://{}", project.path("a.js").display())
    };
    let message = |body: serde_json::Value| {
        let body = body.to_string();
        format!("Content-Length: {}\r\n\r\n{body}", body.len())
    };
    let folder = uri.trim_end_matches("/a.js");
    let messages = [
        serde_json::json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {
                "processId": null, "rootUri": folder, "capabilities": {},
                "workspaceFolders": [{ "uri": folder, "name": "a" }],
            },
        }),
        serde_json::json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} }),
        serde_json::json!({
            "jsonrpc": "2.0", "method": "textDocument/didOpen",
            "params": { "textDocument": {
                "uri": uri, "languageId": "javascript", "version": 1, "text": "debugger\n",
            } },
        }),
    ]
    .map(message);
    let mut child = project
        .command(&["lint", "--lsp"])
        .env("RASP_CRASH_ON", "oxlint=a.js")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(messages[0].as_bytes()).unwrap();
    let mut answer = [0; 16];
    child
        .stdout
        .as_mut()
        .unwrap()
        .read_exact(&mut answer)
        .unwrap();
    stdin.write_all(messages[1..].concat().as_bytes()).unwrap();
    let output = child.wait_with_output().unwrap();
    drop(stdin);
    assert_left_out(&output, "oxlint", "a.js");
    let earlier = stdout(&project.rasp(&["loc", "--output", "json"], ""));
    let output = piped(
        &project,
        &["loc", "--input", "stdin", "."],
        "the line counter=a.js",
        &earlier,
    );
    assert_left_out(&output, "the line counter", "a.js");
    assert_eq!(stdout(&output), "");
}

#[cfg(target_os = "linux")]
#[test]
fn a_file_name_that_is_not_utf_8_does_not_stop_the_recovery() {
    use std::os::unix::ffi::OsStrExt as _;
    let project = Project::new(&[("z.css", "a{b:c;}")]);
    let odd = project
        .folder
        .path()
        .join(std::ffi::OsStr::from_bytes(b"\xe9.css"));
    std::fs::write(&odd, "a{b:c;}").unwrap();
    let scratch = project
        .scratch
        .path()
        .join(std::ffi::OsStr::from_bytes(b"t\xe9mp"));
    std::fs::create_dir_all(&scratch).unwrap();
    let output = project
        .command(&["fmt", "."])
        .env("RASP_CRASH_ON", "the CSS formatter=z.css")
        .env("TMPDIR", &scratch)
        .output()
        .unwrap();
    assert_left_out(&output, "the CSS formatter", "z.css");
    assert_ne!(std::fs::read_to_string(&odd).unwrap(), "a{b:c;}");
    assert_eq!(std::fs::read_dir(&scratch).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn a_run_that_lost_its_state_does_not_start_again() {
    let project = Project::new(&[("a.css", "a{b:c;}")]);
    let script = "RASP_CRASH_RESTARTED=$$ RASP_CRASH_STATE=/missing exec \"$0\" fmt .";
    let output = Command::new("sh")
        .args(["-c", script])
        .arg(binary())
        .current_dir(project.folder.path())
        .env("RASP_NO_CACHE", "1")
        .env("RASP_CRASH_ON", "the CSS formatter=a.css")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2), "{}", text(&output));
    assert_eq!(times(&output, ISSUES), 1, "{}", text(&output));
}

#[test]
fn a_doctor_run_that_crashes_reports_no_score() {
    let project = Project::new(&[
        ("package.json", "{\"name\":\"a\"}"),
        ("a.js", "debugger\n"),
        ("b.js", "debugger\n"),
    ]);
    let output = project.rasp(&["doctor"], "oxlint=b.js");
    assert_eq!(output.status.code(), Some(2), "{}", text(&output));
    assert!(
        text(&output).contains("oxlint crashed on"),
        "{}",
        text(&output)
    );
    assert!(!stdout(&output).contains("/100"), "{}", text(&output));
}

#[test]
fn a_doctor_run_without_ruff_does_not_pass() {
    let project = Project::new(&[
        (
            "pyproject.toml",
            "[project]\nname = \"a\"\nversion = \"1.0.0\"\n",
        ),
        ("a.py", "import os\n"),
        ("b.py", "import os\n"),
    ]);
    let whole = json(&project.rasp(&["doctor", "--format", "json"], ""));
    assert_eq!(whole["summary"]["gate"]["passed"], true, "{whole}");
    let output = project.rasp(&["doctor", "--format", "json"], "ruff=b.py");
    let report = json(&output);
    assert_eq!(output.status.code(), Some(2), "{}", text(&output));
    assert_eq!(report["summary"]["gate"]["passed"], false, "{report}");
    let reasons = report["summary"]["gate"]["reasons"].to_string();
    assert!(reasons.contains("ruff failed"), "{report}");
}

#[test]
fn a_stopped_engine_still_reports_what_it_wrote() {
    let names: Vec<String> = (0..60).map(|n| format!("a{n:02}")).collect();
    let files: Vec<(String, &str)> = names
        .iter()
        .flat_map(|name| {
            [
                (format!("{name}.css"), "a{b:c;}"),
                (format!("{name}.py"), "import os\n"),
                (format!("{name}.txt"), concat!("rec", "ieve\n")),
            ]
        })
        .collect();
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (name.as_str(), *text))
        .collect();
    let written = |project: &Project, kind: &str| {
        files
            .iter()
            .filter(|(name, text)| name.ends_with(kind) && project.read(name) != *text)
            .count()
    };
    for (arguments, engine, kind) in [
        (&["fmt", "."][..], "the CSS formatter", ".css"),
        (
            &["lint", "--fix", "--output-format", "full", "."],
            "ruff",
            ".py",
        ),
        (
            &["spell", "--fix", "--format", "json", "."],
            "spell",
            ".txt",
        ),
    ] {
        let project = Project::new(&files);
        let crashes: Vec<String> = (3..6).map(|n| format!("{engine}={n}{kind}")).collect();
        let output = project.rasp(arguments, &crashes.join(","));
        assert_eq!(output.status.code(), Some(2), "{}", text(&output));
        assert_eq!(
            stderr(&output)
                .matches("so it was stopped and did not finish")
                .count(),
            1,
            "{}",
            text(&output)
        );
        let count = written(&project, kind);
        let said = match arguments[0] {
            "fmt" => stdout(&output).contains(&format!("formatted {count} file")),
            "lint" => {
                count == 0 || stdout(&output).contains(&format!("({count} fixed, 0 remaining)"))
            }
            _ => json(&output)["summary"]["fixesApplied"] == count,
        };
        assert!(said, "{count} {kind}: {}", text(&output));
    }
}

fn ask_mcp(
    project: &Project,
    crashes: &str,
    method: &str,
    params: &serde_json::Value,
) -> serde_json::Value {
    let request = |id: u8, method: &str, params: serde_json::Value| {
        serde_json::json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
            .to_string()
            + "\n"
    };
    let input = [
        request(1, method, params.clone()),
        request(2, "ping", serde_json::json!({})),
    ]
    .concat();
    let output = piped(project, &["mcp"], crashes, &input);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output));
    let replies: Vec<serde_json::Value> = stdout(&output)
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(replies.len(), 2, "{replies:?}");
    let reply = replies.iter().find(|reply| reply["id"] == 1).unwrap();
    reply.clone()
}

fn call_through_mcp(
    project: &Project,
    crashes: &str,
    tool: &str,
    arguments: &serde_json::Value,
) -> serde_json::Value {
    let call = serde_json::json!({ "name": tool, "arguments": arguments });
    ask_mcp(project, crashes, "tools/call", &call)["result"].clone()
}

fn check_through_mcp(
    project: &Project,
    crashes: &str,
    arguments: &serde_json::Value,
) -> serde_json::Value {
    let check = call_through_mcp(project, crashes, "check", arguments);
    assert_eq!(check["isError"], false, "{check}");
    check["structuredContent"].clone()
}

#[test]
fn a_crash_in_a_check_does_not_end_the_mcp_server() {
    let project = Project::new(&[
        ("rasp.toml", ""),
        ("a.sh", "<<<<<<< a\n=======\n>>>>>>> b\n"),
        ("b.sh", "echo\n"),
    ]);
    let result = check_through_mcp(&project, "check=b.sh", &serde_json::json!({}));
    assert_eq!(result["errors"], 2, "{result}");
    assert_eq!(result["files_checked"], 2, "{result}");
    assert!(result["failed"].to_string().contains("b.sh"), "{result}");
}

#[test]
fn a_crash_in_any_tool_does_not_end_the_mcp_server() {
    let project = Project::new(&[
        ("rasp.toml", ""),
        ("package.json", "{\"name\":\"a\",\"main\":\"a.js\"}\n"),
        ("a.js", "import \"./b.js\";\n"),
        ("b.js", "export const unused = 1;\n"),
        ("b.sh", "echo   \n"),
        ("b.css", "a{b:c;}\n"),
        ("c.css", "a{b:c;}\n"),
        ("dist/index.html", "<html></html>\n"),
        ("locales/en.json", "{\"a\":\"a\"}\n"),
        ("locales/fr.json", "{\"a\":\"b\"}\n"),
    ]);
    let none = serde_json::json!({});
    let site = serde_json::json!({ "target": "dist", "static_only": true });
    for (tool, arguments, crashes, file) in [
        ("fix", &none, "check=b.sh", "b.sh"),
        ("deadcode", &none, "deadcode=b.js", "b.js"),
        ("audit", &site, "the site audit=index.html", "index.html"),
        ("i18n_check", &none, "the i18n check=fr.json", "fr.json"),
        ("i18n_missing", &none, "the i18n check=fr.json", "fr.json"),
    ] {
        let result = call_through_mcp(&project, crashes, tool, arguments);
        assert_eq!(result["isError"], true, "{tool}: {result}");
        let message = result["content"].to_string();
        assert!(message.contains(file), "{tool}: {message}");
        assert!(message.contains("crashed"), "{tool}: {message}");
        assert_eq!(
            message.contains("may already have been changed"),
            tool == "fix",
            "{tool}: {message}"
        );
    }
    assert_eq!(project.read("b.sh"), "echo   \n");
    let prompt = serde_json::json!({ "name": "fix-findings", "arguments": { "paths": "b.sh" } });
    let reply = ask_mcp(&project, "check=b.sh", "prompts/get", &prompt);
    let message = reply["error"]["message"].as_str().unwrap();
    assert!(message.contains("check crashed on b.sh"), "{message}");
    let reply = ask_mcp(&project, "", "prompts/get", &prompt);
    assert!(reply["result"].to_string().contains("no errors"), "{reply}");
    let result = call_through_mcp(&project, "the CSS formatter=b.css", "format", &none);
    let failed = result["structuredContent"]["failed"].to_string();
    assert!(failed.contains("b.css"), "{result}");
    assert_eq!(project.read("b.css"), "a{b:c;}\n");
    assert_ne!(project.read("c.css"), "a{b:c;}\n");
    let result = call_through_mcp(&project, "", "fix", &none);
    assert_eq!(result["isError"], false, "{result}");
    assert_eq!(project.read("b.sh"), "echo\n");
}

#[test]
fn a_crash_in_one_python_config_says_the_errors_of_the_other_once() {
    let project = Project::new(&[
        ("rasp.toml", ""),
        ("bad.py", "x = (\n"),
        ("sub/rasp.toml", "[fmt]\ntab_width = 4\n"),
        ("sub/a.py", "x=1\n"),
        ("sub/b.py", "x=1\n"),
    ]);
    let output = project.rasp(&["fmt", "."], "ruff format=a.py");
    assert_eq!(output.status.code(), Some(2), "{}", text(&output));
    assert_eq!(
        times(&output, "Failed to parse bad.py"),
        1,
        "{}",
        text(&output)
    );
    assert_eq!(project.read("sub/a.py"), "x=1\n");
    assert_eq!(project.read("sub/b.py"), "x = 1\n");
}

#[test]
fn a_crash_while_other_tools_start_leaves_no_temporary_files() {
    let mut files: Vec<(String, &str)> = (0..6)
        .flat_map(|n| {
            [
                (format!("{n}.sh"), "if true;then\necho x\nfi\n"),
                (format!("{n}.css"), "a{b:c;}"),
                (format!("{n}.c"), "int  f( int a ){return a;}\n"),
            ]
        })
        .collect();
    files.push(("z.js".to_owned(), "let  a\n"));
    for _ in 0..8 {
        let project = Project::new(&borrowed(&files));
        let output = project.rasp(&["fmt", "."], "the JavaScript formatter=z.js");
        assert_left_out(&output, "the JavaScript formatter", "z.js");
    }
}

#[test]
fn a_crash_inside_ruff_leaves_the_other_files_checked() {
    let unwinds = std::env::var_os("RASP_CRASH_BINARY").is_none();
    let project = Project::new(&[("a.py", "import os\n"), ("b.py", "import os\nx  = 1\n")]);
    let output = project.rasp(&["lint", "."], "inside ruff=a.py");
    assert_eq!(output.status.code(), Some(2), "{}", text(&output));
    assert!(stdout(&output).contains("b.py"), "{}", text(&output));
    let named = |output: &Output, word: &str| {
        text(output)
            .lines()
            .any(|line| line.contains("a.py") && line.contains(word))
    };
    assert!(
        named(&output, if unwinds { "anic" } else { "ruff crashed on" }),
        "{}",
        text(&output)
    );
    let output = project.rasp(&["fmt", "."], "inside ruff format=a.py");
    assert_eq!(output.status.code(), Some(2), "{}", text(&output));
    assert_eq!(project.read("b.py"), "import os\n\nx = 1\n");
    assert!(
        named(
            &output,
            if unwinds {
                "anic"
            } else {
                "ruff format crashed"
            }
        ),
        "{}",
        text(&output)
    );
}

fn git(project: &Project, arguments: &[&str]) {
    let output = Command::new("git")
        .args(["-c", "user.name=a", "-c", "user.email=a@example.com"])
        .args(arguments)
        .current_dir(project.folder.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", text(&output));
}

#[test]
fn an_mcp_check_of_changed_files_in_a_folder_writes_nothing() {
    let project = Project::new(&[
        ("rasp.toml", ""),
        ("src/a.sh", "echo   \n"),
        ("b.sh", "echo   \n"),
    ]);
    git(&project, &["init", "-q"]);
    let ask = |arguments| check_through_mcp(&project, "", &arguments);
    let result = ask(serde_json::json!({ "changed": true, "paths": ["src"] }));
    assert_eq!(result["files_checked"], 1, "{result}");
    let result = call_through_mcp(
        &project,
        "",
        "check",
        &serde_json::json!({ "changed": true, "paths": ["src"], "fix": true }),
    );
    assert_eq!(result["isError"], true, "{result}");
    assert_eq!(project.read("src/a.sh"), "echo   \n");
}

#[test]
fn mcp_tools_take_changed_files_and_a_folder_together() {
    let project = Project::new(&[
        ("rasp.toml", ""),
        ("src/a.md", concat!("*  rec", "ieve\n")),
        ("b.md", concat!("*  rec", "ieve\n")),
    ]);
    git(&project, &["init", "-q"]);
    let arguments = serde_json::json!({ "changed": true, "paths": ["src"] });
    let result = call_through_mcp(&project, "", "spell", &arguments);
    let report = &result["structuredContent"];
    assert_eq!(report["files_checked"], 1, "{result}");
    assert_eq!(report["errors"], 1, "{result}");
    let result = call_through_mcp(&project, "", "format", &arguments);
    let report = &result["structuredContent"];
    assert_eq!(report["files"], serde_json::json!(["src/a.md"]), "{result}");
}

#[test]
fn doctor_does_not_compare_with_a_base_that_ruff_failed_on() {
    let project = Project::new(&[
        (
            "pyproject.toml",
            "[project]\nname = \"a\"\nversion = \"1.0.0\"\n",
        ),
        ("a.py", "import os\n"),
        ("old.py", "import os\n"),
    ]);
    git(&project, &["init", "-q"]);
    git(&project, &["add", "."]);
    git(&project, &["commit", "-qm", "a"]);
    std::fs::remove_file(project.path("old.py")).unwrap();
    let arguments = ["doctor", "--base", "HEAD"];
    let output = project.rasp(&arguments, "");
    assert_eq!(output.status.code(), Some(0), "{}", text(&output));
    let output = project.rasp(&arguments, "ruff=old.py");
    assert_eq!(output.status.code(), Some(2), "{}", text(&output));
    assert!(
        stderr(&output).contains("ruff failed on HEAD, so there is nothing to compare"),
        "{}",
        text(&output)
    );
}

#[cfg(unix)]
fn many_files() -> Vec<(String, &'static str)> {
    (0..300).map(|n| (format!("a{n}.css"), "a{b:c;}")).collect()
}

fn borrowed<'a>(files: &'a [(String, &'a str)]) -> Vec<(&'a str, &'a str)> {
    files
        .iter()
        .map(|(name, text)| (name.as_str(), *text))
        .collect()
}

#[cfg(unix)]
fn send(child: &std::process::Child, signal: nix::sys::signal::Signal) {
    let pid = nix::unistd::Pid::from_raw(i32::try_from(child.id()).unwrap());
    _ = nix::sys::signal::kill(pid, signal);
}

#[cfg(unix)]
struct Restart {
    child: std::process::Child,
    said: std::io::BufReader<std::process::ChildStderr>,
}

#[cfg(unix)]
impl Restart {
    fn begin(project: &Project) -> Self {
        let mut child = project
            .command(&["fmt", "."])
            .env("RASP_CRASH_ON", "the CSS formatter=a7.css")
            .env("RASP_CRASH_DETAILS", "1")
            .env("RAYON_NUM_THREADS", "16")
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut said = std::io::BufReader::new(child.stderr.take().unwrap());
        _ = std::io::BufRead::read_line(&mut said, &mut String::new()).unwrap();
        Self { child, said }
    }

    fn whole(files: &[(String, &str)]) -> std::time::Duration {
        let project = Project::new(&borrowed(files));
        let restart = Self::begin(&project);
        let begun = std::time::Instant::now();
        assert_eq!(restart.end().code(), Some(2));
        begun.elapsed()
    }

    fn end(mut self) -> std::process::ExitStatus {
        _ = std::io::copy(&mut self.said, &mut std::io::sink()).unwrap();
        self.child.wait().unwrap()
    }
}

#[cfg(unix)]
fn in_scratch(project: &Project) -> Vec<PathBuf> {
    std::fs::read_dir(project.scratch.path())
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .collect()
}

#[cfg(unix)]
#[test]
fn a_restart_puts_no_name_into_the_temporary_folder() {
    let files = many_files();
    for round in 0..10 {
        let project = Project::new(&borrowed(&files));
        let mut restart = Restart::begin(&project);
        while restart.child.try_wait().unwrap().is_none() {
            let seen = in_scratch(&project);
            if !seen.is_empty() {
                send(&restart.child, nix::sys::signal::Signal::SIGKILL);
                _ = restart.end();
                let left = in_scratch(&project);
                panic!("round {round}: saw {seen:?}, and a killed run left {left:?}");
            }
        }
        assert_eq!(restart.end().code(), Some(2), "round {round}");
    }
}

#[cfg(unix)]
#[test]
fn a_run_that_is_killed_at_any_moment_of_a_restart_leaves_nothing_behind() {
    use nix::sys::signal::Signal::{SIGHUP, SIGINT, SIGKILL, SIGQUIT, SIGTERM};
    use std::os::unix::process::ExitStatusExt as _;
    signals::are_heard();
    let files = many_files();
    let mut whole = Restart::whole(&files);
    let mut ended = 0;
    let signals = [
        SIGKILL, SIGTERM, SIGKILL, SIGINT, SIGKILL, SIGHUP, SIGKILL, SIGQUIT,
    ];
    for (round, signal) in (0..60).zip(signals.into_iter().cycle()) {
        let project = Project::new(&borrowed(&files));
        let mut restart = Restart::begin(&project);
        let begun = std::time::Instant::now();
        let moment = whole * round / 60;
        while begun.elapsed() < moment && restart.child.try_wait().unwrap().is_none() {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        if restart.child.try_wait().unwrap().is_none() {
            send(&restart.child, signal);
        } else {
            whole = whole.min(begun.elapsed());
        }
        let status = restart.end();
        assert_eq!(in_scratch(&project), Vec::<PathBuf>::new(), "round {round}");
        assert!(!status.core_dumped(), "round {round}: {status}");
        if status.signal() == Some(signal as i32) {
            ended += 1;
        } else {
            assert_eq!(status.code(), Some(2), "round {round}: {status}");
        }
    }
    assert!(ended >= 20, "only {ended} of 60 signals ended a run");
}

#[cfg(unix)]
#[test]
fn a_long_state_survives_a_restart_with_and_without_a_temporary_folder() {
    let deep = "a".repeat(200);
    let files: Vec<(String, &str)> = (0..700)
        .map(|n| (format!("{deep}/{deep}{n}.css"), "a{b:c;}"))
        .chain([("z.css".to_owned(), "a{b:c;}")])
        .collect();
    for folder in [None, Some("/nonexistent")] {
        let project = Project::new(&borrowed(&files));
        let mut command = project.command(&["fmt", "."]);
        _ = command
            .env("RASP_CRASH_ON", "the CSS formatter=z.css")
            .env("RAYON_NUM_THREADS", "1");
        if let Some(folder) = folder {
            _ = command.env("TMPDIR", folder);
        }
        let output = command.output().unwrap();
        assert_left_out(&output, "the CSS formatter", "z.css");
        assert_eq!(in_scratch(&project), Vec::<PathBuf>::new());
        for (name, _) in &files[..700] {
            assert_ne!(project.read(name), "a{b:c;}");
        }
    }
}

#[cfg(unix)]
#[test]
fn a_tool_that_starts_after_a_restart_inherits_no_descriptor_of_it() {
    let project = Project::new(&[("a.c", "int a;\n"), ("z.sql", LEFT_OUT)]);
    let tools = Project::new(&[]);
    let clang_tidy = script(
        &tools,
        "clang-tidy",
        "echo \"$RASP_CRASH_STATE:\" >> \"$TOOL_LOG\"\n\
         for n in 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25; do\n\
         if test -e /dev/fd/$n; then echo $n >> \"$TOOL_LOG\"; fi\ndone\nexit 77\n",
    );
    let open = |crashes: &str| {
        let log = tools.path(&format!("log{}", crashes.len()));
        let output = project
            .command(&["lint", "."])
            .env("RASP_CRASH_ON", crashes)
            .env("RASP_CLANG_TIDY", &clang_tidy)
            .env("TOOL_LOG", &log)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{}", text(&output));
        let log = std::fs::read_to_string(log).unwrap();
        let (state, open) = log.rsplit_once(':').unwrap();
        let is_restarted = !state.is_empty() && !state.ends_with('\n');
        (is_restarted, open.to_owned())
    };
    let (is_restarted, after_a_restart) = open("sqruff=z.sql");
    assert!(is_restarted);
    assert_eq!(open(""), (false, after_a_restart));
}

#[cfg(unix)]
#[test]
fn a_descriptor_with_the_state_of_another_process_is_not_read() {
    let state = r#"{"crashes":[["the CSS formatter","a.css","no"]],"kept":[]}"#;
    let project = Project::new(&[("a.css", "a{b:c;}"), ("state", state)]);
    let output = Command::new("sh")
        .args(["-c", "exec \"$0\" fmt a.css 9< state"])
        .arg(binary())
        .current_dir(project.folder.path())
        .env("RASP_NO_CACHE", "1")
        .env("RASP_CRASH_STATE", "9")
        .env("RASP_CRASH_RESTARTED", "1")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", text(&output));
    assert_ne!(project.read("a.css"), "a{b:c;}");
}

#[cfg(unix)]
#[test]
fn a_signal_during_a_restart_ends_the_run_and_leaves_nothing_behind() {
    use std::os::unix::process::ExitStatusExt as _;
    signals::are_heard();
    let files = many_files();
    let whole = Restart::whole(&files);
    let mut sent = 0;
    let mut ended = 0;
    for round in 0..40 {
        let project = Project::new(&borrowed(&files));
        let mut restart = Restart::begin(&project);
        std::thread::sleep(whole * round / 80);
        if restart.child.try_wait().unwrap().is_some() {
            continue;
        }
        sent += 1;
        send(&restart.child, nix::sys::signal::Signal::SIGTERM);
        let status = restart.end();
        assert_eq!(in_scratch(&project), Vec::<PathBuf>::new(), "round {round}");
        if status.signal() == Some(15) {
            ended += 1;
        } else {
            assert_eq!(status.code(), Some(2), "round {round}");
            for (name, _) in files.iter().filter(|(name, _)| *name != "a7.css") {
                assert_ne!(project.read(name), "a{b:c;}", "round {round}");
            }
        }
        let whole =
            |name: &str| matches!(project.read(name).as_str(), "a{b:c;}" | "a {\n  b: c;\n}\n");
        assert!(files.iter().all(|(name, _)| whole(name)));
    }
    assert!(sent > 5, "only {sent} signals were sent in time");
    assert!(
        ended * 2 >= sent,
        "only {ended} of {sent} signals ended a run"
    );
}

#[cfg(unix)]
#[test]
fn a_signal_at_the_start_of_a_crash_ends_the_run_soon() {
    use std::os::unix::process::ExitStatusExt as _;
    use std::time::{Duration, Instant};
    signals::are_heard();
    let files = many_files();
    let mut ended = 0;
    for round in 0..12 {
        let project = Project::new(&borrowed(&files));
        let mut child = project
            .command(&["fmt", "."])
            .env("RASP_CRASH_ON", "the CSS formatter=a7.css")
            .env("RASP_CRASH_DETAILS", "1")
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut said = std::io::BufReader::new(child.stderr.take().unwrap());
        let mut line = String::new();
        _ = std::io::BufRead::read_line(&mut said, &mut line).unwrap();
        std::thread::sleep(Duration::from_micros(round * 300));
        let sent = Instant::now();
        send(&child, nix::sys::signal::Signal::SIGTERM);
        _ = std::io::copy(&mut said, &mut std::io::sink()).unwrap();
        let status = child.wait().unwrap();
        let took = sent.elapsed();
        assert!(took < Duration::from_secs(10), "round {round}: {took:?}");
        ended += u32::from(status.signal() == Some(15));
    }
    assert!(ended >= 6, "only {ended} of 12 signals ended a run");
}

#[cfg(unix)]
#[test]
fn a_signal_that_rasp_was_told_to_ignore_stays_ignored_after_a_crash() {
    signals::are_heard();
    let files = many_files();
    let project = Project::new(&borrowed(&files));
    let mut command = Command::new("sh");
    let inherited = project.command(&["fmt", "."]);
    for (name, value) in inherited.get_envs() {
        _ = match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    let mut child = command
        .args(["-c", "trap '' HUP INT; echo; exec \"$0\" fmt ."])
        .arg(binary())
        .current_dir(project.folder.path())
        .env("RASP_CRASH_ON", "the CSS formatter=a7.css")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut out = child.stdout.take().unwrap();
    out.read_exact(&mut [0]).unwrap();
    let rest = std::thread::spawn(move || std::io::copy(&mut out, &mut std::io::sink()));
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        send(&child, nix::sys::signal::Signal::SIGHUP);
        send(&child, nix::sys::signal::Signal::SIGINT);
        std::thread::sleep(std::time::Duration::from_millis(1));
    };
    _ = rest.join().unwrap().unwrap();
    assert_eq!(status.code(), Some(2), "{status}");
    assert_ne!(project.read("a299.css"), "a{b:c;}");
}

#[cfg(unix)]
#[test]
fn a_signal_that_rasp_heeds_ends_a_run_that_is_not_crashing() {
    use nix::sys::signal::Signal;
    use std::os::unix::process::ExitStatusExt as _;
    signals::are_heard();
    let project = Project::new(&[("a.py", "a = 1\n")]);
    for signal in [Signal::SIGHUP, Signal::SIGINT, Signal::SIGTERM] {
        let mut child = project
            .command(&["lint", "--watch", "."])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut said = child.stdout.take().unwrap();
        said.read_exact(&mut [0]).unwrap();
        send(&child, signal);
        let status = child.wait().unwrap();
        assert_eq!(status.signal(), Some(signal as i32), "{status}");
    }
}

#[test]
fn a_crash_inside_a_linter_of_folders_leaves_the_other_folders_checked() {
    let variable = "variable \"x\" {}\n";
    let message = "syntax = \"proto3\";\npackage a.b;\nmessage x {}\n";
    let broken = "package a\n\nfunc f() {\n";
    for (engine, bad, good, text_of_both) in [
        ("tflint", "bad/main.tf", "good/main.tf", variable),
        ("buf lint", "bad/a.proto", "good/b.proto", message),
        ("go vet", "bad/a.go", "good/a.go", broken),
    ] {
        let project = Project::new(&[
            ("bad/buf.yaml", "version: v1\n"),
            ("good/buf.yaml", "version: v1\n"),
            (bad, text_of_both),
            (good, text_of_both),
        ]);
        let output = project.rasp(
            &["lint", "--output-format", "json", "."],
            &format!("{engine}=bad"),
        );
        assert_left_out(&output, engine, "bad");
        let report = json(&output);
        let found = findings(&report);
        let is_found = |file| found.iter().any(|(path, _)| path == file);
        assert!(is_found(good), "{engine}: {found:?}");
        assert!(!is_found(bad), "{engine}: {found:?}");
        assert!(!report["skipped"].to_string().contains(bad), "{report}");
        assert_eq!(report["summary"]["complete"], false, "{report}");
        let is_checked_without_types = engine == "go vet";
        assert_eq!(
            report["filesChecked"],
            usize::from(!is_checked_without_types),
            "{engine}: {report}"
        );
    }
}

#[test]
fn a_pointer_that_is_left_out_is_named_once_when_rasp_starts_again() {
    let pointer = "version https://git-lfs.github.com/spec/v1\noid sha256:a\nsize 1\n";
    let project = Project::new(&[
        ("a.css", pointer),
        ("b.css", "a{b:c;}\n"),
        ("c.css", "a{b:c;}\n"),
    ]);
    for args in [&["init", "-q"][..], &["add", "."]] {
        git(&project, args);
    }
    let output = project.rasp(&["fmt", "--staged"], "the CSS formatter=b.css");
    assert_left_out(&output, "the CSS formatter", "b.css");
    let said = stderr(&output);
    assert_eq!(said.matches("LFS").count(), 1, "{said}");
    assert_eq!(project.read("a.css"), pointer);
    assert_ne!(project.read("c.css"), "a{b:c;}\n");
}

#[test]
fn a_repository_of_another_folder_is_named_once_when_rasp_starts_again() {
    let names = [
        "a.css",
        "b.css",
        "c.css",
        "d.css",
        "e.css",
        "app/a.css",
        "app/b.css",
    ];
    let project = Project::new(&names.map(|name| (name, "a{b:c;}\n")));
    for args in [&["init", "-q"][..], &["add", "."]] {
        git(&project, args);
    }
    let home = tempfile::tempdir().unwrap();
    let elsewhere = home.path().join("dot");
    std::fs::rename(project.path(".git"), &elsewhere).unwrap();
    let output = project
        .command(&["fmt", "--staged"])
        .current_dir(project.path("app"))
        .env("GIT_DIR", &elsewhere)
        .env("GIT_WORK_TREE", ".")
        .env("RASP_CRASH_ON", "the CSS formatter=b.css")
        .output()
        .unwrap();
    assert_left_out(&output, "the CSS formatter", "b.css");
    let said = stderr(&output);
    assert_eq!(said.matches("another folder").count(), 1, "{said}");
    assert_ne!(project.read("app/a.css"), "a{b:c;}\n");
}

#[test]
fn a_crash_while_imports_are_read_names_the_file() {
    let project = Project::new(&[
        (
            "app/a.proto",
            "syntax = \"proto3\";\npackage a;\nimport \"b/b.proto\";\n",
        ),
        ("protos/b/b.proto", "syntax = \"proto3\";\npackage b;\n"),
    ]);
    let output = project.rasp(&["lint", "."], "buf lint=b/b.proto");
    let said = stderr(&output);
    assert_eq!(output.status.code(), Some(2), "{said}");
    assert!(said.contains("b.proto"), "{said}");
}

#[test]
fn a_crash_on_a_file_with_scripts_leaves_the_other_files_checked() {
    let rules = "all:\n\trm $(X) $$FILE\n";
    for bad in ["bad/Makefile", "bad/README.md"] {
        let page = "```\n#!/bin/sh\nrm $FILE\n```\n";
        let text = if bad.ends_with("md") { page } else { rules };
        let project = Project::new(&[(bad, text), ("good/Makefile", rules)]);
        let output = project.rasp(
            &["lint", "--output-format", "json", "."],
            &format!("shellcheck={bad}"),
        );
        assert_left_out(&output, "shellcheck", bad);
        let found = findings(&json(&output));
        assert_eq!(
            found,
            [("good/Makefile".to_owned(), "shellcheck/SC2086".to_owned())],
            "{}",
            self::text(&output)
        );
    }
}

#[test]
fn a_crash_while_messages_are_compared_leaves_the_other_modules_compared() {
    let message = "syntax = \"proto3\";\npackage a.v1;\nmessage X {\n  string b = 1;\n}\n";
    let project = Project::new(&[
        ("rasp.toml", "[lint.protobuf]\nagainst = \"HEAD\"\n"),
        ("bad/buf.yaml", "version: v1\n"),
        ("good/buf.yaml", "version: v1\n"),
        ("bad/a/v1/x.proto", message),
        ("good/a/v1/x.proto", message),
    ]);
    git(&project, &["init", "-q"]);
    git(&project, &["add", "-A"]);
    git(&project, &["commit", "-q", "-m", "a"]);
    for name in ["bad/a/v1/x.proto", "good/a/v1/x.proto"] {
        std::fs::write(project.path(name), message.replace("  string b = 1;\n", "")).unwrap();
    }
    let output = project.rasp(
        &["lint", "--output-format", "json", "."],
        "buf breaking=bad",
    );
    assert_left_out(&output, "buf breaking", "bad");
    let gone = "buf/FIELD_NO_DELETE".to_owned();
    let found = findings(&json(&output));
    let changed: Vec<_> = found.iter().filter(|(_, rule)| *rule == gone).collect();
    assert_eq!(changed.len(), 1, "{found:?}");
    assert_eq!(changed[0].0, "good/a/v1/x.proto", "{found:?}");
}

#[test]
fn locals_removed_before_a_crash_are_counted_once() {
    let locals = "locals {\n  a = local.b\n  b = local.c\n  c = 1\n}\n";
    let fixed = |crashes: &str| {
        let project = Project::new(&[("main.tf", locals), ("z.kt", "val a = 1\n")]);
        let output = project.rasp(&["lint", "--fix", "--output-format", "json", "."], crashes);
        let summary = json(&output)["summary"].clone();
        assert!(!project.read("main.tf").contains(" = "), "{summary}");
        let count = |name: &str| summary[name].as_u64().unwrap();
        (count("filesFixed"), count("fixesApplied"))
    };
    assert_eq!(fixed(""), (1, 3));
    assert_eq!(fixed("ktlint=z.kt"), (1, 3));
}

#[test]
fn a_file_that_a_finished_fixer_skipped_is_still_named_after_a_crash() {
    let project = Project::new(&[
        ("a.py", "import os\n"),
        ("b.sql", "SELECT (((\n"),
        ("c.py", "x = 1\n"),
    ]);
    let arguments = ["lint", "--fix", "--output-format", "json", "."];
    let left_undone = |output: &Output| {
        let failed = json(output)["failed"].clone();
        let failed = failed.as_array().unwrap().iter();
        failed
            .filter(|failure| failure["tool"] == "sqruff")
            .cloned()
            .collect::<serde_json::Value>()
    };
    let output = project.rasp(&arguments, "ruff=a.py");
    assert_left_out(&output, "ruff", "a.py");
    let after_a_crash = left_undone(&output);
    assert!(
        after_a_crash.to_string().contains("b.sql"),
        "{after_a_crash}"
    );
    assert_eq!(after_a_crash, left_undone(&project.rasp(&arguments, "")));
}

#[test]
fn a_crash_in_a_linter_inside_rasp_leaves_the_other_files_checked() {
    let workflow = "on: push\njobs:\n  a:\n    runs-on: nowhere\n    steps:\n      - run: |\n          import os\n        shell: python\n";
    for (engine, bad, good, contents) in [
        ("swiftlint", "bad.swift", "good.swift", "let a = b as! C\n"),
        ("rubocop", "bad.rb", "good.rb", "puts \"a\"\n"),
        (
            "hadolint",
            "bad/Dockerfile",
            "good/Dockerfile",
            "FROM debian\n",
        ),
        (
            "actionlint",
            ".github/workflows/bad.yml",
            ".github/workflows/good.yml",
            workflow,
        ),
    ] {
        let project = Project::new(&[(bad, contents), (good, contents)]);
        let arguments = ["lint", "--output-format", "json", "."];
        let whole = json(&project.rasp(&arguments, ""));
        let output = project.rasp(&arguments, &format!("{engine}={bad}"));
        assert_left_out(&output, engine, bad);
        let report = json(&output);
        let mut expected = findings(&whole);
        assert!(expected.iter().any(|(path, _)| path == bad), "{whole}");
        expected.retain(|(path, _)| path != bad);
        assert!(!expected.is_empty(), "{whole}");
        assert_eq!(findings(&report), expected, "{engine}");
        assert_eq!(report["summary"]["complete"], false, "{engine}");
        assert_eq!(report["filesChecked"], 1, "{engine}: {report}");
        assert!(report["failed"].to_string().contains(bad), "{report}");
    }
}

#[test]
fn a_crash_in_a_linter_inside_rasp_keeps_the_fixes_of_the_other_files() {
    for (engine, extension, before, after) in [
        ("swiftlint", "swift", "let a = 1;\n", "let a = 1\n"),
        (
            "rubocop",
            "rb",
            "# frozen_string_literal: true\n\nputs \"a\"\n",
            "# frozen_string_literal: true\n\nputs 'a'\n",
        ),
    ] {
        let names: Vec<String> = (0..20).map(|n| format!("f{n:02}.{extension}")).collect();
        let last = format!("z.{extension}");
        let mut files: Vec<(&str, &str)> =
            names.iter().map(|name| (name.as_str(), before)).collect();
        files.push((&last, before));
        let project = Project::new(&files);
        let output = project.rasp(&["lint", "--fix", "."], &format!("{engine}={last}"));
        assert_left_out(&output, engine, &last);
        for name in &names {
            assert_eq!(project.read(name), after, "{name}");
        }
        assert_eq!(project.read(&last), before);
    }
}

#[test]
fn a_crash_in_a_file_that_cannot_be_left_out_names_it_and_changes_nothing() {
    for (engine, file, contents, source, before) in [
        (
            "swiftlint",
            ".swiftlint.yml",
            "disabled_rules: []\n",
            "a.swift",
            "let a = 1;\n",
        ),
        (
            "hadolint",
            ".hadolint.yaml",
            "ignored: []\n",
            "Dockerfile",
            "FROM  debian\n",
        ),
    ] {
        let project = Project::new(&[(file, contents), (source, before)]);
        let output = project.rasp(&["lint", "."], &format!("{engine}={file}"));
        assert_left_out(&output, engine, file);
        assert_eq!(project.read(source), before);
    }
}

#[test]
fn no_rust_file_is_formatted_when_the_modules_to_leave_alone_are_unknown() {
    let sources = [
        ("src/lib.rs", "mod  odd;\n"),
        ("src/odd.rs", "#[rustfmt::skip]\nmod  c;\n"),
        ("src/c.rs", "fn  c( ) {}\n"),
    ];
    let mut files = vec![
        (
            "Cargo.toml",
            "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        ("a.js", "debugger\n"),
    ];
    files.extend(sources);
    let project = Project::new(&files);
    for arguments in [&["fmt", "--check", "."][..], &["fmt", "."]] {
        let output = project.rasp(arguments, "rustfmt modules=src/odd.rs");
        assert_left_out(&output, "rustfmt modules", "src/odd.rs");
        for (path, contents) in sources {
            assert!(times(&output, path) > 0, "{path}: {}", text(&output));
            assert_eq!(project.read(path), contents);
        }
    }
    assert_eq!(project.read("a.js"), "debugger;\n");
    let output = project.rasp(&["fmt", "."], "rustfmt=src/odd.rs");
    assert_left_out(&output, "rustfmt", "src/odd.rs");
    assert_eq!(project.read("src/lib.rs"), "mod odd;\n");
    assert_eq!(project.read("src/c.rs"), "fn  c( ) {}\n");
}

#[test]
fn a_crash_in_a_formatter_inside_rasp_leaves_the_other_files_formatted() {
    for (engine, bad, good, before, after) in [
        ("rustfmt", "bad.rs", "good.rs", "fn a( ){}\n", "fn a() {}\n"),
        (
            "rubocop",
            "bad.rb",
            "good.rb",
            "def a( b )\n    b\nend\n",
            "def a(b)\n  b\nend\n",
        ),
        (
            "swift-format",
            "bad.swift",
            "good.swift",
            "let  a=1\n",
            "let a = 1\n",
        ),
        (
            "shfmt",
            "bad.sh",
            "good.sh",
            "a() {\necho   1\n}\n",
            "a() {\n\techo 1\n}\n",
        ),
    ] {
        let project = Project::new(&[(bad, before), (good, before)]);
        let output = project.rasp(&["fmt", "--check", "."], &format!("{engine}={bad}"));
        assert_left_out(&output, engine, bad);
        let output = project.rasp(&["fmt", "."], &format!("{engine}={bad}"));
        assert_left_out(&output, engine, bad);
        assert_eq!(project.read(bad), before);
        assert_eq!(project.read(good), after);
    }
}

#[test]
fn a_crash_inside_clang_format_leaves_the_other_files_formatted() {
    let project = Project::new(&[("bad.c", "int  a;\n"), ("good.c", "int  a;\n")]);
    let output = project.rasp(&["fmt", "."], "inside clang-format=bad.c");
    assert_left_out(&output, "clang-format", "bad.c");
    assert_eq!(project.read("bad.c"), "int  a;\n");
    assert_eq!(project.read("good.c"), "int a;\n");
}

#[cfg(unix)]
#[test]
fn a_file_that_has_two_names_is_left_out_once() {
    let project = Project::new(&[("real/a.css", "a{b:c;}"), ("b.css", "a{b:c;}")]);
    std::os::unix::fs::symlink(project.path("real"), project.path("link")).unwrap();
    let output = project.rasp(
        &["fmt", "real/a.css", "link/a.css", "b.css"],
        "the CSS formatter=a.css",
    );
    assert_left_out(&output, "the CSS formatter", "a.css");
    assert_ne!(project.read("b.css"), "a{b:c;}");
}

#[test]
fn many_crashes_of_many_engines_end_soon() {
    let engines = [
        ("css", "the CSS formatter"),
        ("json", "the JSON formatter"),
        ("yaml", "the YAML formatter"),
        ("toml", "the TOML formatter"),
        ("md", "the Markdown formatter"),
    ];
    let mut files: Vec<(String, &str)> = engines
        .iter()
        .flat_map(|(kind, _)| (0..9).map(move |n| (format!("f{n}.{kind}"), "")))
        .collect();
    files.push(("a.js".to_owned(), "a\n"));
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (name.as_str(), *text))
        .collect();
    let project = Project::new(&files);
    let crashes: Vec<String> = engines
        .iter()
        .map(|(kind, engine)| format!("{engine}=.{kind}"))
        .collect();
    let output = project.rasp(&["fmt", "."], &crashes.join(","));
    assert_eq!(output.status.code(), Some(2), "{}", text(&output));
    assert_eq!(project.read("a.js"), "a;\n");
    assert!(times(&output, "so it was stopped") > 0, "{}", text(&output));
}

#[cfg(unix)]
#[test]
fn a_run_that_cannot_write_to_its_temporary_folder_still_goes_on() {
    let project = Project::new(&[("a.css", "a{b:c;}"), ("b.css", "a{b:c;}")]);
    let output = project
        .command(&["fmt", "."])
        .env("RASP_CRASH_ON", "the CSS formatter=a.css")
        .env("TMPDIR", "/nonexistent")
        .output()
        .unwrap();
    assert_left_out(&output, "the CSS formatter", "a.css");
    assert_ne!(project.read("b.css"), "a{b:c;}");
}

#[cfg(unix)]
fn script(project: &Project, name: &str, text: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let path = project.path(name);
    std::fs::write(&path, format!("#!/bin/sh\n{text}")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[cfg(unix)]
#[test]
fn a_tool_that_runs_during_a_crash_is_ended_and_leaves_nothing_behind() {
    let slow = "SELECT a  from b\n".repeat(400);
    for flags in [&["lint", "."][..], &["lint", "--online", "."][..]] {
        let overtaken = (0..10).any(|_| {
            let project = Project::new(&[
                ("Cargo.toml", "[package]\nname = \"a\"\n"),
                ("src/lib.rs", "\n"),
                ("a.sql", &slow),
                ("b.sql", &slow),
                ("c.sql", &slow),
                ("d.sql", &slow),
                ("z.sql", "SELECT a from b\n"),
            ]);
            let tools = Project::new(&[("log", ""), ("log.helpers", "")]);
            let log = tools.path("log");
            let cargo = script(
                &tools,
                "cargo",
                "case $1 in\n\
                 metadata) printf '{\"packages\":[{\"id\":\"a\",\"name\":\"a\",\
                 \"manifest_path\":\"%s/Cargo.toml\",\"dependencies\":[],\"targets\":\
                 [{\"kind\":[\"lib\"],\"name\":\"a\",\"src_path\":\"%s/src/lib.rs\"}]}],\
                 \"workspace_members\":[\"a\"],\"workspace_root\":\"%s\",\
                 \"target_directory\":\"%s/target\"}' \"$PWD\" \"$PWD\" \"$PWD\" \"$PWD\" ;;\n\
                 clippy)\n\
                 if test -s \"$TOOL_LOG\"; then wait=0; else wait=8; fi\n\
                 echo $$ >> \"$TOOL_LOG\"; echo > Cargo.lock\n\
                 sleep $wait & echo $! >> \"$TOOL_LOG.helpers\"; wait ;;\n\
                 esac\n",
            );
            let output = project
                .command(flags)
                .env("RASP_CRASH_ON", "sqruff=z.sql")
                .env("RASP_LINT_JOBS", "2")
                .env("RAYON_NUM_THREADS", "1")
                .env("RASP_CARGO", cargo)
                .env("TOOL_LOG", &log)
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(2), "{}", text(&output));
            assert!(!project.path("Cargo.lock").exists(), "{}", text(&output));
            let started = std::fs::read_to_string(log).unwrap();
            let helpers = std::fs::read_to_string(tools.path("log.helpers")).unwrap_or_default();
            for id in started.lines().chain(helpers.lines()) {
                let state = Command::new("ps")
                    .args(["-o", "stat=", "-p", id])
                    .output()
                    .unwrap();
                let state = stdout(&state);
                assert!(
                    matches!(state.trim().chars().next(), None | Some('Z')),
                    "{id} still runs: {state}"
                );
            }
            started.lines().count() == 2 && helpers.lines().count() == 2
        });
        assert!(overtaken, "no crash came while cargo ran: {flags:?}");
    }
}

#[cfg(unix)]
#[test]
fn a_signal_ends_the_helper_of_a_tool_and_leaves_nothing_behind() {
    use std::os::unix::process::ExitStatusExt as _;

    signals::are_heard();
    let project = Project::new(&[("a.c", "int a;\n")]);
    let tools = Project::new(&[]);
    let helper = tools.path("helper");
    let clang_tidy = script(
        &tools,
        "clang-tidy",
        "sleep 60 &\necho $! > \"$TOOL_LOG.new\"; mv \"$TOOL_LOG.new\" \"$TOOL_LOG\"\n",
    );
    let mut child = project
        .command(&["lint", "."])
        .env("RASP_CLANG_TIDY", clang_tidy)
        .env("TOOL_LOG", &helper)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    while !helper.exists() {
        assert!(child.try_wait().unwrap().is_none(), "no helper started");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    send(&child, nix::sys::signal::Signal::SIGTERM);
    assert_eq!(child.wait().unwrap().signal(), Some(15));
    let id = std::fs::read_to_string(&helper).unwrap();
    let state = Command::new("ps")
        .args(["-o", "stat=", "-p", id.trim()])
        .output()
        .unwrap();
    let state = stdout(&state);
    assert!(
        matches!(state.trim().chars().next(), None | Some('Z')),
        "{id} still runs: {state}"
    );
    let left = std::fs::read_dir(project.scratch.path()).unwrap().count();
    assert_eq!(left, 0);
}

#[test]
fn files_of_a_stopped_engine_are_not_counted_as_checked() {
    let files: Vec<(String, &str)> = (0..30).map(|n| (format!("{n}.py"), "x = 1\n")).collect();
    let project = Project::new(&borrowed(&files));
    std::fs::write(project.path("a.sh"), "#!/bin/sh\necho\n").unwrap();
    let output = project.rasp(&["lint", "--output-format", "json", "."], "ruff=.py");
    assert_eq!(output.status.code(), Some(2), "{}", text(&output));
    assert_eq!(json(&output)["filesChecked"], 1, "{}", text(&output));
}

#[test]
fn crashed_files_are_not_counted_as_checked_without_python_and_javascript() {
    let project = Project::new(&[
        ("a.sql", "SELECT a FROM b\n"),
        ("b.sql", "SELECT a FROM b\n"),
        ("c.sql", "SELECT a FROM b\n"),
    ]);
    for (crashes, checked) in [("", 3), ("sqruff=b.sql", 2), ("sqruff=.sql", 0)] {
        let output = project.rasp(&["lint", "--output-format", "json", "."], crashes);
        assert_eq!(json(&output)["filesChecked"], checked, "{}", text(&output));
    }
}

#[test]
fn a_name_behind_a_file_that_was_left_out_is_not_called_missing() {
    let project = Project::new(&[
        (
            ".oxlintrc.json",
            r#"{"plugins":["import"],"rules":{"import/named":"error","import/namespace":"error","import/export":"error"}}"#,
        ),
        ("more.js", "export const m = 1;\n"),
        ("lib.js", "export * from \"./more.js\";\n"),
        ("outer.js", "export * from \"./lib.js\";\n"),
        (
            "use.js",
            "import { m } from \"./outer.js\";\nimport * as all from \"./lib.js\";\nconsole.log(m, all.m);\n",
        ),
        (
            "wrong.js",
            "import { none } from \"./sound.js\";\nconsole.log(none);\n",
        ),
        (
            "sound.js",
            "export * from \"a-package\";\nexport const s = 1;\n",
        ),
    ]);
    let found = |crashes: &str| {
        let output = project.rasp(&["lint", "--output-format", "json", "."], crashes);
        findings(&json(&output))
    };
    let wrong = vec![("wrong.js".to_owned(), "oxlint/import/named".to_owned())];
    assert_eq!(found(""), wrong);
    assert_eq!(found("oxlint=more.js"), wrong);
}

#[test]
fn a_named_file_that_crashed_is_not_said_to_be_left_out_by_settings() {
    let project = Project::new(&[("a.py", "import os\n"), ("z.py", "import os\n")]);
    let arguments = ["lint", "--output-format", "json", "z.py", "a.py"];
    let output = project.rasp(&arguments, "ruff=z.py");
    assert_left_out(&output, "ruff", "z.py");
    let report = json(&output);
    assert_eq!(report["skipped"], serde_json::json!([]), "{report}");
    assert_eq!(report["filesChecked"], 1, "{report}");
}

#[test]
fn a_crash_while_ruff_starts_on_other_files_never_ends_the_run() {
    let messy = "x = {  1:2 }\n";
    let project = Project::new(&[
        ("a.py", messy),
        ("b.py", messy),
        ("c.py", messy),
        ("d.py", messy),
    ]);
    for _ in 0..40 {
        let output = project.rasp(&["fmt", "--check", "."], "ruff format=a.py");
        assert_eq!(output.status.code(), Some(2), "{}", text(&output));
        assert_eq!(times(&output, "ruff format crashed"), 1);
        assert_eq!(times(&output, "--> d.py"), 1, "{}", text(&output));
    }
}

#[test]
fn a_silent_run_names_the_file_that_crashed() {
    let project = Project::new(&[("a.rs", "fn  a() {}\n"), ("b.rs", "fn  b() {}\n")]);
    let output = project.rasp(&["fmt", "-s", "."], "rustfmt=a.rs");
    assert_left_out(&output, "rustfmt", "a.rs");
    assert_eq!(project.read("b.rs"), "fn b() {}\n");
}

#[test]
fn a_file_is_not_written_through_another_name_when_one_name_crashed() {
    for (one, other, text, engine) in [
        ("a.sql", "b.sql", "SELECT a  from b\n", "sqruff fix"),
        ("a.php", "b.php", "<?php\nif($a){echo 1;}\n", "mago format"),
        ("a.css", "b.css", "a{b:c;}", "the CSS formatter"),
    ] {
        let project = Project::new(&[(one, text)]);
        std::fs::hard_link(project.path(one), project.path(other)).unwrap();
        let output = project.rasp(&["fmt", "."], &format!("{engine}={one}"));
        assert_left_out(&output, engine, one);
        assert_eq!(project.read(one), text, "{}", self::text(&output));
        assert!(
            self::text(&output).contains("it is the same file as"),
            "{}",
            self::text(&output)
        );
    }
}

#[test]
fn a_fix_refused_for_another_name_counts_its_file_once() {
    let project = Project::new(&[("a.py", "import os\n"), ("c.py", "import os\n")]);
    std::fs::hard_link(project.path("a.py"), project.path("b.py")).unwrap();
    let arguments = ["lint", "--fix", "--output-format", "json", "."];
    let output = project.rasp(&arguments, "ruff=a.py");
    assert_left_out(&output, "ruff", "a.py");
    assert_eq!(json(&output)["filesChecked"], 2, "{}", text(&output));
    assert_eq!(project.read("b.py"), "import os\n");
}

#[test]
fn a_crash_in_the_dart_rules_leaves_the_other_files_checked_and_fixed() {
    let before = "var a = \"b\";\n";
    let options = "linter:\n  rules:\n    - prefer_single_quotes\n";
    let project = Project::new(&[
        ("analysis_options.yaml", options),
        ("bad.dart", before),
        ("good.dart", before),
    ]);
    let run = |arguments: &[&str]| {
        project
            .command(arguments)
            .env("RASP_CRASH_ON", "the Dart rules=bad.dart")
            .env("PATH", "")
            .env_remove("RASP_DART")
            .stdin(Stdio::null())
            .output()
            .unwrap()
    };
    let output = run(&["lint", "--output-format", "json", "."]);
    assert_left_out(&output, "the Dart rules", "bad.dart");
    let quotes = (
        "good.dart".to_owned(),
        "dart/prefer_single_quotes".to_owned(),
    );
    assert_eq!(findings(&json(&output)), [quotes]);
    let output = run(&["lint", "--fix", "."]);
    assert_left_out(&output, "the Dart rules", "bad.dart");
    assert_eq!(project.read("bad.dart"), before);
    assert_eq!(project.read("good.dart"), "var a = 'b';\n");
}
