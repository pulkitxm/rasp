#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::{Command, Output};

use rayon::prelude::*;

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
case "$*" in *Slow.rb*) sleep 30 ;; esac
for arg; do
  case "$arg" in
    */corrections.rb) reports="${arg%corrections.rb}corrected" ;;
    --out=*) echo '{"files":[{"path":"Good.rb","offenses":[{"severity":"error","message":"bad","cop_name":"Lint/X","location":{"start_line":1,"start_column":1,"last_line":1,"last_column":2}}]}]}' > "${arg#--out=}" ;;
  esac
done
case "$*" in *--autocorrect*Good.rb*) printf '"%s/Good.rb"\nfixed\n' "$PWD" > "$reports/1" ;; esac
exit 40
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
  *Slow.php*) sleep 30 ;;
  *--only*Good.php*) echo '{"issues":[{"edits":[[{"path":"'"$PWD"'/Good.php","size":10},[{"range":{"start":0,"end":9},"new_text":[102,105,120,101,100],"safety":"safe"}]]]}]}' ;;
  *Good.php*) echo '{"issues":[{"level":"Error","code":"x","message":"bad","annotations":[{"kind":"Primary","span":{"file_id":{"path":"Good.php"},"start":{"line":1,"column":1},"end":{"line":1,"column":2}}}]}]}' ;;
esac
"#,
    settings: "",
    rules: None,
};

const SWIFTLINT: Tool = Tool {
    variable: "RASP_SWIFTLINT",
    extension: "swift",
    script: r#"
case "$*" in
  *Slow.swift*) sleep 30 ;;
  *--fix*Good.swift*) echo fixed > Good.swift ;;
  *) echo '[{"character":1,"file":"Good.swift","line":1,"reason":"bad","rule_id":"x","severity":"Error","type":"X"}]' ;;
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
  *Slow.java*) sleep 30 ;;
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
  *Slow.java*) sleep 30 ;;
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
  *Slow.dart*) sleep 30 ;;
  *Good.dart*) echo "ERROR|LINT|X|$PWD/Good.dart|1|1|1|bad" ;;
esac
"#,
    settings: "",
    rules: None,
};

const BUF: Tool = Tool {
    variable: "RASP_BUF",
    extension: "proto",
    script: "sleep 30\n",
    settings: "",
    rules: None,
};

const SWIFT_FORMAT: Tool = Tool {
    variable: "RASP_SWIFT_FORMAT",
    extension: "swift",
    script: r#"
case "$*" in *Slow.swift*) sleep 30 ;; *) echo fixed ;; esac
"#,
    settings: "",
    rules: None,
};

const SHELLCHECK: Tool = Tool {
    variable: "RASP_SHELLCHECK",
    extension: "sh",
    script: "echo '{\"comments\":[]}'\n",
    settings: "",
    rules: None,
};

const ACTIONLINT: Tool = Tool {
    variable: "RASP_ACTIONLINT",
    extension: "yml",
    script: r#"
case "$*" in
  *Good.yml*) echo '[{"message":"bad","filepath":".github/workflows/Good.yml","line":1,"column":1,"kind":"x","end_column":2}]' ;;
  *) echo '[]' ;;
esac
"#,
    settings: "",
    rules: None,
};

const HADOLINT: Tool = Tool {
    variable: "RASP_HADOLINT",
    extension: "dockerfile",
    script: "echo '[]'\n",
    settings: "",
    rules: None,
};

const TFLINT: Tool = Tool {
    variable: "RASP_TFLINT",
    extension: "tf",
    script: r#"
case "$PWD" in
  */own) echo '{"issues":[{"rule":{"name":"x","severity":"error"},"message":"bad","range":{"filename":"main.tf","start":{"line":1,"column":1},"end":{"line":1,"column":2}}}],"errors":[]}' ;;
  *) sleep 30 ;;
esac
"#,
    settings: "",
    rules: None,
};

