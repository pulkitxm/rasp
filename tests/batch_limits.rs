#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::{Command, Output};

use rayon::prelude::*;

#[path = "support/time_limit.rs"]
mod time_limit;

struct Tool {
    variable: &'static str,
    extension: &'static str,
    script: &'static str,
    settings: &'static str,
    rules: Option<(&'static str, &'static str)>,
}

const RUBOCOP: Tool = Tool {
    variable: "RASP_RUBOCOP",
    extension: "rb",
    script: r#"
case "$*" in *Slow.rb*) sleep 600 ;; esac
for arg; do
  case "$arg" in
    */corrections.rb) reports="${arg%corrections.rb}corrected" ;;
    --out=*) echo '{"files":[{"path":"Good.rb","offenses":[{"severity":"error","message":"bad","cop_name":"Lint/X","location":{"start_line":1,"start_column":1,"last_line":1,"last_column":2}}]}]}' > "${arg#--out=}" ;;
  esac
done
case "$*" in *--autocorrect*Good.rb*) printf '"%s/Good.rb"\nfixed\n' "$PWD" > "$reports/1" ;; esac
"#,
    settings: "",
    rules: None,
};

const MAGO: Tool = Tool {
    variable: "RASP_MAGO",
    extension: "php",
    script: r#"
case "$*" in
  *--semantics*) ;;
  *--list-rules*) echo '[{"code":"no-empty-statement"},{"code":"no-trailing-space"},{"code":"no-redundant-parentheses"},{"code":"lowercase-keyword"},{"code":"array-style"}]' ;;
  *Slow.php*) sleep 600 ;;
  *--only*Good.php*) echo '{"issues":[{"edits":[[{"path":"'"$PWD"'/Good.php","size":10},[{"range":{"start":0,"end":9},"new_text":[102,105,120,101,100],"safety":"safe"}]]]}]}' ;;
  *Good.php*) echo '{"issues":[{"level":"Error","code":"x","message":"bad","annotations":[{"kind":"Primary","span":{"file_id":{"path":"Good.php"},"start":{"line":1,"column":1},"end":{"line":1,"column":2}}}]}]}' ;;
esac
"#,
    settings: "",
    rules: None,
};

const CHECKSTYLE: Tool = Tool {
    variable: "RASP_JAVA",
    extension: "java",
    script: r#"
case "$*" in
  *Slow.java*) sleep 600 ;;
  *Good.java*) printf '<file name="Good.java">\n<error line="1" column="1" severity="error" message="bad" source="XCheck"/>\n</file>\n' ;;
esac
echo '</checkstyle>'
"#,
    settings: "",
    rules: Some((
        "checkstyle.xml",
        r#"<module name="Checker"><module name="com.example.OwnCheck"/></module>"#,
    )),
};

const PMD: Tool = Tool {
    variable: "RASP_JAVA",
    extension: "java",
    script: r#"
case "$*" in
  *Slow.java*) sleep 600 ;;
  *) echo '{"files":[{"filename":"Good.java","violations":[{"beginline":1,"begincolumn":1,"endline":1,"endcolumn":2,"description":"bad","rule":"X","priority":1}]}]}' ;;
esac
"#,
    settings: "[lint.java]\nengine = \"pmd\"\n",
    rules: Some((
        "pmd.xml",
        r#"<ruleset name="own"><rule name="Own" language="java" class="com.example.OwnRule" message="own"/></ruleset>"#,
    )),
};

const DART: Tool = Tool {
    variable: "RASP_DART",
    extension: "dart",
    script: r#"
case "$*" in
  *Slow.dart*) sleep 600 ;;
  *Good.dart*) echo "ERROR|LINT|X|$PWD/Good.dart|1|1|1|bad" ;;
esac
"#,
    settings: "",
    rules: None,
};

const BUF: Tool = Tool {
    variable: "RASP_BUF",
    extension: "proto",
    script: "sleep 600\n",
    settings: "",
    rules: None,
};

