#[cfg(unix)]
use std::io::{BufRead as _, BufReader};
use std::io::{Read as _, Write as _};
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

const CRASHES_SQRUFF: &str = "-- sqlfluff:render_variant_limit:6
-- sqlfluff:rules:capitalisation.keywords:capitalisation_polr
select
    {% if True %}
        a as foo
    {% else %}
        b as foo
    {% endif %}
from example_table
{% if False %}
where col_oer
select
    {% if True %}
       ne between 1 and 2
{% elif True %}
where col_one between 2 and 3
{% else %}
where col_one between 3 and 4
{% endif %}
";

const ISSUES: &str = "https://github.com/pulkitxm/rasp/issues";

fn binary() -> PathBuf {
    std::env::var_os("RASP_CRASH_BINARY")
        .map_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_rasp")), PathBuf::from)
}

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
        self.assert_left_no_files(&output);
        output
    }

    fn assert_left_no_files(&self, output: &Output) {
        let left: Vec<PathBuf> = std::fs::read_dir(self.scratch.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                let is_empty =
                    || std::fs::read_dir(path).is_ok_and(|mut inside| inside.next().is_none());
                !(cfg!(windows) && is_empty())
            })
            .collect();
        assert_eq!(left, Vec::<PathBuf>::new(), "{}", text(output));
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
        ("bad.sql", "SELECT b  from c\n"),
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
    assert_eq!(project.read("bad.sql"), "SELECT b  from c\n");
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
fn a_wrong_setting_of_sqruff_is_refused_and_stops_only_its_own_files() {
    let project = Project::new(&[
        ("old/.sqruff", "[sqruff:indentation]\nindent_unit = tabs\n"),
        ("old/a.sql", "SELECT a  from b\n"),
        (
            "own.sql",
            "-- sqlfluff:layout:type:comma:line_position:x\nSELECT a  from b\n",
        ),
        ("good.sql", "SELECT a  from b\n"),
    ]);
    let output = project.rasp(&["lint", "--fix", "--output-format", "json", "."], "");
    assert_eq!(times(&output, "crashed"), 0, "{}", text(&output));
    assert_eq!(output.status.code(), Some(2), "{}", text(&output));
    let failed = json(&output)["failed"].to_string();
    assert!(
        failed.contains("own.sql")
            && failed.contains("`layout:type:comma:line_position` cannot be `x`"),
        "{failed}"
    );
    assert!(
        failed.contains("old/a.sql")
            && failed.contains("`indentation:indent_unit` cannot be `tabs`"),
        "{failed}"
    );
    assert_eq!(project.read("good.sql"), "SELECT a FROM b\n");
    assert_eq!(project.read("old/a.sql"), "SELECT a  from b\n");
    let whole = Project::new(&[
        (".sqruff", "[sqruff]\nmax_line_length = wide\n"),
        ("a.sql", "SELECT a FROM b\n"),
    ]);
    let output = whole.rasp(&["lint", "."], "");
    assert_eq!(output.status.code(), Some(2), "{}", text(&output));
    let output = project.rasp(&["fmt", "."], "");
    assert_eq!(output.status.code(), Some(2), "{}", text(&output));
    assert_eq!(times(&output, "crashed"), 0, "{}", text(&output));
    assert_eq!(times(&output, "cannot be `"), 2, "{}", text(&output));
}

