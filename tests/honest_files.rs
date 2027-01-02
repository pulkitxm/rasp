use std::path::PathBuf;
use std::process::{Command, Output};

use serde_json::Value;

struct Project {
    dir: tempfile::TempDir,
    cache: tempfile::TempDir,
}

struct Ran {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

impl Ran {
    fn both(&self) -> String {
        format!("{}{}", self.stdout, self.stderr)
    }

    fn json(&self) -> Value {
        serde_json::from_str(&self.stdout)
            .unwrap_or_else(|error| panic!("{error}: {}", self.both()))
    }
}

impl Project {
    fn new(files: &[(&str, &[u8])]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        let project = Self {
            dir,
            cache: tempfile::tempdir().unwrap(),
        };
        for (name, bytes) in files {
            project.write(name, bytes);
        }
        project
    }

    fn root(&self) -> PathBuf {
        self.dir.path().canonicalize().unwrap()
    }

    fn write(&self, name: &str, bytes: &[u8]) {
        let path = self.dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        _ = command
            .args(args)
            .current_dir(self.root())
            .env("RASP_CACHE_DIR", self.cache.path())
            .env_remove("GITHUB_ACTIONS")
            .env_remove("CI");
        command
    }

    fn rasp(&self, args: &[&str]) -> Ran {
        ran(&self.command(args).output().unwrap())
    }
}

fn ran(output: &Output) -> Ran {
    Ran {
        code: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).replace('\r', ""),
        stderr: String::from_utf8_lossy(&output.stderr).replace('\r', ""),
    }
}

const BROKEN_SQL: [(&str, &str); 4] = [
    ("start.sql", "select from where ((;\nselect a from b;\n"),
    (
        "middle.sql",
        "select a from b;\nselect from where ((;\nselect c from d;\n",
    ),
    ("end.sql", "select a from b;\nselect from where ((;"),
    (
        "crlf.sql",
        "\u{feff}select a from b;\r\nselect from where ((;\r\n",
    ),
];

#[test]
fn sql_that_cannot_be_parsed_fails_the_check_and_fmt() {
    let files: Vec<(&str, &[u8])> = BROKEN_SQL
        .iter()
        .map(|(name, text)| (*name, text.as_bytes()))
        .chain([(".sqruff", &b"[sqruff]\ndialect = postgres\n"[..])])
        .collect();
    let project = Project::new(&files);
    let ran = project.rasp(&["fmt", "--check"]);
    assert_eq!(ran.code, Some(2), "{}", ran.both());
    for (name, _) in BROKEN_SQL {
        assert!(
            ran.stdout.lines().any(|line| {
                line.starts_with(&format!("failed {name}")) && line.contains("could not be parsed")
            }),
            "{name}: {}",
            ran.both()
        );
    }
    let ran = project.rasp(&["fmt"]);
    assert_eq!(ran.code, Some(2), "{}", ran.both());
    assert!(ran.stdout.contains("4 files skipped"), "{}", ran.both());
    assert!(!ran.stdout.contains('\u{2713}'), "{}", ran.both());
    for (name, text) in BROKEN_SQL {
        assert_eq!(
            std::fs::read(project.root().join(name)).unwrap(),
            text.as_bytes()
        );
    }
}

#[test]
fn sql_with_an_unclosed_bracket_fails_without_a_dialect_too() {
    let project = Project::new(&[("bad.sql", b"select from where ((;\n")]);
    let ran = project.rasp(&["fmt", "--check", "--output-format", "json"]);
    assert_eq!(ran.code, Some(2), "{}", ran.both());
    assert_eq!(
        ran.json()["diagnostics"][0]["code"],
        "failed-to-format",
        "{}",
        ran.stdout
    );
    assert!(
        ran.stderr
            .contains("error: bad.sql: the file could not be parsed: "),
        "{}",
        ran.stderr
    );
}

#[test]
fn a_byte_order_mark_does_not_keep_sql_from_being_formatted() {
    let project = Project::new(&[("bom.sql", "\u{feff}SELECT a  FROM b;\n".as_bytes())]);
    let ran = project.rasp(&["fmt"]);
    assert_eq!(ran.code, Some(0), "{}", ran.both());
    let text = std::fs::read_to_string(project.root().join("bom.sql")).unwrap();
    assert_eq!(text, "\u{feff}SELECT a FROM b;\n");
    assert_eq!(project.rasp(&["fmt", "--check"]).code, Some(0));
}

#[test]
fn sql_of_another_dialect_is_named_and_fails_the_check_and_fmt() {
    let text =
        b"CREATE FUNCTION f() RETURNS trigger AS $$ BEGIN RETURN NEW; END; $$ LANGUAGE plpgsql;\n";
    let project = Project::new(&[
        ("pg.sql", text),
        ("good.sql", b"SELECT a FROM b;\n"),
        (".sqruff", b"[sqruff]\ndialect = ansi\n"),
    ]);
    for _ in 0..2 {
        let ran = project.rasp(&["fmt"]);
        assert_eq!(ran.code, Some(2), "{}", ran.both());
        assert!(
            ran.stderr
                .contains("warning: pg.sql could not be parsed as ansi SQL at line 1"),
            "{}",
            ran.stderr
        );
        assert!(ran.stdout.contains("1 file skipped"), "{}", ran.stdout);
        let ran = project.rasp(&["fmt", "--check"]);
        assert_eq!(ran.code, Some(2), "{}", ran.both());
    }
    let json = project
        .rasp(&["fmt", "--check", "--output-format", "json"])
        .json();
    assert_eq!(json["skipped"], serde_json::json!([]), "{json}");
    assert_eq!(json["diagnostics"][0]["code"], "failed-to-format", "{json}");
    project.write(".sqruff", b"[sqruff]\ndialect = postgres\n");
    let ran = project.rasp(&["fmt"]);
    assert_eq!(ran.code, Some(0), "{}", ran.both());
    assert!(!ran.stdout.contains("skipped"), "{}", ran.both());
}