const TFLINT: Tool = Tool {
    variable: "RASP_TFLINT",
    extension: "tf",
    script: r#"
case "$PWD" in
  */own) echo '{"issues":[{"rule":{"name":"x","severity":"error"},"message":"bad","range":{"filename":"main.tf","start":{"line":1,"column":1},"end":{"line":1,"column":2}}}],"errors":[]}' ;;
  *) sleep 600 ;;
esac
"#,
    settings: "",
    rules: None,
};

const BREAKS: &str =
    r#"case "$PWD/ $*" in *Slow[./]*) sleep 600 ;; *Bad[./]*) echo broken >&2; exit 70 ;; esac"#;

fn text_of(file: &str) -> &'static str {
    match Path::new(file).file_name().and_then(|name| name.to_str()) {
        Some("buf.yaml") => "version: v2\nplugins:\n  - plugin: buf-plugin-mine\n",
        Some(".tflint.hcl") => "plugin \"mine\" {\n  enabled = true\n}\n",
        Some("main.tf") => "locals {}\n",
        Some("a.proto") => "syntax = \"proto3\";\n",
        _ => "a: 1\n",
    }
}

fn write(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
}

struct Project {
    dir: tempfile::TempDir,
    tools: tempfile::TempDir,
    variable: &'static str,
}

impl Project {
    fn new(tool: &Tool, limit: u64) -> Self {
        let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
        let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
        std::fs::create_dir_all(dir.path().join(".git")).unwrap_or_else(|error| panic!("{error}"));
        for name in ["Good", "Slow"] {
            write(
                &dir.path().join(format!("{name}.{}", tool.extension)),
                "as it was\n",
            );
        }
        write(
            &dir.path().join("rasp.toml"),
            &format!("[limits]\ntimeout = {limit}\n{}", tool.settings),
        );
        if let Some((name, text)) = tool.rules {
            write(&dir.path().join(name), text);
        }
        let script = tools.path().join("tool");
        write(&script, &format!("#!/bin/sh\n{}", tool.script));
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755))
            .unwrap_or_else(|error| panic!("{error}"));
        Self {
            dir,
            tools,
            variable: tool.variable,
        }
    }

    fn with_a_broken_file(tool: &Tool, folder: &str, files: &[&str], limit: u64) -> Self {
        let project = Self::new(tool, limit);
        let script = format!("#!/bin/sh\n{BREAKS}\n{}", tool.script);
        write(&project.tools.path().join("tool"), &script);
        for name in ["Good", "Slow"] {
            let unused = format!("{name}.{}", tool.extension);
            std::fs::remove_file(project.dir.path().join(unused))
                .unwrap_or_else(|error| panic!("{error}"));
        }
        for file in files {
            let path = project.dir.path().join(folder).join(file);
            let parent = path.parent().unwrap_or_else(|| panic!("{file}"));
            std::fs::create_dir_all(parent).unwrap_or_else(|error| panic!("{error}"));
            write(&path, text_of(file));
        }
        project
    }

    fn rasp(&self, args: &[&str]) -> Output {
        self.command(args)
            .env("RASP_NO_CACHE", "1")
            .output()
            .unwrap_or_else(|error| panic!("{error}"))
    }

    fn command(&self, args: &[&str]) -> Command {
        let tool = self.tools.path().join("tool");
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        _ = command
            .args(args)
            .current_dir(self.dir.path())
            .env("RASP_CHECKSTYLE", &tool)
            .env("RASP_PMD", &tool)
            .env(self.variable, &tool)
            .env_remove("GITHUB_ACTIONS");
        command
    }
}

fn text_of_both(output: &Output) -> String {
    let parts = [&output.stdout, &output.stderr];
    parts.map(|part| String::from_utf8_lossy(part)).concat()
}

fn stops_a_quick_file(output: &Output) -> bool {
    text_of_both(output).lines().any(|line| {
        line.contains(" timed out after ")
            && ["Good", "Bad", "own/"]
                .iter()
                .any(|name| line.contains(name))
    })
}

fn once_quick_files_get_their_time(
    project: impl Fn(u64) -> Project,
    args: &[&str],
) -> (Project, Output) {
    let run = |limit| {
        let project = project(limit);
        let output = project.rasp(args);
        (project, output)
    };
    time_limit::enough(3, run, |(_, output), _| stops_a_quick_file(output)).1
}