#[test]
fn sarif_and_a_report_file_say_that_a_file_was_left_out() {
    let project = Project::new(&[
        ("bad.sql", "SELECT b  from c\n"),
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
fn a_setting_that_would_crash_sqruff_is_refused_by_name() {
    let project = Project::new(&[
        ("bad.sql", CRASHES_SQRUFF),
        ("good.sql", "SELECT a  from b\n"),
    ]);
    let output = project.rasp(&["lint", "--output-format", "json", "."], "");
    assert_eq!(times(&output, "crashed"), 0, "{}", text(&output));
    let report = json(&output);
    let failed = report["failed"].to_string();
    assert!(
        failed.contains("bad.sql") && failed.contains("names no option of capitalisation.keywords"),
        "{failed}"
    );
    assert!(findings(&report).iter().any(|(path, _)| path == "good.sql"));
    assert_eq!(report["summary"]["complete"], false);
    let output = project.rasp(&["lint", "bad.sql"], "");
    assert_eq!(output.status.code(), Some(2), "{}", text(&output));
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
        ("teh.md", "teh receive\n"),
        ("crash.md", "teh recieve\n"),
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
    let names: Vec<String> = (0..30).map(|n| format!("f{n:02}")).collect();
    let python: Vec<String> = names.iter().map(|name| format!("{name}.py")).collect();
    let words: Vec<String> = names.iter().map(|name| format!("{name}.md")).collect();
    let mut files: Vec<(&str, &str)> = Vec::new();
    files.extend(python.iter().map(|name| (name.as_str(), "import os\n")));
    files.extend(words.iter().map(|name| (name.as_str(), "recieve\n")));
    files.push(("z.py", "import os\n"));
    files.push(("z.md", "recieve\n"));
    let project = Project::new(&files);
    let output = project.rasp(&["lint", "--fix", "z.py", "f00.py", "f01.py"], "ruff=z.py");
    assert_left_out(&output, "ruff", "z.py");
    let output = project.rasp(&["spell", "--fix", "--format", "json"], "spell=z.md");
    assert_left_out(&output, "spell", "z.md");
    assert_eq!(json(&output)["summary"]["fixesApplied"], 30);
    assert_eq!(project.read("f07.md"), "receive\n");
    assert_eq!(project.read("z.md"), "recieve\n");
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
        r#"{"crashes":[{"engine":"the CSS formatter","path":"a.css","reason":"no"}],"suspects":[],"rounds":0,"kept":[]}"#,
    )
    .unwrap();
    let output = project
        .command(&["fmt", "a.css"])
        .env("RASP_CRASH_STATE", &folder)
        .env("RASP_CRASH_RESTARTED", "1")
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        if cfg!(unix) { Some(0) } else { Some(2) },
        "{}",
        text(&output)
    );
    assert_eq!(state.exists(), cfg!(unix));
    assert_eq!(folder.exists(), cfg!(unix));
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
        .join(std::ffi::OsStr::from_bytes(b"caf\xe9.css"));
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
                (format!("{name}.txt"), "recieve\n"),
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

fn check_through_mcp(
    project: &Project,
    crashes: &str,
    arguments: &serde_json::Value,
) -> serde_json::Value {
    let check = call_through_mcp(project, crashes, "check", arguments);
    assert_eq!(check["isError"], false, "{check}");
    check["structuredContent"].clone()
}

fn call_through_mcp(
    project: &Project,
    crashes: &str,
    tool: &str,
    arguments: &serde_json::Value,
) -> serde_json::Value {
    let request = |id: u8, method: &str, params: serde_json::Value| {
        serde_json::json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
            .to_string()
            + "\n"
    };
    let input = [
        request(
            1,
            "tools/call",
            serde_json::json!({ "name": tool, "arguments": arguments }),
        ),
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
    reply["result"].clone()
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
fn a_crash_in_a_fix_does_not_end_the_mcp_server() {
    let project = Project::new(&[
        ("rasp.toml", ""),
        ("a.sh", "echo   \n"),
        ("b.sh", "echo   \n"),
    ]);
    let paths = serde_json::json!({ "paths": ["b.sh"] });
    let result = call_through_mcp(&project, "check=b.sh", "fix", &paths);
    assert_eq!(result["isError"], true, "{result}");
    let message = result["content"].to_string();
    assert!(message.contains("b.sh"), "{message}");
    assert_eq!(project.read("b.sh"), "echo   \n");
    let result = call_through_mcp(&project, "", "fix", &serde_json::json!({}));
    assert_eq!(result["isError"], false, "{result}");
    assert_eq!(project.read("a.sh"), "echo\n");
    assert_eq!(project.read("b.sh"), "echo\n");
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
    let result = check_through_mcp(
        &project,
        "",
        &serde_json::json!({ "changed": true, "paths": ["src"], "fix": true }),
    );
    assert_eq!(result["files_checked"], 1, "{result}");
    assert_eq!(project.read("src/a.sh"), "echo   \n");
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
#[test]
fn a_signal_during_a_restart_ends_the_run() {
    use std::os::unix::process::ExitStatusExt as _;
    let files: Vec<(String, &str)> = (0..300).map(|n| (format!("a{n}.css"), "a{b:c;}")).collect();
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (name.as_str(), *text))
        .collect();
    let mut sent = 0;
    let mut ended = 0;
    for round in 0..40 {
        let project = Project::new(&files);
        let mut child = project
            .command(&["fmt", "."])
            .env("RASP_CRASH_ON", "the CSS formatter=a7.css")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let restarts = || {
            std::fs::read_dir(project.scratch.path())
                .unwrap()
                .flatten()
                .any(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .starts_with("rasp-crash-")
                })
        };
        while !restarts() && child.try_wait().unwrap().is_none() {
            std::thread::yield_now();
        }
        std::thread::sleep(std::time::Duration::from_micros(round * 40));
        if child.try_wait().unwrap().is_some() {
            continue;
        }
        sent += 1;
        let pid = nix::unistd::Pid::from_raw(i32::try_from(child.id()).unwrap());
        nix::sys::signal::kill(pid, nix::sys::signal::Signal::SIGTERM).unwrap();
        let status = child.wait().unwrap();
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
    assert!(sent > 20, "only {sent} signals were sent in time");
    assert!(
        ended * 10 >= sent * 8,
        "only {ended} of {sent} signals ended a run"
    );
}

#[cfg(unix)]
#[test]
fn a_signal_at_the_moment_of_a_crash_does_not_make_rasp_wait() {
    let files: Vec<(String, &str)> = (0..300).map(|n| (format!("a{n}.css"), "a{b:c;}")).collect();
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (name.as_str(), *text))
        .collect();
    for round in 0..20 {
        let project = Project::new(&files);
        let mut child = project
            .command(&["fmt", "."])
            .env("RASP_CRASH_ON", "the CSS formatter=a7.css")
            .env("RASP_CRASH_DETAILS", "1")
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut told = BufReader::new(child.stderr.take().unwrap());
        _ = told.read_line(&mut String::new()).unwrap();
        std::thread::sleep(std::time::Duration::from_micros(round * 200));
        let sent = std::time::Instant::now();
        let pid = nix::unistd::Pid::from_raw(i32::try_from(child.id()).unwrap());
        nix::sys::signal::kill(pid, nix::sys::signal::Signal::SIGTERM).unwrap();
        drop(std::io::read_to_string(told));
        _ = child.wait().unwrap();
        assert!(sent.elapsed().as_secs() < 15, "round {round}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_signal_that_rasp_was_told_to_ignore_stays_ignored_after_a_crash() {
    let files: Vec<(String, &str)> = (0..300).map(|n| (format!("a{n}.css"), "a{b:c;}")).collect();
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (name.as_str(), *text))
        .collect();
    let project = Project::new(&files);
    let program = binary();
    let mut command = Command::new("sh");
    let inherited = project.command(&["fmt", "."]);
    for (name, value) in inherited.get_envs() {
        _ = match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    let mut child = command
        .args(["-c", "trap '' HUP INT; exec \"$0\" fmt ."])
        .arg(&program)
        .current_dir(project.folder.path())
        .env("RASP_CRASH_ON", "the CSS formatter=a7.css")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let pid = nix::unistd::Pid::from_raw(i32::try_from(child.id()).unwrap());
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        let command = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
        if command.starts_with(program.as_os_str().as_encoded_bytes()) {
            _ = nix::sys::signal::kill(pid, nix::sys::signal::Signal::SIGHUP);
            _ = nix::sys::signal::kill(pid, nix::sys::signal::Signal::SIGINT);
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    };
    assert_eq!(status.code(), Some(2), "{status}");
    assert_ne!(project.read("a299.css"), "a{b:c;}");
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

fn stopped(project: &Project, arguments: &[&str], crashes: &str, how: &str) -> Output {
    let output = project
        .command(arguments)
        .env("RASP_CRASH_ON", crashes)
        .env("RASP_CRASH_HOW", how)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    project.assert_left_no_files(&output);
    output
}

#[cfg(unix)]
#[test]
fn a_file_that_overflows_the_stack_or_aborts_is_left_out_alone() {
    let names: Vec<String> = (0..40).map(|n| format!("n{n}")).collect();
    let mut files: Vec<(String, &str)> = Vec::new();
    for name in &names {
        files.push((format!("{name}.css"), "a{b:c;}"));
        files.push((format!("{name}.py"), "import os\n"));
        files.push((format!("{name}.js"), "debugger\n"));
    }
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (name.as_str(), *text))
        .collect();
    for how in ["overflow", "abort"] {
        for (arguments, engine, file) in [
            (&["fmt", "."][..], "the CSS formatter", "n7.css"),
            (&["lint", "--output-format", "json", "."], "ruff", "n7.py"),
            (&["lint", "--output-format", "json", "."], "oxlint", "n7.js"),
            (&["spell", "."], "spell", "n7.css"),
        ] {
            let project = Project::new(&files);
            let output = stopped(&project, arguments, &format!("{engine}={file}"), how);
            assert_left_out(&output, engine, file);
            let told = [&output.stdout, &output.stderr].map(|stream| {
                String::from_utf8_lossy(stream)
                    .matches("it ran out of stack")
                    .count()
            });
            assert!(
                matches!(told, [0 | 1, 1] | [1, 0]),
                "{told:?} {}",
                text(&output)
            );
            if arguments[0] == "lint" {
                assert_eq!(findings(&json(&output)).len(), 79, "{}", text(&output));
            }
            if arguments[0] == "fmt" {
                assert_eq!(project.read(file), "a{b:c;}");
                assert_ne!(project.read("n8.css"), "a{b:c;}");
            }
        }
    }
}

#[cfg(unix)]
#[test]
fn files_that_overflow_the_stack_at_the_same_time_are_all_named() {
    let names = ["n0.md", "n1.md", "n2.md", "n3.md"];
    let mut files = names.map(|name| (name, "teh a\n")).to_vec();
    files.push(("good.md", "teh a\n"));
    let on = names.map(|name| format!("spell={name}")).join(",");
    for _ in 0..5 {
        let output = stopped(&Project::new(&files), &["spell", "."], &on, "overflow");
        for name in names {
            assert_left_out(&output, "spell", name);
        }
        assert!(text(&output).contains("good.md"), "{}", text(&output));
    }
}

#[cfg(unix)]
#[test]
fn a_config_that_can_only_be_read_once_is_not_lost() {
    let project = Project::new(&[("out.txt", "a  \n"), ("in.txt", "a  \n")]);
    let mut child = project
        .command(&["check", "--fix", "--config", "/dev/stdin", "."])
        .env("RASP_CRASH_ON", "check=in.txt")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"[files]\nexclude = [\"out.txt\"]\n")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_left_out(&output, "check", "in.txt");
    assert!(
        text(&output).contains("can only be read once"),
        "{}",
        text(&output)
    );
    assert_eq!(project.read("out.txt"), "a  \n");
}

fn assert_stops_what_does_not_end(cases: [(&[&str], &str, &str); 2]) {
    let project = Project::new(&[
        ("rasp.toml", "[limits]\ntimeout = 5\n"),
        ("a.css", "a{b:c;}"),
        ("b.css", "a{b:c;}"),
        ("a.py", "import os\n"),
        ("b.py", "import os\n"),
        ("a.sql", "SELECT a  FROM b\n"),
        ("b.sql", "SELECT a  FROM b\n"),
    ]);
    for (arguments, engine, file) in cases {
        let before = project.read(file);
        let output = stopped(&project, arguments, &format!("{engine}={file}"), "loop");
        assert_left_out(&output, engine, file);
        assert!(
            text(&output).contains("it was not done after 5s"),
            "{}",
            text(&output)
        );
        assert_eq!(project.read(file), before);
    }
}

#[test]
fn a_file_that_a_formatter_does_not_finish_is_left_out() {
    assert_stops_what_does_not_end([
        (&["fmt", "a.sql", "b.sql"], "sqruff fix", "a.sql"),
        (&["fmt", "a.css", "b.css"], "the CSS formatter", "a.css"),
    ]);
}

#[test]
fn a_file_that_a_linter_does_not_finish_is_left_out() {
    assert_stops_what_does_not_end([
        (&["lint", "."], "sqruff", "a.sql"),
        (&["lint", "."], "ruff", "a.py"),
    ]);
}

#[cfg(unix)]
#[test]
fn many_files_that_abort_do_not_keep_the_others_from_their_turn() {
    let names: Vec<String> = (0..60).map(|n| format!("n{n}.css")).collect();
    let files: Vec<(&str, &str)> = names
        .iter()
        .map(|name| (name.as_str(), "a{b:c;}"))
        .collect();
    let bad: Vec<String> = (0..9).map(|n| format!("n{}.css", n * 7)).collect();
    let crashes: Vec<String> = bad
        .iter()
        .map(|file| format!("the CSS formatter=/{file}"))
        .collect();
    for _ in 0..2 {
        let project = Project::new(&files);
        let output = stopped(&project, &["fmt", "."], &crashes.join(","), "abort");
        assert_eq!(output.status.code(), Some(2), "{}", text(&output));
        for name in &names {
            let left = project.read(name) == "a{b:c;}";
            assert_eq!(left, bad.contains(name), "{name}: {}", text(&output));
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_run_with_little_memory_still_lints_scripts() {
    let project = Project::new(&[("a.js", "debugger\n")]);
    let inner = project.command(&[]);
    for limit in ["1000000", "1200000", "1500000"] {
        let output = Command::new("sh")
            .args(["-c", "ulimit -v $1 && exec \"$0\" lint a.js"])
            .arg(binary())
            .arg(limit)
            .current_dir(project.folder.path())
            .envs(
                inner
                    .get_envs()
                    .filter_map(|(name, value)| Some((name, value?))),
            )
            .output()
            .unwrap();
        assert!(
            text(&output).contains("no-debugger") && times(&output, "crashed") == 0,
            "{limit}: {}",
            text(&output)
        );
    }
}

#[test]
fn a_file_outside_the_folder_does_not_take_its_sql_settings() {
    let own = "-- sqlfluff:rules:capitalisation.keywords:capitalisation_policy\nSELECT a  FROM b\n";
    let project = Project::new(&[
        ("root/.sqruff", "[sqruff]\nrules = LT01\n"),
        ("root/in.sql", own),
        ("other/out.sql", own),
    ]);
    for files in [
        ["in.sql", "../other/out.sql"],
        ["../other/out.sql", "in.sql"],
    ] {
        let output = project
            .command(&["lint", "--output-format", "json"])
            .args(files)
            .current_dir(project.folder.path().join("root"))
            .output()
            .unwrap();
        let report = json(&output);
        let found = findings(&report);
        assert_eq!(found, [("in.sql".to_owned(), "sqruff/LT01".to_owned())]);
        let failed = report["failed"].to_string();
        assert!(
            failed.contains("out.sql") && !failed.contains("in.sql"),
            "{failed}"
        );
    }
}

#[cfg(unix)]
#[test]
fn deeply_nested_files_do_not_stop_a_run() {
    const DEEP: usize = 200_000;
    let project = Project::new(&[
        ("paren.js", &"(".repeat(DEEP)),
        ("not.js", &format!("{}a;", "!".repeat(DEEP))),
        ("list.ts", &"[".repeat(DEEP)),
        ("minus.py", &format!("x = {}1\n", "-".repeat(DEEP))),
        ("dots.py", &format!("a{}\n", ".b".repeat(DEEP))),
        ("plus.py", &format!("{}\n", vec!["a"; DEEP].join("+"))),
        ("plain.py", "import os\n"),
        ("plain.js", "debugger\n"),
    ]);
    let output = project.rasp(&["lint", "--output-format", "json", "."], "");
    assert!(
        matches!(output.status.code(), Some(1 | 2)),
        "{}",
        text(&output)
    );
    let found = findings(&json(&output));
    for file in ["plain.py", "plain.js"] {
        assert_eq!(
            found.iter().filter(|(path, _)| path == file).count(),
            1,
            "{found:?}"
        );
    }
}

#[test]
fn a_less_file_may_end_with_the_dot_of_a_number() {
    let project = Project::new(&[
        ("a.less", "@factor: 0."),
        ("b.less", "a {\n  b: (10px ./ 2);\n  c: 1. / 2;\n}\n"),
    ]);
    let output = project.rasp(&["fmt", "."], "");
    assert_eq!(output.status.code(), Some(0), "{}", text(&output));
    assert_eq!(project.read("a.less"), "@factor: 0;\n");
    assert_eq!(
        project.read("b.less"),
        "a {\n  b: (10px ./ 2);\n  c: 1 / 2;\n}\n"
    );
}

#[cfg(unix)]
fn read_slowly(project: &Project, arguments: &[&str]) -> (Option<i32>, String, String) {
    let child = project
        .command(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(std::time::Duration::from_secs(4));
    let output = child.wait_with_output().unwrap();
    (output.status.code(), stdout(&output), stderr(&output))
}

#[cfg(unix)]
#[test]
fn a_reader_that_takes_its_time_is_no_crash() {
    let lines = "import os\n".repeat(20);
    let names: Vec<String> = (0..400).map(|n| format!("{n:0>180}.py")).collect();
    let mut files: Vec<(&str, &str)> = names
        .iter()
        .map(|name| (name.as_str(), lines.as_str()))
        .collect();
    files.push(("rasp.toml", "[limits]\ntimeout = 1\n"));
    let project = Project::new(&files);
    let (code, out, err) = read_slowly(&project, &["loc", "--streaming", "json", "."]);
    assert_eq!((code, out.lines().count()), (Some(0), 401), "{err}");
    let (code, out, err) = read_slowly(&project, &["lint", "--diff", "."]);
    assert_eq!((code, out.matches("+++ ").count()), (Some(1), 400), "{err}");
}

#[test]
fn styles_inside_scripts_that_never_close_their_brackets_are_left_alone() {
    let brackets = "(".repeat(40);
    let script = format!("const a = css`a {{ b: {brackets} }}`;\n");
    let project = Project::new(&[("a.js", &script), ("b.js", "let a=1\n")]);
    let output = project.rasp(&["fmt", "."], "");
    assert_eq!(output.status.code(), Some(0), "{}", text(&output));
    assert_eq!(project.read("a.js"), script);
    assert_eq!(project.read("b.js"), "let a = 1;\n");
}

#[test]
fn each_file_is_checked_with_the_settings_of_its_own_folder() {
    let off = "[sqruff]\nrules = LT01\n[sqruff:rules:capitalisation.keywords]\nignore_words = 1\n";
    let own = "-- sqlfluff:rules:capitalisation.keywords:capitalisation_policy\nSELECT a  FROM b\n";
    let project = Project::new(&[
        (".sqruff", "[sqruff]\nrules = all\n"),
        ("in/.sqruff", off),
        ("in/a.sql", own),
        ("b.sql", own),
    ]);
    let output = project.rasp(&["lint", "--output-format", "json", "."], "");
    assert_eq!(output.status.code(), Some(2), "{}", text(&output));
    assert_eq!(times(&output, "crashed"), 0, "{}", text(&output));
    let report = json(&output);
    assert_eq!(
        findings(&report),
        [("in/a.sql".to_owned(), "sqruff/LT01".to_owned())],
        "{report}"
    );
    let failed = report["failed"].to_string();
    assert!(
        failed.contains("b.sql") && !failed.contains("in/a.sql"),
        "{failed}"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_file_that_eats_the_memory_is_left_out() {
    let project = Project::new(&[
        ("a.css", "a{b:c;}"),
        ("b.css", "a{b:c;}"),
        ("c.css", "a{b:c;}"),
    ]);
    let program = binary();
    let inner = project.command(&[]);
    let mut command = Command::new("sh");
    _ = command
        .args(["-c", "ulimit -v 4000000 && exec \"$0\" fmt ."])
        .arg(&program)
        .current_dir(project.folder.path())
        .envs(
            inner
                .get_envs()
                .filter_map(|(name, value)| Some((name, value?))),
        )
        .env("RASP_CRASH_ON", "the CSS formatter=b.css")
        .env("RASP_CRASH_HOW", "memory");
    let output = command.output().unwrap();
    assert_left_out(&output, "the CSS formatter", "b.css");
    assert_eq!(project.read("b.css"), "a{b:c;}");
    assert_ne!(project.read("a.css"), "a{b:c;}");
    assert_ne!(project.read("c.css"), "a{b:c;}");
}
