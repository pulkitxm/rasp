use std::io::{Read as _, Write as _};
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

#[cfg(unix)]
#[path = "support/signals.rs"]
mod signals;

const LEFT_OUT: &str = "SELECT a  from c\n";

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
        #[cfg(unix)]
        signals::are_heard();
        let project = Self {
            folder: tempfile::Builder::new().prefix("rasp").tempdir().unwrap(),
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

    fn name(&self) -> String {
        let name = self.folder.path().file_name().unwrap();
        name.to_str().unwrap().to_owned()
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
    let names: Vec<String> = (0..30).map(|n| format!("f{n:02}")).collect();
    let python: Vec<String> = names.iter().map(|name| format!("{name}.py")).collect();
    let words: Vec<String> = names.iter().map(|name| format!("{name}.md")).collect();
    let mut files: Vec<(&str, &str)> = Vec::new();
    files.extend(python.iter().map(|name| (name.as_str(), "import os\n")));
    files.extend(words.iter().map(|name| {
        (
            name.as_str(),
            concat!("We rec", "ieve the letters today.\n"),
        )
    }));
    files.push(("z.py", "import os\n"));
    files.push(("z.md", concat!("We rec", "ieve the letters today.\n")));
    let project = Project::new(&files);
    let output = project.rasp(&["lint", "--fix", "z.py", "f00.py", "f01.py"], "ruff=z.py");
    assert_left_out(&output, "ruff", "z.py");
    let output = project.rasp(&["spell", "--fix", "--format", "json"], "spell=z.md");
    assert_left_out(&output, "spell", "z.md");
    assert_eq!(json(&output)["summary"]["fixesApplied"], 30);
    assert_eq!(project.read("f07.md"), "We receive the letters today.\n");
    assert_eq!(
        project.read("z.md"),
        concat!("We rec", "ieve the letters today.\n")
    );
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
        (
            "package.json",
            "{\"name\":\"a\",\"main\":\"a.js\",\"devDependencies\":{\"vite\":\"7\"}}",
        ),
        ("a.js", "import './b.js';\n"),
        ("b.js", "export const unused = 1;\n"),
        ("vite.config.ts", "import './vite.shared.ts';\n"),
        ("vite.shared.ts", "export default {};\n"),
        ("d.d.ts", "export type Unused = 1;\n"),
        ("c.py", "import os\n"),
        ("dist/index.html", "<html></html>\n"),
        ("locales/en.json", "{\"a\":\"a\"}\n"),
        ("locales/fr.json", "{\"a\":\"b\"}\n"),
    ]);
    for (arguments, engine, file) in [
        (&["deadcode", "."][..], "deadcode", "b.js"),
        (&["deadcode", "."], "deadcode", "d.d.ts"),
        (&["deadcode", "."], "deadcode", "vite.shared.ts"),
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

#[cfg(unix)]
#[test]
fn a_crash_in_a_script_that_is_formatted_alone_leaves_the_others_formatted() {
    let text = "if true;then\ncat << -EOF\na\n-EOF\nfi\n";
    let twin = Project::new(&[("a.sh", text)]);
    let whole = twin.rasp(&["fmt", "."], "");
    assert_eq!(whole.status.code(), Some(0), "{}", self::text(&whole));
    assert_ne!(twin.read("a.sh"), text);
    for scripts in [&["bad.sh"][..], &["a.sh", "bad.sh", "c.sh"]] {
        let project = Project::new(&[("a.css", "a{b:c;}")]);
        for name in scripts {
            std::fs::write(project.path(name), text).unwrap();
        }
        let output = project.rasp(&["fmt", "."], "shfmt=bad.sh");
        assert_left_out(&output, "shfmt", "bad.sh");
        assert_eq!(project.read("bad.sh"), text);
        assert_ne!(project.read("a.css"), "a{b:c;}");
        for name in scripts.iter().filter(|name| **name != "bad.sh") {
            assert_eq!(project.read(name), twin.read("a.sh"), "{name}");
        }
    }
}

#[cfg(unix)]
#[test]
fn the_schema_check_tells_of_a_crash_and_of_a_folder_it_cannot_read() {
    use std::os::unix::fs::PermissionsExt;

    let project = Project::new(&[
        ("schema.json", "{\"type\":\"object\"}"),
        (
            "rasp.toml",
            "[[schema.mappings]]\nfiles = \"**/*.data.json\"\nschema = \"schema.json\"\n",
        ),
        ("a.data.json", "{}"),
        ("locked/b.data.json", "{}"),
    ]);
    let locked = project.path("locked");
    let mode = |mode| std::fs::set_permissions(&locked, PermissionsExt::from_mode(mode)).unwrap();
    mode(0o000);
    let is_locked = std::fs::read_dir(&locked).is_err();
    let output = project.rasp(
        &["schema", "validate", "--format", "json"],
        "the schema check=a.data.json",
    );
    mode(0o755);
    assert_left_out(&output, "the schema check", "a.data.json");
    let failed = json(&output)["failed"].to_string();
    assert!(failed.contains("a.data.json"), "{}", text(&output));
    assert_eq!(failed.contains("locked"), is_locked, "{}", text(&output));
    let told = String::from_utf8_lossy(&output.stderr);
    let times = told.matches("locked").count();
    assert_eq!(times, usize::from(is_locked), "{told}");
}

const LOCALS: &str =
    "terraform {\n  required_version = \">= 1.2\"\n}\n\nlocals {\n  a = 1\n  b = local.a\n}\n";

#[test]
fn unused_locals_removed_before_the_crash_are_still_counted() {
    let files = [
        ("one/main.tf", LOCALS),
        ("two/main.tf", LOCALS),
        ("p/a.proto", "syntax = \"proto3\";\n"),
    ];
    let (project, twin) = (Project::new(&files), Project::new(&files));
    let arguments = ["lint", "--fix", "--output-format", "json", "."];
    let whole = json(&twin.rasp(&arguments, ""));
    assert_eq!(whole["summary"]["filesFixed"], 2, "{whole}");
    let output = project.rasp(&arguments, &format!("buf lint={}", project.name()));
    assert_left_out(&output, "buf lint", "the project");
    let report = json(&output);
    for count in ["filesFixed", "fixesApplied"] {
        let fixed = &report["summary"][count];
        assert_eq!(*fixed, whole["summary"][count], "{}", text(&output));
    }
    for name in ["one/main.tf", "two/main.tf"] {
        assert_eq!(project.read(name), twin.read(name));
        assert!(!project.read(name).contains("local.a"));
    }
}

#[test]
fn a_terraform_module_that_crashes_keeps_its_unused_locals() {
    let project = Project::new(&[("one/main.tf", LOCALS), ("two/main.tf", LOCALS)]);
    let output = project.rasp(
        &["lint", "--fix", "--output-format", "json", "."],
        "tflint=two",
    );
    assert_left_out(&output, "tflint", "two");
    assert_eq!(project.read("two/main.tf"), LOCALS);
    assert!(!project.read("one/main.tf").contains("local.a"));
    assert_eq!(json(&output)["summary"]["filesFixed"], 1);
}

#[test]
fn a_crash_while_unused_modules_are_searched_leaves_the_other_findings() {
    let project = Project::new(&[
        (
            "rasp.toml",
            "[rules]\n\"terraform/unused-module\" = \"warn\"\n",
        ),
        ("main.tf", LOCALS),
    ]);
    let arguments = ["lint", "--output-format", "json", "."];
    let whole = findings(&json(&project.rasp(&arguments, "")));
    assert_eq!(whole.len(), 1, "{whole:?}");
    let engine = "the search for unused Terraform modules";
    let output = project.rasp(&arguments, &format!("{engine}={}", project.name()));
    assert_left_out(&output, engine, "the project folder");
    assert_eq!(findings(&json(&output)), whole);
    std::fs::create_dir_all(project.path("two")).unwrap();
    std::fs::write(project.path("two/main.tf"), LOCALS).unwrap();
    let output = project.rasp(&["lint", "."], "tflint=two");
    assert_left_out(&output, "tflint", "two");
    assert_eq!(times(&output, "were not searched"), 1, "{}", text(&output));
}

#[test]
fn a_crash_in_scripts_of_another_file_leaves_out_that_file() {
    for (name, script) in [
        ("Makefile", "all:\n\tif [ $$x = 1 ]; then echo $$y; fi\n"),
        ("README.md", "# T\n\n```sh\n#!/bin/bash\necho $x\n```\n"),
        ("package.json", "{\"scripts\":{\"a\":\"rm -rf $X/*\"}}\n"),
    ] {
        for engine in ["shellcheck", "inside shellcheck"] {
            let project = Project::new(&[(name, script), ("one/main.tf", LOCALS)]);
            let output = project.rasp(
                &["lint", "--output-format", "json", "."],
                &format!("{engine}={name}"),
            );
            assert_left_out(&output, "shellcheck", name);
            let found = findings(&json(&output));
            assert!(
                found.iter().any(|(path, _)| path == "one/main.tf"),
                "{name}: {}",
                text(&output)
            );
            assert_eq!(project.read(name), script);
        }
    }
}

#[test]
fn a_crash_in_a_deep_script_leaves_the_others_formatted() {
    let deep = format!("{}echo a\n{}", "if a;then\n".repeat(60), "fi\n".repeat(60));
    let project = Project::new(&[("a.sh", &deep), ("bad.sh", &deep)]);
    let output = project.rasp(&["fmt", "."], "inside shfmt=bad.sh");
    assert_left_out(&output, "shfmt", "bad.sh");
    assert_eq!(project.read("bad.sh"), deep);
    assert_ne!(project.read("a.sh"), deep);
}

#[test]
fn a_crash_in_a_folder_with_two_protobuf_modules_is_told_once() {
    let project = Project::new(&[
        ("a/pom.xml", "<project/>\n"),
        ("a/x.proto", "syntax = \"proto3\";\nmessage A {}\n"),
        ("b/y.proto", "syntax = \"proto3\";\nmessage B {}\n"),
    ]);
    let output = project.rasp(&["lint", "."], &format!("buf lint={}", project.name()));
    assert_left_out(&output, "buf lint", "the project");
    assert_eq!(times(&output, "buf lint crashed"), 1, "{}", text(&output));
}

#[test]
fn a_crash_while_protobuf_files_are_compared_leaves_the_other_findings() {
    let old = "syntax = \"proto3\";\n\npackage a.v1;\n\nmessage A {\n  string a = 1;\n}\n";
    let project = Project::new(&[
        ("new/rasp.toml", "[lint.protobuf]\nagainst = \"../old\"\n"),
        ("old/a/v1/a.proto", old),
        ("new/a/v1/a.proto", &old.replace("string", "int32")),
        ("one/main.tf", LOCALS),
    ]);
    let arguments = ["lint", "--output-format", "json", "new", "one"];
    let whole = findings(&json(&project.rasp(&arguments, "")));
    assert!(
        whole.iter().any(|(_, rule)| rule == "buf/FIELD_SAME_TYPE"),
        "{whole:?}"
    );
    for engine in ["buf breaking", "buf"] {
        let output = project.rasp(&arguments, &format!("{engine}=new"));
        assert_left_out(&output, engine, "new");
        let left = findings(&json(&output));
        let expected: Vec<_> = whole
            .iter()
            .filter(|(_, rule)| rule != "buf/FIELD_SAME_TYPE")
            .cloned()
            .collect();
        assert_eq!(left, expected, "{engine}");
    }
}

#[test]
fn a_crash_while_unused_code_is_removed_changes_no_file() {
    let files = [
        ("package.json", "{\"name\":\"a\",\"main\":\"a.js\"}"),
        ("a.js", "import { used } from './b.js';\nused();\n"),
        (
            "b.js",
            "import './c.js';\nexport const used = () => 1;\nexport const unused = 1;\n",
        ),
        ("c.js", "export const other = 1;\n"),
    ];
    let arguments = ["deadcode", "--lang", "js", "--fix", "."];
    let project = Project::new(&files);
    let output = project.rasp(&arguments, "deadcode=c.js");
    assert_left_out(&output, "deadcode", "c.js");
    for (name, before) in files {
        assert_eq!(project.read(name), before, "{name}");
    }
    let output = project.rasp(&arguments, "");
    assert_ne!(project.read("b.js"), files[2].1, "{}", text(&output));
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

#[test]
fn files_fixed_before_the_crash_are_still_counted() {
    let names: Vec<String> = (0..30).map(|n| format!("n{n}.py")).collect();
    let mut files: Vec<(&str, &str)> = names
        .iter()
        .map(|name| (name.as_str(), "import os\n"))
        .collect();
    files.push(("z.py", "import os\n"));
    files.push(("a.js", "const a = 1;\nexport { a as a };\n"));
    files.push(("oxlint-suppressions.json", "{}\n"));
    let project = Project::new(&files);
    let twin = Project::new(&files);
    std::fs::remove_file(twin.path("z.py")).unwrap();
    let arguments = ["lint", "--fix", "--output-format", "json", "."];
    let whole = json(&twin.rasp(&arguments, ""));
    let output = project.rasp(&arguments, "ruff=z.py");
    assert_left_out(&output, "ruff", "z.py");
    let report = json(&output);
    for count in ["filesFixed", "fixesApplied"] {
        let fixed = &report["summary"][count];
        assert_eq!(*fixed, whole["summary"][count], "{}", text(&output));
    }
    let fixed = &report["summary"]["filesFixed"];
    assert!(fixed.as_u64().unwrap() >= 31, "{fixed}");
}

#[test]
fn problems_of_python_are_counted_once_after_a_crash_in_another_project() {
    let settings = "[lint]\nselect = [\"F\"]\n";
    let files = [
        ("a/ruff.toml", settings),
        ("a/a.py", "import os\nimport sys\n"),
        ("b/ruff.toml", settings),
        ("b/b.py", "import os\n"),
        ("b/y.py", ""),
        ("b/z.py", ""),
    ];
    let project = Project::new(&files);
    let output = project.rasp(
        &["lint", "--fix", "--output-format", "json", "."],
        "ruff=b/z.py,ruff=b/y.py",
    );
    assert_left_out(&output, "ruff", "b/z.py");
    let summary = &json(&output)["summary"];
    assert_eq!(summary["filesFixed"], 2, "{}", text(&output));
    assert_eq!(summary["fixesApplied"], 3, "{}", text(&output));
}

#[cfg(target_os = "linux")]
#[test]
fn a_dry_run_counts_a_file_with_an_odd_name_once_after_a_crash() {
    use std::os::unix::ffi::OsStrExt as _;

    let project = Project::new(&[("rasp.toml", "")]);
    let wrong = concat!("This is the text that we rec", "ieve from all of them.\n");
    let odd: Vec<PathBuf> = (0..20)
        .map(|at| {
            let name = [format!("n{at}").as_bytes(), b"\xff.md"].concat();
            project.path(".").join(std::ffi::OsStr::from_bytes(&name))
        })
        .collect();
    for path in &odd {
        std::fs::write(path, wrong).unwrap();
    }
    std::fs::write(project.path("zz.md"), wrong).unwrap();
    let arguments = serde_json::json!({ "dry_run": true });
    let reply = call_through_mcp(&project, "spell=zz.md", "spell", &arguments);
    let result = &reply["structuredContent"];
    assert!(result["failed"].to_string().contains("zz.md"), "{reply}");
    assert_eq!(result["fixed"], 20, "{reply}");
    assert_eq!(result["files_fixed"], 20, "{reply}");
    for path in &odd {
        assert_eq!(std::fs::read_to_string(path).unwrap(), wrong);
    }
}

#[test]
fn the_diff_of_a_dry_run_is_whole_after_a_crash() {
    let files = [
        ("rasp.toml", ""),
        ("a.py", "import os\n"),
        ("b.py", "import os\nimport sys\n"),
        ("a.js", "const a = 1;\nexport { a as a };\n"),
        ("a.sql", "SELECT a from b\n"),
        ("a.sh", "#!/bin/sh\nx=`date`\necho \"$x\"\n"),
        ("a.rb", "# frozen_string_literal: true\n\nputs(\"a\")\n"),
    ];
    let twin = Project::new(&files);
    let project = Project::new(&files);
    std::fs::write(project.path("z.py"), "import os\n").unwrap();
    let arguments = serde_json::json!({ "dry_run": true });
    let answer = |project: &Project, crashes: &str| {
        let reply = call_through_mcp(project, crashes, "lint", &arguments);
        assert_eq!(reply["isError"], false, "{reply}");
        reply["structuredContent"].clone()
    };
    let whole = answer(&twin, "");
    let left = answer(&project, "ruff=z.py");
    assert!(left["failed"].to_string().contains("z.py"), "{left}");
    for told in ["diff", "fixed", "files_fixed"] {
        assert_eq!(left[told], whole[told], "{told}");
    }
    let diff = left["diff"].as_str().unwrap();
    for name in ["a.py", "b.py", "a.js", "a.sql", "a.sh", "a.rb"] {
        assert!(diff.contains(&format!("+++ b/{name}")), "{name}: {diff}");
    }
    for (name, text) in files {
        assert_eq!(project.read(name), text);
    }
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
    let apply = serde_json::json!({ "translations": { "fr": { "a": "c" } }, "dry_run": true });
    for (tool, arguments, crashes, file) in [
        ("fix", &none, "check=b.sh", "b.sh"),
        ("deadcode", &none, "deadcode=b.js", "b.js"),
        ("audit", &site, "the site audit=index.html", "index.html"),
        ("i18n_check", &none, "the i18n check=fr.json", "fr.json"),
        ("i18n_missing", &none, "the i18n check=fr.json", "fr.json"),
        ("i18n_apply", &apply, "the i18n check=fr.json", "fr.json"),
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
    let result = check_through_mcp(
        &project,
        "",
        &serde_json::json!({ "changed": true, "paths": ["src"] }),
    );
    assert_eq!(result["files_checked"], 1, "{result}");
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
#[test]
fn a_signal_during_a_restart_ends_the_run_and_leaves_nothing_behind() {
    use std::os::unix::process::ExitStatusExt as _;
    let files = many_files();
    let mut sent = 0;
    let mut ended = 0;
    for round in 0..40 {
        let project = Project::new(&borrowed(&files));
        let mut child = project
            .command(&["fmt", "."])
            .env("RASP_CRASH_ON", "the CSS formatter=a7.css")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let left = || {
            std::fs::read_dir(project.scratch.path())
                .unwrap()
                .flatten()
                .map(|entry| entry.path())
                .collect::<Vec<PathBuf>>()
        };
        while left().is_empty() && child.try_wait().unwrap().is_none() {
            std::thread::yield_now();
        }
        std::thread::sleep(std::time::Duration::from_micros(round * 40));
        if child.try_wait().unwrap().is_some() {
            continue;
        }
        sent += 1;
        send(&child, nix::sys::signal::Signal::SIGTERM);
        let status = child.wait().unwrap();
        assert_eq!(left(), Vec::<PathBuf>::new(), "round {round}");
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
        let checked = usize::from(engine != "go vet");
        assert_eq!(report["filesChecked"], checked, "{engine}: {report}");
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
fn a_file_that_a_finished_fixer_could_not_read_is_still_named_after_a_crash() {
    let project = Project::new(&[
        ("a.py", "import os\n"),
        ("b.sql", "SELECT (((\n"),
        ("c.py", "x = 1\n"),
    ]);
    let arguments = ["lint", "--fix", "--output-format", "json", "."];
    let failed = |output: &Output| -> Vec<serde_json::Value> {
        let report = json(output);
        let failed = report["failed"].as_array().unwrap().iter();
        failed
            .filter(|failure| failure.to_string().contains("b.sql"))
            .cloned()
            .collect()
    };
    let output = project.rasp(&arguments, "ruff=a.py");
    assert_left_out(&output, "ruff", "a.py");
    let after_a_crash = failed(&output);
    assert_eq!(after_a_crash.len(), 1, "{after_a_crash:?}");
    assert_eq!(after_a_crash, failed(&project.rasp(&arguments, "")));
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

#[test]
fn a_crash_in_a_formatter_inside_rasp_leaves_the_other_files_formatted() {
    for (engine, bad, good, before, after) in [
        ("rustfmt", "bad.rs", "good.rs", "fn a( ){}\n", "fn a() {}\n"),
        (
            "dart format",
            "bad.dart",
            "good.dart",
            "int  a=1;\n",
            "int a = 1;\n",
        ),
        (
            "mago format",
            "bad.php",
            "good.php",
            "<?php\n$a=1;\n",
            "<?php\n\n$a = 1;\n",
        ),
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
    let slow = "func a(b: Int) -> Int {\n  return b as! Int\n}\n".repeat(1500);
    for flags in [&["lint", "."][..], &["lint", "--online", "."][..]] {
        let overtaken = (0..10).any(|_| {
            let project = Project::new(&[
                ("Cargo.toml", "[package]\nname = \"a\"\n"),
                ("src/lib.rs", "\n"),
                ("a.swift", &slow),
                ("z.swift", "let a = 1\n"),
            ]);
            let tools = Project::new(&[("log", "")]);
            let log = tools.path("log");
            let cargo = script(
                &tools,
                "cargo",
                "case $1 in\n\
                 metadata) exec cargo \"$@\" ;;\n\
                 clippy)\n\
                 if test -s \"$TOOL_LOG\"; then wait=0; else wait=8; fi\n\
                 echo $$ >> \"$TOOL_LOG\"; echo > Cargo.lock\n\
                 sleep $wait & echo $! >> \"$TOOL_LOG.helpers\"; wait ;;\n\
                 esac\n",
            );
            let output = project
                .command(flags)
                .env("RASP_CRASH_ON", "swiftlint=z.swift")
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
    let project = Project::new(&[("a.md", "[a](https://example.com)\n")]);
    let tools = Project::new(&[]);
    let helper = tools.path("helper");
    let lychee = script(
        &tools,
        "lychee",
        "sleep 60 &\necho $! > \"$TOOL_LOG.new\"; mv \"$TOOL_LOG.new\" \"$TOOL_LOG\"\n",
    );
    let mut child = project
        .command(&["lint", "."])
        .env("RASP_LYCHEE", lychee)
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