#[test]
fn a_named_file_without_a_formatter_is_never_passed_over_in_silence() {
    let project = Project::new(&[
        ("Dockerfile", b"FROM alpine:3\n"),
        ("package-lock.json", b"{}\n"),
    ]);
    let ran = project.rasp(&["fmt", "--check", "Dockerfile"]);
    assert_eq!(ran.code, Some(2), "{}", ran.both());
    assert!(
        ran.stdout.contains("rasp has no formatter for it"),
        "{}",
        ran.both()
    );
    for (args, reason) in [
        (
            ["fmt", "--check", "--ignore-unknown", "Dockerfile"].as_slice(),
            "Dockerfile has no formatter in rasp",
        ),
        (
            ["fmt", "--check", "package-lock.json"].as_slice(),
            "package-lock.json is left out by its name (lock file)",
        ),
    ] {
        let ran = project.rasp(args);
        assert_eq!(ran.code, Some(0), "{}", ran.both());
        assert!(
            ran.stderr
                .contains(&format!("warning: {reason}, so it was left unformatted")),
            "{}",
            ran.both()
        );
        assert!(ran.stdout.contains("1 file skipped"), "{}", ran.both());
    }
}

#[test]
fn a_language_without_its_runtime_is_checked_all_the_same() {
    let project = Project::new(&[("b.kt", b"val a=1\n"), ("c.dart", b"var a=1;\n")]);
    let ran = ran(&project
        .command(&["fmt", "--check"])
        .env("PATH", "")
        .env("HOME", project.root())
        .env_remove("JAVA_HOME")
        .env_remove("RASP_JAVA")
        .env_remove("RASP_DART")
        .output()
        .unwrap());
    for said in [
        "would reformat b.kt",
        "would reformat c.dart",
        "2 files need formatting",
    ] {
        assert!(ran.stdout.contains(said), "{said}: {}", ran.both());
    }
    assert_eq!(ran.code, Some(1), "{}", ran.both());
}

#[test]
fn valid_sql_that_sqruff_cannot_parse_is_named_and_fails_the_check_and_fmt() {
    let project = Project::new(&[
        (
            "jt.sql",
            b"SELECT jt.* FROM j, JSON_TABLE(js, '$.a[*]' COLUMNS (id FOR ORDINALITY)) AS jt;\n",
        ),
        (".sqruff", b"[sqruff]\ndialect = postgres\n"),
    ]);
    let ran = project.rasp(&["fmt"]);
    assert_eq!(ran.code, Some(2), "{}", ran.both());
    assert!(
        ran.stderr
            .contains("warning: jt.sql could not be parsed as postgres SQL at line 1"),
        "{}",
        ran.stderr
    );
    assert!(ran.stdout.contains("1 file skipped"), "{}", ran.stdout);
    assert_eq!(project.rasp(&["fmt", "--check"]).code, Some(2));
}

#[test]
fn many_files_skipped_for_the_same_kind_of_reason_share_one_warning() {
    let project = Project::new(&[(".sqruff", b"[sqruff]\ndialect = ansi\n")]);
    for n in 0..12 {
        let pad = "\n".repeat(n);
        project.write(
            &format!("m{n}.sql"),
            format!("SELECT 1;\n{pad}CREATE FUNCTION f() RETURNS trigger AS $$ BEGIN RETURN NEW; END; $$ LANGUAGE plpgsql;\n").as_bytes(),
        );
    }
    let ran = project.rasp(&["fmt"]);
    assert_eq!(
        ran.stderr
            .matches("could not be parsed as ansi SQL")
            .count(),
        1,
        "{}",
        ran.stderr
    );
    assert!(ran.stderr.contains("11 more files"), "{}", ran.stderr);
    assert!(ran.stdout.contains("12 files skipped"), "{}", ran.stdout);
}

#[test]
fn a_file_over_the_budget_is_counted_as_skipped_when_the_rule_is_off() {
    let mut text = b"<<<<<<< a\n".to_vec();
    text.resize(11 * 1024 * 1024, b' ');
    let project = Project::new(&[
        ("big.js", &text),
        ("ok.txt", b"fine\n"),
        ("rasp.toml", b"[rules]\nmax-file-size = \"off\"\n"),
    ]);
    let json = project.rasp(&["check", "--format", "json"]).json();
    assert_eq!(json["skipped"][0]["path"], "big.js", "{json}");
    assert_eq!(
        json["skipped"][0]["reason"], "over the size limit",
        "{json}"
    );
}

#[test]
fn files_that_the_project_leaves_out_of_formatting_are_counted() {
    let project = Project::new(&[
        ("biome.json", b"{}\n"),
        ("a.md", b"# a\n"),
        ("b.js", b"let b;\n"),
        ("package-lock.json", b"{}\n"),
    ]);
    let ran = project.rasp(&["fmt", "--check"]);
    assert!(ran.stdout.contains("2 files skipped"), "{}", ran.both());
    let project = Project::new(&[("a.js", b"let  a\n"), (".prettierignore", b"a.js\n")]);
    let ran = project.rasp(&["fmt", "--check", "a.js"]);
    assert_eq!(ran.code, Some(0), "{}", ran.both());
    assert!(
        ran.stderr
            .contains("warning: a.js is listed in an ignore file, so it was left unformatted"),
        "{}",
        ran.both()
    );
}