const BREAKS: &str =
    r#"case "$PWD/ $*" in *Slow[./]*) sleep 30 ;; *Bad[./]*) echo broken >&2; exit 70 ;; esac"#;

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
    fn new(tool: &Tool) -> Self {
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
            &format!("[limits]\ntimeout = 1\n{}", tool.settings),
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

    fn with_a_broken_file(tool: &Tool, folder: &str, files: &[&str]) -> Self {
        let project = Self::new(tool);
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

fn keeps_the_other_files_findings(tool: &Tool) {
    let output = Project::new(tool).rasp(&["lint", "--output-format", "json", "."]);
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
    let project = Project::new(tool);
    let output = project.rasp(&["lint", "--fix", "."]);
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
fn a_file_that_stops_swiftlint_costs_no_other_file_its_findings() {
    keeps_the_other_files_findings(&SWIFTLINT);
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
fn a_file_that_stops_swiftlint_costs_no_other_file_its_fixes() {
    still_fixes_the_other_files(&SWIFTLINT);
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
    let sources: [(&Tool, &str, &[&str]); 10] = [
        (&RUBOCOP, "", &["Bad.rb", "Good.rb", "Slow.rb"]),
        (&SHELLCHECK, "", &["Bad.sh", "Good.sh", "Slow.sh"]),
        (&SWIFTLINT, "", &["Bad.swift", "Good.swift", "Slow.swift"]),
        (&CHECKSTYLE, "", java),
        (&PMD, "", java),
        (&DART, "", &["Bad.dart", "Good.dart", "Slow.dart"]),
        (
            &ACTIONLINT,
            ".github/workflows",
            &["Bad.yml", "Good.yml", "Slow.yml"],
        ),
        (&MAGO, "", &["Bad.php", "Good.php", "Slow.php"]),
        (&MAGO, "", workspaces),
        (&BUF, "", modules),
    ];
    let wrong: Vec<String> = sources
        .par_iter()
        .filter_map(|(tool, folder, files)| {
            let output = Project::with_a_broken_file(tool, folder, files).rasp(&["lint", "."]);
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
    let workflows = &["Bad.yml", "Good.yml"][..];
    for (tool, folder, files, good) in [
        (
            &ACTIONLINT,
            ".github/workflows",
            workflows,
            ".github/workflows/Good.yml",
        ),
        (
            &MAGO,
            "",
            &["Bad/mago.toml", "Bad/a.php", "Good.php"],
            "Good.php",
        ),
    ] {
        let output = Project::with_a_broken_file(tool, folder, files).rasp(&["lint", "."]);
        let text = format!("{output:?}");
        assert_eq!(output.status.code(), Some(2), "{text}");
        assert!(text.contains(good) && text.contains("broken"), "{text}");
    }
}

#[test]
fn a_batch_that_failed_is_not_cached_as_clean() {
    let names: Vec<String> = (0..300)
        .map(|name| format!("{name:03}.dockerfile"))
        .collect();
    let mut names: Vec<&str> = names.iter().map(String::as_str).collect();
    names.push("Bad.dockerfile");
    let project = Project::with_a_broken_file(&HADOLINT, "", &names);
    let cache = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    for run in 0..3 {
        let output = project
            .command(&["lint", "."])
            .env("RASP_CACHE_DIR", cache.path())
            .env_remove("RASP_NO_CACHE")
            .output()
            .unwrap_or_else(|error| panic!("{error}"));
        let text = String::from_utf8_lossy(&output.stderr);
        assert!(
            text.contains("more: hadolint failed: broken"),
            "{run}: {output:?}"
        );
    }
}

#[test]
fn a_project_that_stops_buf_fails_the_lint() {
    let files = &["a.proto", "buf.yaml"];
    let output = Project::with_a_broken_file(&BUF, "", files).rasp(&["lint", "."]);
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
    let output = Project::with_a_broken_file(&TFLINT, "", files).rasp(&["lint", "."]);
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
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

#[test]
fn a_file_that_stops_swift_format_fails_the_run_alone() {
    let project = Project::new(&SWIFT_FORMAT);
    let output = project.rasp(&["fmt", "."]);
    let text = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert!(text.contains("failed Slow.swift"), "{text}");
    let good = std::fs::read_to_string(project.dir.path().join("Good.swift"));
    assert_eq!(good.unwrap_or_default(), "fixed\n", "{text}");
}