fn lint_beside_a_broken_file(tool: &Tool, folder: &str, files: &[&str]) -> Output {
    let project = |limit| Project::with_a_broken_file(tool, folder, files, limit);
    once_quick_files_get_their_time(project, &["lint", "."]).1
}

fn keeps_the_other_files_findings(tool: &Tool) {
    let args = ["lint", "--output-format", "json", "."];
    let (_, output) = once_quick_files_get_their_time(|limit| Project::new(tool, limit), &args);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let report: serde_json::Value =
        serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(
        report["diagnostics"][0]["path"],
        format!("Good.{}", tool.extension),
        "{output:?}"
    );
    let failed = report["failed"][0]["message"].as_str().unwrap_or_default();
    let slow = format!("could not lint Slow.{}: ", tool.extension);
    assert!(failed.contains(&slow), "{report}");
    assert!(failed.contains(" timed out after "), "{report}");
}

fn still_fixes_the_other_files(tool: &Tool) {
    let args = ["lint", "--fix", "."];
    let (project, output) =
        once_quick_files_get_their_time(|limit| Project::new(tool, limit), &args);
    let text = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{text}");
    let slow = format!("could not fix its files: Slow.{}: ", tool.extension);
    assert!(text.contains(&slow), "{text}");
    for (name, expected) in [("Good", "fixed\n"), ("Slow", "as it was\n")] {
        let path = project
            .dir
            .path()
            .join(format!("{name}.{}", tool.extension));
        let found = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(found, expected, "{name}: {text}");
    }
}

#[test]
fn a_file_that_stops_rubocop_costs_no_other_file_its_findings() {
    keeps_the_other_files_findings(&RUBOCOP);
}

#[test]
fn a_file_that_stops_mago_costs_no_other_file_its_findings() {
    keeps_the_other_files_findings(&MAGO);
}

#[test]
fn a_file_that_stops_checkstyle_costs_no_other_file_its_findings() {
    keeps_the_other_files_findings(&CHECKSTYLE);
}

#[test]
fn a_file_that_stops_pmd_costs_no_other_file_its_findings() {
    keeps_the_other_files_findings(&PMD);
}

#[test]
fn a_file_that_stops_dart_costs_no_other_file_its_findings() {
    keeps_the_other_files_findings(&DART);
}

#[test]
fn a_file_that_stops_rubocop_costs_no_other_file_its_fixes() {
    still_fixes_the_other_files(&RUBOCOP);
}

#[test]
fn a_file_that_stops_mago_costs_no_other_file_its_fixes() {
    still_fixes_the_other_files(&MAGO);
}