#[cfg(feature = "python")]
#[test]
fn a_named_python_file_of_any_kind_is_not_called_skipped() {
    let notebook = br#"{"cells": [], "metadata": {}, "nbformat": 4, "nbformat_minor": 5}"#;
    let project = Project::new(&[
        ("nb.ipynb", notebook),
        ("tool", b"#!/usr/bin/env python3\nx = 1\n"),
        ("w.pyw", b"x = 1\n"),
    ]);
    for name in ["nb.ipynb", "tool", "w.pyw"] {
        let ran = project.rasp(&["fmt", "--check", name]);
        assert!(!ran.both().contains("skipped"), "{name}: {}", ran.both());
        assert!(
            !ran.both().contains("no formatter"),
            "{name}: {}",
            ran.both()
        );
    }
}

const MIXED: &[(&str, &[u8])] = &[
    ("ok.txt", b"fine\n"),
    ("null.ts", b"\0\n"),
    ("blob", b"a\0b"),
    ("logo.png", b"\x89PNG"),
    ("app.min.js", b"x\n"),
    ("yarn.lock", b"\n"),
];

#[cfg(all(unix, feature = "python"))]
#[test]
fn a_python_link_that_leads_to_no_file_does_not_fail_lint() {
    let project = Project::new(&[
        ("a.py", b"a = 1\n"),
        ("ruff.toml", b"[lint]\nselect = [\"F401\"]\n"),
    ]);
    std::os::unix::fs::symlink("gone.py", project.root().join("dangling.py")).unwrap();
    std::os::unix::fs::symlink("a.py/gone.py", project.root().join("inside.py")).unwrap();
    std::fs::create_dir_all(project.root().join("package")).unwrap();
    std::os::unix::fs::symlink("package", project.root().join("plugin.py")).unwrap();
    for args in [&["lint"][..], &["lint", "--fix"], &["lint", "--fix-only"]] {
        let ran = project.rasp(args);
        assert_eq!(ran.code, Some(0), "{args:?} {}", ran.both());
    }
}

