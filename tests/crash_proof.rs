use std::io::Write as _;
use std::path::{Path, PathBuf};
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
        let left: Vec<PathBuf> = std::fs::read_dir(self.scratch.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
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
        ("bad.sql", CRASHES_SQRUFF),
        ("good.sql", "SELECT a  from b\n"),
        ("a.py", "import os\nx=1\n"),
        ("a.js", "debugger\n"),
    ]);
    let output = project.rasp(&["lint", "--output-format", "json", "."], "");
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

    let output = project.rasp(&["fmt", "."], "");
    assert_left_out(&output, "sqruff", "bad.sql");
    assert_eq!(project.read("bad.sql"), CRASHES_SQRUFF);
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
fn sarif_and_a_report_file_say_that_a_file_was_left_out() {
    let project = Project::new(&[
        ("bad.sql", CRASHES_SQRUFF),
        ("good.sql", "SELECT a  from b\n"),
        ("a.py", "import os\n"),
    ]);
    let output = project.rasp(&["lint", "--output-format", "sarif", "."], "");
    assert_left_out(&output, "sqruff", "bad.sql");
    let run = &json(&output)["runs"][0];
    assert_eq!(run["invocations"][0]["executionSuccessful"], false);
    let output = project.rasp(
        &["lint", "--output-format", "json", "-o", "report.json", "."],
        "",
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
        times(&output, "crashed on 10 files, so it was stopped"),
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
    let state = project.path("state");
    std::fs::write(
        &state,
        r#"{"crashes":[{"engine":"the CSS formatter","path":"a.css","reason":"no"}],"kept":[]}"#,
    )
    .unwrap();
    let output = project
        .command(&["fmt", "a.css"])
        .env("RASP_CRASH_STATE", format!("1 {}", state.display()))
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        if cfg!(unix) { Some(0) } else { Some(2) },
        "{}",
        text(&output)
    );
    assert!(!cfg!(unix) || Path::new(&state).exists());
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