#[test]
fn a_tool_that_fails_on_another_file_hides_no_stopped_file() {
    let java = &["Bad.java", "Good.java", "Slow.java"][..];
    let modules = &[
        "Bad/a.proto",
        "Bad/buf.yaml",
        "Slow/a.proto",
        "Slow/buf.yaml",
    ];
    let workspaces = &["Bad/mago.toml", "Bad/a.php", "Slow.php"];
    let sources: [(&Tool, &str, &[&str]); 7] = [
        (&RUBOCOP, "", &["Bad.rb", "Good.rb", "Slow.rb"]),
        (&CHECKSTYLE, "", java),
        (&PMD, "", java),
        (&DART, "", &["Bad.dart", "Good.dart", "Slow.dart"]),
        (&MAGO, "", &["Bad.php", "Good.php", "Slow.php"]),
        (&MAGO, "", workspaces),
        (&BUF, "", modules),
    ];
    let wrong: Vec<String> = sources
        .par_iter()
        .filter_map(|(tool, folder, files)| {
            let output = lint_beside_a_broken_file(tool, folder, files);
            let text = String::from_utf8_lossy(&output.stderr);
            let is_named = text
                .lines()
                .any(|line| line.contains("Slow") && line.contains(" timed out after "));
            let is_right = output.status.code() == Some(2) && is_named && text.contains("broken");
            (!is_right).then(|| format!("{files:?}: {output:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_tool_that_fails_on_one_file_keeps_the_findings_of_the_others() {
    let files = &["Bad/mago.toml", "Bad/a.php", "Good.php"];
    let output = lint_beside_a_broken_file(&MAGO, "", files);
    let text = format!("{output:?}");
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert!(
        text.contains("Good.php") && text.contains("broken"),
        "{text}"
    );
}

fn lint_many(script: &'static str, files: usize) -> (serde_json::Value, usize) {
    let project = Project::new(&Tool { script, ..MAGO }, 1);
    for name in 0..files {
        write(&project.dir.path().join(format!("N{name}.php")), "<?php\n");
    }
    let output = project.rasp(&["lint", "--output-format", "json", "."]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let report = serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("{error}"));
    let log = std::fs::read_to_string(project.tools.path().join("tool.log"));
    (report, log.map_or(0, |log| log.lines().count()))
}

#[test]
fn a_tool_that_always_hangs_is_given_up_soon() {
    let (report, calls) = lint_many("echo run >> \"$0.log\"\nsleep 600\n", 200);
    assert!((1..=40).contains(&calls), "{calls} calls: {report}");
    assert_eq!(report["summary"]["complete"], false, "{report}");
    let failed = report["failed"].to_string();
    assert!(failed.contains(" timed out after "), "{report}");
}

#[test]
fn files_that_crash_a_tool_do_not_hide_the_others() {
    let script = r#"
case "$*" in *N3.php*|*N7.php*|*N12.php*) kill -9 $$ ;; esac
echo '{"issues":[]}'
"#;
    let (report, _) = lint_many(script, 40);
    assert_eq!(report["filesChecked"], 39, "{report}");
    let mut failed: Vec<&str> = report["failed"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|failure| failure["message"].as_str())
        .collect();
    failed.sort_unstable();
    let expected = ["N12", "N3", "N7"]
        .map(|name| format!("mago could not lint {name}.php: killed by signal 9"));
    assert_eq!(failed, expected, "{report}");
}

#[test]
fn a_batch_that_failed_is_not_cached_as_clean() {
    let names: Vec<String> = (0..300).map(|name| format!("N{name:03}.java")).collect();
    let mut names: Vec<&str> = names.iter().map(String::as_str).collect();
    names.push("Bad.java");
    let lint_with_one_cache = |limit| {
        let project = Project::with_a_broken_file(&PMD, "", &names, limit);
        let cache = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
        [(); 3].map(|()| {
            project
                .command(&["lint", "."])
                .env("RASP_CACHE_DIR", cache.path())
                .env_remove("RASP_NO_CACHE")
                .output()
                .unwrap_or_else(|error| panic!("{error}"))
        })
    };
    let is_stopped = |outputs: &[Output; 3], _| outputs.iter().any(stops_a_quick_file);
    let (_, outputs) = time_limit::enough(3, lint_with_one_cache, is_stopped);
    for (run, output) in outputs.iter().enumerate() {
        let text = String::from_utf8_lossy(&output.stderr);
        assert!(
            text.contains("could not lint Bad.java and 255 more: pmd failed: broken"),
            "{run}: {output:?}"
        );
    }
}

#[test]
fn a_project_that_stops_buf_fails_the_lint() {
    let files = &["a.proto", "buf.yaml"];
    let output = lint_beside_a_broken_file(&BUF, "", files);
    let text = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert!(
        text.lines()
            .any(|line| line.contains("buf.yaml") && line.contains(" timed out after ")),
        "{text}"
    );
}

#[test]
fn a_stopped_tflint_names_its_folder_and_lints_the_other_modules() {
    let files = &["shared/main.tf", "own/main.tf", ".tflint.hcl"];
    let output = lint_beside_a_broken_file(&TFLINT, "", files);
    let text = text_of_both(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert!(
        text.lines()
            .any(|line| line.contains("shared/main.tf") && line.contains(" timed out after ")),
        "{text}"
    );
    assert!(
        text.contains("own/main.tf") && text.contains("tflint/x"),
        "{text}"
    );
}