#[test]
fn check_counts_what_it_did_not_read_in_every_format_and_on_every_run() {
    let project = Project::new(MIXED);
    for _ in 0..2 {
        let ran = project.rasp(&["check"]);
        assert_eq!(ran.code, Some(0), "{}", ran.both());
        assert!(ran.stdout.contains("Checked 1 file in"), "{}", ran.stdout);
        assert!(
            ran.stdout.contains(
                "Skipped 5 files: 2 binary, 1 contains a NUL byte, 1 lock file, 1 minified"
            ),
            "{}",
            ran.stdout
        );
        let json = project.rasp(&["check", "--format", "json"]).json();
        assert_eq!(json["filesChecked"], 1, "{json}");
        let named: Vec<&str> = json["skipped"]
            .as_array()
            .unwrap()
            .iter()
            .map(|file| file["path"].as_str().unwrap())
            .collect();
        assert_eq!(
            named,
            ["app.min.js", "blob", "logo.png", "null.ts", "yarn.lock"]
        );
        let sarif = project.rasp(&["check", "--format", "sarif"]).json();
        let notes = &sarif["runs"][0]["invocations"][0]["toolExecutionNotifications"];
        assert_eq!(notes.as_array().unwrap().len(), 5, "{sarif}");
        assert_eq!(notes[0]["level"], "note", "{sarif}");
        let compact = project.rasp(&["check", "--format", "compact"]);
        assert!(
            compact.stdout.contains("5 files skipped"),
            "{}",
            compact.stdout
        );
        let github = project.rasp(&["check", "--format", "github"]);
        assert!(
            github.stdout.contains("Skipped 5 files"),
            "{}",
            github.stdout
        );
        let junit = project.rasp(&["check", "--format", "junit"]);
        assert!(junit.stdout.contains(r#"skipped="5""#), "{}", junit.stdout);
    }
}

#[cfg(unix)]
mod closed {
    use std::io::Write as _;
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::Path;

    use super::*;

    fn close(path: &Path) -> bool {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o000)).unwrap();
        let closed = std::fs::File::open(path).is_err() && std::fs::read_dir(path).is_err();
        if !closed {
            drop(writeln!(
                std::io::stderr(),
                "skipped: this user can read {}",
                path.display()
            ));
        }
        closed
    }

    fn open(path: &Path) {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn a_document_that_cannot_be_read_may_name_a_schema_so_it_is_told() {
        let project = Project::new(&[
            ("s.json", b"{\"type\": \"object\"}\n"),
            ("a.json", b"{\"$schema\": \"./s.json\"}\n"),
            ("in/b.json", b"{\"$schema\": \"../s.json\", \"c\": \n"),
        ]);
        let root = project.root();
        let (file, folder) = (root.join("a.json"), root.join("in"));
        if !close(&file) {
            return;
        }
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o400)).unwrap();
        let ran = project.rasp(&["schema", "validate"]);
        open(&file);
        open(&folder);
        assert_eq!(ran.code, Some(2), "{}", ran.both());
        for name in ["a.json", "in/b.json"] {
            let told = format!("cannot read {name}: permission denied; make it readable");
            assert!(ran.stderr.contains(&told), "{}", ran.both());
        }
        assert!(!ran.both().contains("no problems"), "{}", ran.both());
    }

    #[test]
    fn a_nested_config_that_cannot_be_read_is_told_without_discovery_too() {
        let project = Project::new(&[
            ("rasp.toml", b"[schema]\ndiscover = false\n"),
            ("in/rasp.toml", b"no = such\n"),
        ]);
        let file = project.root().join("in/rasp.toml");
        if !close(&file) {
            return;
        }
        let ran = project.rasp(&["schema", "validate"]);
        open(&file);
        assert_eq!(ran.code, Some(2), "{}", ran.both());
        let told = "cannot read in/rasp.toml: permission denied; make it readable";
        assert!(ran.stderr.contains(told), "{}", ran.both());
    }

    #[test]
    fn a_file_or_folder_that_cannot_be_read_fails_every_command() {
        let project = Project::new(&[
            ("ok.js", b"const a = 1;\n"),
            ("closed.js", b"const b = 1;\n"),
            ("shut/c.js", b"const c = 1;\n"),
        ]);
        let root = project.root();
        let (file, folder) = (root.join("closed.js"), root.join("shut"));
        if !close(&file) || !close(&folder) {
            return;
        }
        let mut wrong = Vec::new();
        for args in [
            &["check"][..],
            &["check"],
            &["check", "--format", "json"],
            &["check", "--format", "sarif"],
            &["check", "--format", "github"],
            &["check", "--format", "gitlab"],
            &["check", "--format", "junit"],
            &["spell"],
            &["spell"],
            &["fmt", "--check"],
            &["fmt", "--check"],
            &["fmt", "--check", "--output-format", "json"],
            &["fmt"],
            &["lint"],
            &["lint", "--output-format", "json"],
            &["lint", "--output-format", "sarif"],
            &["lint", "--output-format", "junit"],
            &["lint", "--output-format", "gitlab"],
        ] {
            let ran = project.rasp(args);
            let text = ran.both();
            if ran.code != Some(2) || !text.contains("closed.js") || !text.contains("shut") {
                wrong.push(format!("{args:?} exit {:?}\n{text}", ran.code));
            }
            if text.contains("no problems") {
                wrong.push(format!("{args:?} says no problems\n{text}"));
            }
        }
        let json = project.rasp(&["check", "--format", "json"]).json();
        let spell = project.rasp(&["spell", "--format", "json"]).json();
        let lint = project.rasp(&["lint", "--output-format", "json"]).json();
        let fmt = project.rasp(&["fmt", "--check"]);
        let reports: Vec<Ran> = [&["loc"][..], &["deadcode", "--no-exit-code"], &["doctor"]]
            .iter()
            .map(|args| project.rasp(args))
            .collect();
        let deadcode = project.rasp(&["deadcode"]);
        let gitlab = project.rasp(&["check", "--format", "gitlab"]).json();
        open(&file);
        open(&folder);
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        for ran in &reports {
            assert_eq!(ran.code, Some(0), "{}", ran.both());
            assert!(
                ran.stderr.contains("warning: cannot read shut: "),
                "{}",
                ran.both()
            );
        }
        assert_eq!(deadcode.code, Some(2), "{}", deadcode.both());
        assert!(
            fmt.stdout.contains("2 files could not be formatted"),
            "{}",
            fmt.both()
        );
        for report in [&json, &spell] {
            assert_eq!(report["filesChecked"], 1, "{report}");
        }
        for report in [&json, &spell] {
            assert_eq!(report["skipped"], serde_json::json!([]), "{report}");
        }
        for report in [&json, &spell, &lint] {
            assert_eq!(report["summary"]["complete"], false, "{report}");
        }
        assert_eq!(json["failed"][0]["problem"], "unread", "{json}");
        assert_eq!(
            json["failed"][0]["message"],
            "cannot read closed.js: permission denied; make it readable, or exclude it"
        );
        assert_eq!(gitlab.as_array().unwrap().len(), 2, "{gitlab}");
        let ran = project.rasp(&["check"]);
        assert_eq!(ran.code, Some(0), "{}", ran.both());
    }

    #[cfg(feature = "python")]
    #[test]
    fn a_closed_python_file_fails_lint_when_its_rule_is_not_selected() {
        let project = Project::new(&[
            ("a.py", b"a = 1\n"),
            ("closed.py", b"b = 1\n"),
            (
                "closed.ipynb",
                br#"{"cells":[],"metadata":{},"nbformat":4,"nbformat_minor":5}"#,
            ),
            ("ruff.toml", b"[lint]\nselect = [\"F401\"]\n"),
        ]);
        let files = ["closed.py", "closed.ipynb"].map(|name| project.root().join(name));
        std::os::unix::fs::symlink("gone.py", project.root().join("dangling.py")).unwrap();
        std::os::unix::fs::symlink("a.py/gone.py", project.root().join("inside.py")).unwrap();
        std::fs::create_dir_all(project.root().join("package")).unwrap();
        std::os::unix::fs::symlink("package", project.root().join("plugin.py")).unwrap();
        let before = project.rasp(&["lint"]);
        if !files.iter().all(|file| close(file)) {
            return;
        }
        let closed: Vec<Ran> = [
            &["lint"][..],
            &["lint", "--no-cache"],
            &["lint", "--fix"],
            &["lint", "--ignore", "E902"],
            &["lint", "--output-format", "json"],
            &["lint", "--output-format", "grouped"],
            &["lint", "--exit-zero"],
            &["lint", "--quiet"],
            &["lint", "--statistics"],
            &["lint", "--diff"],
            &["lint", "--diff", "--exit-zero"],
            &["lint", "--diff", "--quiet"],
            &["lint", "--fix-only"],
            &["lint", "--fix-only", "--exit-zero"],
        ]
        .iter()
        .flat_map(|args| {
            let alone = project.rasp(args);
            if args.contains(&"--statistics") {
                return vec![alone];
            }
            let script = project.root().join("script.sh");
            std::fs::write(&script, "#!/bin/sh\ntrue\n").unwrap();
            let beside_a_script = project.rasp(args);
            std::fs::remove_file(script).unwrap();
            vec![alone, beside_a_script]
        })
        .collect();
        for file in &files {
            open(file);
        }
        assert_eq!(before.code, Some(0), "{}", before.both());
        for ran in closed {
            assert_eq!(ran.code, Some(2), "{}", ran.both());
            assert!(ran.both().contains("closed.py"), "{}", ran.both());
            assert!(ran.both().contains("closed.ipynb"), "{}", ran.both());
            assert!(!ran.both().contains("cache key"), "{}", ran.both());
            assert!(!ran.both().contains("no problems"), "{}", ran.both());
        }
    }

    #[cfg(feature = "python")]
    #[test]
    fn a_closed_python_file_behind_a_link_is_named_once() {
        let project = Project::new(&[("real/a.py", b"a = 1\n"), ("real/closed.py", b"b = 1\n")]);
        std::os::unix::fs::symlink("real", project.root().join("link")).unwrap();
        std::os::unix::fs::symlink("real/a.py/gone.py", project.root().join("gone.py")).unwrap();
        let file = project.root().join("real/closed.py");
        if !close(&file) {
            return;
        }
        let closed =
            [&["lint", "link"][..], &["lint", "--add-noqa", "link"]].map(|args| project.rasp(args));
        open(&file);
        let opened = project.rasp(&["lint"]);
        for closed in closed {
            assert_eq!(closed.code, Some(2), "{}", closed.both());
            let named = closed.both().matches("cannot read").count();
            assert_eq!(named, 1, "{}", closed.both());
        }
        assert_eq!(opened.code, Some(1), "{}", opened.both());
        assert!(opened.both().contains("gone.py"), "{}", opened.both());
    }

    #[cfg(feature = "python")]
    #[test]
    fn a_python_fix_that_cannot_be_written_is_not_called_clean() {
        let project = Project::new(&[
            ("shut/a.py", b"import os\n"),
            ("ruff.toml", b"[lint]\nselect = [\"F401\"]\n"),
        ]);
        let folder = project.root().join("shut");
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o555)).unwrap();
        if std::fs::write(folder.join("probe"), "").is_ok() {
            return;
        }
        let ran = [
            &["lint", "--fix"][..],
            &["lint", "--fix", "shut"],
            &["lint", "--fix", "--exit-zero"],
            &["lint", "--fix", "--statistics"],
            &["lint", "--fix", "--output-format", "grouped"],
            &["lint", "--fix-only"],
            &["lint", "--fix-only", "--quiet"],
            &["lint", "--add-noqa"],
        ]
        .map(|args| project.rasp(args));
        open(&folder);
        for ran in ran {
            assert_eq!(ran.code, Some(2), "{}", ran.both());
            assert!(ran.both().contains("cannot write"), "{}", ran.both());
            assert!(ran.both().contains("a.py"), "{}", ran.both());
            assert!(!ran.both().contains("no problems"), "{}", ran.both());
        }
    }

    #[test]
    fn a_closed_folder_outside_the_run_does_not_fail_it() {
        let excludes = ["data", "data/**", "**/data"];
        let configs = excludes.map(|glob| format!("[files]\nexclude = [\"{glob}\"]\n"));
        let left_out = configs
            .iter()
            .map(|config| ("rasp.toml", config.as_str()))
            .chain([(".raspignore", "data/\n")]);
        let mut wrong = Vec::new();
        for (name, text) in left_out {
            let project = Project::new(&[
                ("ok.js", b"const a = 1;\n"),
                ("data/x.js", b"\n"),
                (name, text.as_bytes()),
            ]);
            let folder = project.root().join("data");
            if !close(&folder) {
                return;
            }
            for args in [&["check"][..], &["spell"], &["fmt", "--check"], &["lint"]] {
                let ran = project.rasp(args);
                if ran.code != Some(0) || ran.both().contains("data") {
                    wrong.push(format!("{text} {args:?} {:?}\n{}", ran.code, ran.both()));
                }
            }
            open(&folder);
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn a_closed_folder_beside_the_staged_files_does_not_fail_them() {
        let project = Project::new(&[("ok.js", b"const a = 1;\n"), ("data/x.js", b"\n")]);
        std::fs::remove_dir_all(project.root().join(".git")).unwrap();
        for args in [&["init", "-q"][..], &["add", "ok.js"]] {
            let status = Command::new("git")
                .args(args)
                .current_dir(project.root())
                .status()
                .unwrap();
            assert!(status.success());
        }
        let folder = project.root().join("data");
        if !close(&folder) {
            return;
        }
        let ran: Vec<Ran> = [
            &["check", "--staged"][..],
            &["spell", "--staged"],
            &["fmt", "--check", "--staged"],
            &["lint", "--staged"],
        ]
        .iter()
        .map(|args| project.rasp(args))
        .collect();
        open(&folder);
        for ran in ran {
            assert_eq!(ran.code, Some(0), "{}", ran.both());
        }
    }

    #[test]
    fn a_closed_file_that_was_selected_fails_whatever_the_ignore_files_say() {
        let project = Project::new(&[
            (".raspignore", b"fixtures/\n*.gen.js\n"),
            ("sub/.raspignore", b"!keep.gen.js\n"),
            ("sub/keep.gen.js", b"const a = 1;\n"),
            ("fixtures/a.js", b"const a = 1;\n"),
            ("tool", b"#!/usr/bin/env python3\nx = 1\n"),
        ]);
        let files = ["sub/keep.gen.js", "fixtures/a.js", "tool"];
        if !files.iter().all(|name| close(&project.root().join(name))) {
            return;
        }
        let mut wrong = Vec::new();
        for (args, name) in [
            (&["check", "sub"][..], files[0]),
            (&["spell", "sub"], files[0]),
            (&["fmt", "--check", "sub"], files[0]),
            (&["check", "fixtures/a.js"], files[1]),
            (&["spell", "fixtures/a.js"], files[1]),
            (&["check", "tool"], files[2]),
            (&["fmt", "--check", "tool"], files[2]),
        ] {
            let ran = project.rasp(args);
            let text = ran.both();
            if ran.code != Some(2) || !text.contains(name) || text.contains("no problems") {
                wrong.push(format!("{args:?} exit {:?}\n{text}", ran.code));
            }
        }
        for name in files {
            open(&project.root().join(name));
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn a_closed_folder_is_named_by_the_schema_check_and_the_audit_of_a_folder() {
        let project = Project::new(&[
            ("package.json", b"{ \"workspaces\": [\"*\"] }\n"),
            ("schema.json", b"{}\n"),
            ("a.json", b"{ \"$schema\": \"./schema.json\" }\n"),
            (
                "index.html",
                b"<!doctype html><html lang=\"en\"><title>a</title>\n",
            ),
            ("shut/b.json", b"{ \"$schema\": \"../gone.json\" }\n"),
        ]);
        let folder = project.root().join("shut");
        if !close(&folder) {
            return;
        }
        let validate = project.rasp(&["schema", "validate"]);
        let audit = project.rasp(&["audit", "web", "--static-only", "."]);
        let workspaces = project.rasp(&["workspaces"]);
        open(&folder);
        for ran in [validate, audit] {
            assert_eq!(ran.code, Some(2), "{}", ran.both());
            assert!(ran.stderr.contains("shut"), "{}", ran.both());
        }
        assert_eq!(workspaces.code, Some(0), "{}", workspaces.both());
    }

    #[test]
    fn translations_are_not_merged_while_one_of_their_folders_is_closed() {
        let project = Project::new(&[
            ("words/a.json", b"{ \"a\": \"A\" }\n"),
            ("words/shut/b.json", b"{ \"b\": \"B\" }\n"),
        ]);
        let folder = project.root().join("words/shut");
        if !close(&folder) {
            return;
        }
        let merge = project.rasp(&["i18n", "merge", "words"]);
        open(&folder);
        assert_eq!(merge.code, Some(2), "{}", merge.both());
        assert!(merge.stderr.contains("shut"), "{}", merge.both());
        assert!(!project.root().join("words.json").exists());
    }

    #[test]
    fn translations_are_merged_below_a_list_with_a_line_that_is_no_pattern() {
        let project = Project::new(&[
            (".gitignore", b"[z-a]\nold.json\n"),
            ("words/.gitignore", b"{a\n"),
            ("words/a.json", b"{ \"a\": \"A\" }\n"),
            ("words/old.json", b"{ \"b\": \"B\" }\n"),
        ]);
        let merge = project.rasp(&["i18n", "merge", "words"]);
        assert_eq!(merge.code, Some(0), "{}", merge.both());
        let merged = std::fs::read_to_string(project.root().join("words.json")).unwrap();
        assert!(merged.contains("\"A\""), "{merged}");
        assert!(!merged.contains("\"B\""), "{merged}");
    }

    #[test]
    fn only_a_command_that_judges_the_files_fails_for_a_closed_folder() {
        let project = Project::new(&[
            ("messages/en.json", b"{ \"a\": \"A\" }\n"),
            ("src/a.tsx", b"export const A = 1;\n"),
            ("src/shut/b.tsx", b"export const B = 1;\n"),
        ]);
        let folder = project.root().join("src/shut");
        if !close(&folder) {
            return;
        }
        let extract = project.rasp(&["i18n", "extract"]);
        let deadcode = project.rasp(&["deadcode", "--no-exit-code"]);
        let check = project.rasp(&["check"]);
        open(&folder);
        for ran in [extract, deadcode] {
            assert_eq!(ran.code, Some(0), "{}", ran.both());
            assert!(
                ran.stderr.contains("warning: cannot read"),
                "{}",
                ran.both()
            );
        }
        assert_eq!(check.code, Some(2), "{}", check.both());
    }

    #[test]
    fn deadcode_removes_nothing_when_code_that_may_use_it_is_closed() {
        let script = Project::new(&[
            (
                "package.json",
                br#"{ "name": "a", "main": "a.js", "dependencies": { "left-pad": "1" } }"#,
            ),
            (
                "a.js",
                b"import \"./b.js\";\nimport { k } from \"./d.js\";\nk();\n",
            ),
            (
                "b.js",
                b"import { d } from \"./d.js\";\nimport \"left-pad\";\nd();\n",
            ),
            ("d.js", b"export const d = () => 1;\nexport const k = d;\n"),
        ]);
        let rust = Project::new(&[
            (
                "Cargo.toml",
                b"[package]\nname = \"a\"\nversion = \"0.1.0\"\n\n[dependencies]\nserde = \"1\"\n",
            ),
            ("src/main.rs", b"mod b;\nfn main() {}\n"),
            ("src/b.rs", b"use serde::de::IgnoredAny;\n"),
        ]);
        for (project, closed, kept) in [
            (&script, "b.js", ["package.json", "d.js"]),
            (&rust, "src/b.rs", ["Cargo.toml", "src/main.rs"]),
        ] {
            let file = project.root().join(closed);
            let read = || kept.map(|name| std::fs::read(project.root().join(name)).unwrap());
            let before = read();
            if !close(&file) {
                return;
            }
            let ran = project.rasp(&["deadcode", "--fix"]);
            let json = project.rasp(&["deadcode", "--reporter", "json"]);
            open(&file);
            assert_eq!(ran.code, Some(2), "{}", ran.both());
            assert!(
                ran.stderr.contains("removed nothing from "),
                "{}",
                ran.both()
            );
            assert_eq!(read(), before, "{}", ran.both());
            assert_eq!(json.code, Some(2), "{}", json.both());
            assert!(
                json.json()["failed"][0].as_str().unwrap().contains(closed),
                "{}",
                json.both()
            );
        }
    }

    #[test]
    fn deadcode_keeps_what_a_crate_with_closed_code_may_use() {
        let manifest = |name: &str| {
            format!(
                "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n\n[dependencies]\nserde = \"1\"\n"
            )
        };
        for is_shared in [false, true] {
            let (one, two) = (manifest("a"), manifest("b"));
            let project = Project::new(&[
                ("a/Cargo.toml", one.as_bytes()),
                ("a/src/main.rs", b"fn main() {}\n"),
                ("b/Cargo.toml", two.as_bytes()),
                ("b/src/main.rs", b"mod x;\nfn main() {}\n"),
                ("b/src/x.rs", b"use serde::de::IgnoredAny;\n"),
            ]);
            let [a, b] = ["a/Cargo.toml", "b/Cargo.toml"].map(|name| project.root().join(name));
            if is_shared {
                std::fs::remove_file(&b).unwrap();
                std::fs::hard_link(&a, &b).unwrap();
            }
            let before = std::fs::read(&b).unwrap();
            let closed = project.root().join("b/src/x.rs");
            if !close(&closed) {
                return;
            }
            let ran = project.rasp(&["deadcode", "--fix"]);
            open(&closed);
            assert_eq!(ran.code, Some(2), "{}", ran.both());
            assert_eq!(std::fs::read(&b).unwrap(), before, "{}", ran.both());
            let is_unused = !std::fs::read_to_string(&a).unwrap().contains("serde");
            assert_eq!(is_unused, !is_shared, "{}", ran.both());
        }
    }

    #[test]
    fn a_closed_manifest_or_locale_is_named() {
        let project = Project::new(&[
            ("package.json", br#"{ "name": "a", "main": "a.js" }"#),
            ("a.js", b"console.log(1);\n"),
            ("locales/en.json", b"{ \"a\": \"x\" }\n"),
            ("locales/de.json", b"{}\n"),
        ]);
        let files = ["package.json", "locales/de.json"].map(|name| project.root().join(name));
        if !files.iter().all(|file| close(file)) {
            return;
        }
        let deadcode = project.rasp(&["deadcode"]);
        let i18n = project.rasp(&["i18n", "check", "--format", "json"]);
        for file in &files {
            open(file);
        }
        assert_eq!(deadcode.code, Some(2), "{}", deadcode.both());
        assert!(
            deadcode.stderr.contains("cannot read package.json"),
            "{}",
            deadcode.both()
        );
        assert_eq!(i18n.code, Some(2), "{}", i18n.both());
        assert!(
            i18n.json()["failed"].to_string().contains("de.json"),
            "{}",
            i18n.both()
        );
    }

    #[cfg(feature = "python")]
    #[test]
    fn a_closed_python_file_is_one_failure() {
        let project = Project::new(&[
            ("a.py", b"x = 1\n"),
            ("ok.py", b"x = 1\n"),
            ("ok.js", b"const a = 1;\n"),
        ]);
        let file = project.root().join("a.py");
        if !close(&file) {
            return;
        }
        let text = project.rasp(&["fmt", "--check"]);
        let json = project
            .rasp(&["fmt", "--check", "--output-format", "json"])
            .json();
        open(&file);
        assert_eq!(text.code, Some(2), "{}", text.both());
        assert!(
            text.stdout.contains("1 file could not be formatted"),
            "{}",
            text.both()
        );
        assert_eq!(json["diagnostics"].as_array().unwrap().len(), 1, "{json}");
    }

    #[test]
    fn a_closed_folder_that_git_ignores_is_left_alone() {
        let project = Project::new(&[
            ("ok.js", b"const a = 1;\n"),
            ("data/x", b""),
            (".gitignore", b"data/\n"),
        ]);
        let folder = project.root().join("data");
        if !close(&folder) {
            return;
        }
        let codes: Vec<_> = [&["check"][..], &["spell"], &["fmt", "--check"]]
            .iter()
            .map(|args| project.rasp(args).code)
            .collect();
        open(&folder);
        assert_eq!(codes, [Some(0); 3]);
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_script_whose_name_is_not_utf8_is_linted() {
    use std::os::unix::ffi::OsStrExt as _;
    for ending in ["ts", "jsx", "vue"] {
        let dir = tempfile::tempdir().unwrap();
        let text = if ending == "vue" {
            "<script>\ndebugger;\n</script>\n"
        } else {
            "debugger;\n"
        };
        let name = [b"n\xff.", ending.as_bytes()].concat();
        let name = std::ffi::OsStr::from_bytes(&name);
        std::fs::write(dir.path().join(name), text).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--deny-warnings"])
            .current_dir(dir.path())
            .env("RASP_NO_DAEMON", "1")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&output.stdout);
        assert!(said.contains("no-debugger"), "{ending}: {output:?}");
        assert_eq!(output.status.code(), Some(1), "{ending}: {output:?}");
    }
}

#[cfg(unix)]
#[test]
fn a_config_that_is_a_pipe_ends_the_run_with_its_name() {
    for (name, args) in [
        (".editorconfig", ["fmt", "--check"]),
        (".flake8", ["config", "migrate"]),
        ("rasp.toml", ["check", "."]),
        ("_typos.toml", ["spell", "."]),
        ("pyproject.toml", ["fmt", "--check"]),
    ] {
        let project = Project::new(&[("a.py", b"x = 1\n"), ("b.json", b"{}\n")]);
        let init = Command::new("git")
            .args(["init", "-q"])
            .current_dir(project.root())
            .status();
        assert!(init.unwrap().success());
        let pipe = project.root().join(name);
        nix::unistd::mkfifo(&pipe, nix::sys::stat::Mode::S_IRWXU).unwrap();
        let child = project
            .command(&args)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let (ended, wait) = std::sync::mpsc::channel::<()>();
        let writer = std::thread::spawn(move || {
            let is_late = wait
                .recv_timeout(std::time::Duration::from_secs(40))
                .is_err();
            if is_late {
                std::fs::write(&pipe, "").unwrap();
            }
            is_late
        });
        let run = ran(&child.wait_with_output().unwrap());
        _ = ended.send(());
        assert!(!writer.join().unwrap(), "{args:?} waited for {name}");
        assert_eq!(run.code, Some(2), "{}", run.both());
        assert!(run.both().contains(name), "{}", run.both());
        assert!(run.both().contains("named pipe"), "{}", run.both());
    }
}

#[cfg(unix)]
#[test]
fn a_rasp_toml_behind_a_link_that_leads_nowhere_is_not_passed_over() {
    for name in ["rasp.toml", "pkg/.rasp.toml"] {
        let project = Project::new(&[("pkg/a.json", b"{}\n"), ("pkg/b.py", b"")]);
        let ran = project.rasp(&["check"]);
        assert_eq!(ran.code, Some(0), "{}", ran.both());
        let link = project.root().join(name);
        std::os::unix::fs::symlink("../shared/rasp.toml", &link).unwrap();
        for args in [
            &["check"][..],
            &["check", "pkg/a.json"],
            &["lint"],
            &["fmt", "--check"],
        ] {
            let ran = project.rasp(args);
            assert_eq!(ran.code, Some(2), "{args:?}: {}", ran.both());
            assert!(
                ran.both()
                    .contains("it is a link to ../shared/rasp.toml, which is not there"),
                "{args:?}: {}",
                ran.both()
            );
        }
        std::fs::remove_file(&link).unwrap();
        assert_eq!(project.rasp(&["check"]).code, Some(0));
    }
}

#[cfg(unix)]
#[test]
fn a_good_rasp_toml_with_a_dot_counts_beside_a_link_that_leads_nowhere() {
    let project = Project::new(&[
        (".rasp.toml", b"[files]\nexclude = [\"a.js\"]\n"),
        ("a.js", b"debugger;\n"),
        ("b.js", b"export {};\n"),
    ]);
    std::os::unix::fs::symlink("../shared/rasp.toml", project.root().join("rasp.toml")).unwrap();
    let ran = project.rasp(&["lint"]);
    assert_eq!(ran.code, Some(0), "{}", ran.both());
}

#[cfg(unix)]
#[test]
fn a_current_folder_that_was_removed_is_named_as_the_reason() {
    let project = Project::new(&[]);
    for args in [
        "check",
        "config migrate",
        "hooks install",
        "hooks run pre-commit",
        "watch",
        "ci import",
        "workspaces",
    ] {
        std::fs::create_dir_all(project.root().join("gone")).unwrap();
        let script = format!(
            "cd gone && rmdir ../gone && exec '{}' {args}",
            env!("CARGO_BIN_EXE_rasp")
        );
        let mut command = Command::new("sh");
        _ = command
            .args(["-c", &script])
            .current_dir(project.root())
            .env("RASP_CACHE_DIR", project.cache.path());
        let ran = ran(&command.output().unwrap());
        assert_eq!(ran.code, Some(2), "{args}: {}", ran.both());
        assert!(
            ran.both().contains("cannot find the current folder"),
            "{args}: {}",
            ran.both()
        );
    }
}

#[cfg(unix)]
#[test]
fn a_format_config_behind_a_link_that_leads_nowhere_formats_nothing_in_silence() {
    for name in [
        ".prettierrc",
        ".editorconfig",
        "pkg/.prettierrc.json",
        "biome.json",
    ] {
        let text = "a('x');\n";
        let project = Project::new(&[("pkg/a.js", text.as_bytes())]);
        std::os::unix::fs::symlink("../shared/format", project.root().join(name)).unwrap();
        for args in [&["fmt", "--check"][..], &["fmt"]] {
            let ran = project.rasp(args);
            assert_eq!(ran.code, Some(2), "{name} {args:?}: {}", ran.both());
            assert!(
                ran.both()
                    .contains("it is a link to ../shared/format, which is not there"),
                "{name} {args:?}: {}",
                ran.both()
            );
        }
        let now = std::fs::read_to_string(project.root().join("pkg/a.js")).unwrap();
        assert_eq!(now, text, "{name}");
    }
}

#[cfg(unix)]
#[test]
fn a_config_of_lint_behind_a_link_that_leads_nowhere_is_named() {
    let names = [
        "ruff.toml",
        "pkg/ruff.toml",
        "pyproject.toml",
        ".oxlintrc.json",
        ".raspignore",
        ".rubocop.yml",
        ".sqruff",
    ];
    for name in names {
        let text = "x  =  1\n";
        let project = Project::new(&[("pkg/a.py", text.as_bytes())]);
        std::os::unix::fs::symlink("../shared/rules", project.root().join(name)).unwrap();
        let on_file = [&["lint", "pkg/a.py"][..], &["fmt", "pkg/a.py"]];
        let is_of_ruff = name.ends_with("ruff.toml") || name == "pyproject.toml";
        let on_file = on_file.into_iter().filter(|_| is_of_ruff);
        for args in [&["lint"][..], &["fmt", "--check"]]
            .into_iter()
            .chain(on_file)
        {
            let ran = project.rasp(args);
            assert_eq!(ran.code, Some(2), "{name} {args:?}: {}", ran.both());
            assert!(
                ran.both()
                    .contains("it is a link to ../shared/rules, which is not there"),
                "{name} {args:?}: {}",
                ran.both()
            );
        }
        if is_of_ruff {
            drop(project.rasp(&["fmt"]));
            let now = std::fs::read_to_string(project.root().join("pkg/a.py")).unwrap();
            assert_eq!(now, text, "{name}");
        }
    }
}
