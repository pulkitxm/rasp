use std::os::unix::fs::PermissionsExt as _;
use std::process::Command;

use crate::run::{Project, Ran, names, run};

fn project(files: &[(&str, &[u8])]) -> Project {
    let project = Project::new();
    for (name, bytes) in files {
        project.write(name, bytes);
    }
    project
}

fn stand_in(project: &Project, name: &str, body: &str) {
    let path = project.tools.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn rasp(project: &Project, args: &[&str]) -> Ran {
    run(&mut project.command(args, None))
}

fn pipe(project: &Project, name: &str) {
    let path = project.root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    assert!(Command::new("mkfifo").arg(path).status().unwrap().success());
}

fn assert_named(ran: &Ran, word: &str) {
    assert!(names(&ran.text(), word), "{word}: {ran:?}");
}

fn assert_refused(ran: &Ran, word: &str) {
    assert!(
        !matches!(ran.code, Some(0 | crate::run::STUCK_CODE)),
        "{ran:?}"
    );
    assert_named(ran, word);
}

#[test]
fn a_skipped_file_is_named_when_nothing_else_is_wrong() {
    let project = project(&[("part.py", b"X = 1\n\0\n")]);
    for args in [
        ["check"].as_slice(),
        &["check", "--format", "github"],
        &["spell"],
    ] {
        assert_named(&rasp(&project, args), "part.py");
    }
}

#[test]
fn a_named_pipe_holds_no_command_up() {
    let project = project(&[
        (
            "package.json",
            b"{ \"name\": \"web\", \"main\": \"index.js\" }\n",
        ),
        ("index.js", b"console.log(1);\n"),
        (
            "pyproject.toml",
            b"[project]\nname = \"app\"\nversion = \"1\"\n",
        ),
        ("main.py", b"print(1)\n"),
        ("locales/en.json", b"{ \"title\": \"Title\" }\n"),
        (
            "rasp.toml",
            b"[[schema.mappings]]\nfiles = [\"services/*\"]\nschema = \"schema.json\"\n",
        ),
        ("schema.json", b"{ \"type\": \"object\" }\n"),
    ]);
    for name in [
        "extra.js",
        "extra.py",
        "locales/de.json",
        "services/first.json",
    ] {
        pipe(&project, name);
    }
    for args in [
        ["deadcode"].as_slice(),
        &["i18n", "check"],
        &["schema", "validate"],
    ] {
        assert_ne!(
            rasp(&project, args).code,
            Some(crate::run::STUCK_CODE),
            "{args:?}"
        );
    }
    let named = rasp(&project, &["schema", "validate", "services/first.json"]);
    assert_refused(&named, "services/first.json");
}

#[test]
fn the_static_audit_names_a_page_that_it_cannot_read() {
    let project = project(&[("rasp.toml", b"[audit.web]\ndir = \"dist\"\n")]);
    pipe(&project, "dist/pipe.html");
    std::os::unix::fs::symlink("nowhere", project.root.join("dist/link.html")).unwrap();
    let ran = rasp(&project, &["audit", "web", "--static-only"]);
    assert_refused(&ran, "dist/pipe.html");
    assert_refused(&ran, "dist/link.html");
}

#[test]
fn a_project_that_asks_for_another_tflint_is_told() {
    let main = b"terraform {\n  required_version = \">= 1.0\"\n}\n";
    for (wanted, code) in [(">= 99", Some(2)), ("~> 0.66.0", Some(0))] {
        let config = format!("tflint {{\n  required_version = \"{wanted}\"\n}}\n");
        let project = project(&[("main.tf", main), (".tflint.hcl", config.as_bytes())]);
        let ran = rasp(&project, &["lint"]);
        assert_eq!(ran.code, code, "{ran:?}");
        assert_eq!(
            names(&ran.text(), ".tflint.hcl"),
            code == Some(2),
            "{ran:?}"
        );
    }
}

#[test]
fn shellcheck_that_fails_without_a_comment_is_told() {
    let project = project(&[("run.sh", b"#!/bin/sh\necho a\n")]);
    stand_in(&project, "shellcheck", "echo '{\"comments\":[]}'; exit 1");
    assert_refused(&rasp(&project, &["lint"]), "shellcheck");
}

#[test]
fn mago_that_says_nothing_is_told() {
    let project = project(&[("index.php", b"<?php\n\n$a = 1;\n")]);
    stand_in(&project, "mago", "exit 0");
    assert_refused(&rasp(&project, &["lint"]), "mago");
    stand_in(&project, "mago", "echo 'No files found to lint.' >&2");
    let ran = rasp(&project, &["lint", "index.php"]);
    assert_named(&ran, "mago");
}

#[test]
fn clang_tidy_that_prints_no_report_is_told() {
    let project = project(&[("main.c", b"int a;\n")]);
    stand_in(&project, "clang-tidy", "echo 'this is no result'");
    assert_refused(&rasp(&project, &["lint"]), "clang-tidy");
}

#[test]
fn dart_that_prints_no_report_is_told() {
    let project = project(&[
        ("pubspec.yaml", b"name: part\nenvironment:\n  sdk: ^3.0.0\n"),
        ("lib/part.dart", b"int a = 1;\n"),
    ]);
    for printed in [
        "this is no result",
        "WARNING|STATIC_WARNING|MARKED|/part.da",
    ] {
        stand_in(&project, "dart", &format!("echo '{printed}'"));
        assert_refused(&rasp(&project, &["lint"]), "dart");
    }
}

#[test]
fn google_java_format_that_prints_something_is_told() {
    let project = project(&[("Main.java", b"class Main {}\n")]);
    stand_in(&project, "google-java-format", "echo 'this is no result'");
    assert_refused(&rasp(&project, &["fmt", "--check"]), "google-java-format");
}

#[test]
fn ktlint_that_fails_with_an_empty_report_is_told() {
    let project = project(&[("Main.kt", b"val a = 1\n")]);
    let body = r#"case " $* " in
*" -version "*) echo 'openjdk version "21.0.1"' >&2; exit 0;;
esac
for arg in "$@"; do
  case "$arg" in
  --reporter=json,output=*) echo '[]' > "${arg#*output=}";;
  esac
done
exit 1"#;
    stand_in(&project, "java", body);
    assert_refused(&rasp(&project, &["lint"]), "ktlint");
}

#[test]
fn a_file_that_checkstyle_leaves_out_is_named() {
    let project = project(&[
        ("Main.java", b"class Main {}\n"),
        ("Other.java", b"class Other {}\n"),
    ]);
    let body = "echo \"<?xml version='1.0'?>\n<checkstyle version='14.5.0'>\n<file name='$PWD/Other.java'>\n</file>\n</checkstyle>\"";
    stand_in(&project, "java", body);
    assert_named(&rasp(&project, &["lint"]), "Main.java");
}

#[test]
fn a_report_of_pmd_without_files_is_told() {
    let project = project(&[
        ("Main.java", b"class Main {}\n"),
        ("rasp.toml", b"[lint.java]\nengine = \"pmd\"\n"),
    ]);
    stand_in(&project, "java", "echo '{\"formatVersion\":0}'");
    assert_refused(&rasp(&project, &["lint"]), "pmd");
}

#[test]
fn a_report_of_a_tflint_plugin_without_issues_is_told() {
    let project = project(&[
        (
            "main.tf",
            b"terraform {\n  required_version = \">= 1.0\"\n}\n",
        ),
        (".tflint.hcl", b"plugin \"aws\" {\n  enabled = true\n}\n"),
    ]);
    stand_in(&project, "tflint", "echo '{\"errors\":[]}'");
    assert_refused(&rasp(&project, &["lint"]), "tflint");
}

#[test]
fn a_line_of_a_catalog_that_is_no_entry_is_told() {
    let project = project(&[
        ("po/en.po", b"msgid \"Title\"\nmsgstr \"Title\"\n"),
        (
            "po/de.po",
            b"msgid \"Title\"\nmsgstr \"Titel\"\n\nmsgid \"Body\nmsgstr\n",
        ),
    ]);
    assert_refused(&rasp(&project, &["i18n", "check"]), "po/de.po");
}

#[test]
fn a_source_with_a_zero_byte_is_named() {
    let project = project(&[("Dockerfile", b"FROM debian:12\n\0\n")]);
    for command in ["check", "spell"] {
        assert_named(&rasp(&project, &[command]), "Dockerfile");
    }
}

#[test]
fn a_named_file_that_the_settings_leave_out_is_told() {
    let project = project(&[
        ("rasp.toml", b"[files]\nexclude = [\"part.py\"]\n"),
        ("part.py", b"X = 1\n"),
    ]);
    for command in ["check", "spell"] {
        assert_named(&rasp(&project, &[command, "part.py"]), "part.py");
    }
    project.write("outside/main.go", "package main\n");
    let ran = rasp(&project, &["lint", "outside/main.go"]);
    assert_named(&ran, "outside/main.go");
}

#[cfg(target_os = "linux")]
#[test]
fn ci_ends_when_no_thread_is_left_for_a_task() {
    let project = project(&[("part.py", b"X = 1\n")]);
    for quarters in 2..16 {
        let limit = format!("ulimit -v {}", quarters * (1 << 18));
        let mut command = project.command(&["ci"], Some(&limit));
        let ran = run(command.env("RUST_MIN_STACK", (1 << 28).to_string()));
        assert_ne!(ran.code, Some(crate::run::STUCK_CODE), "{limit}: {ran:?}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_walk_ends_when_only_some_of_its_threads_can_start() {
    let project = project(&[
        ("package.json", b"{ \"main\": \"index.js\" }\n"),
        ("index.js", b"console.log(1);\n"),
        ("extra.js", b"export const extra = 1;\n"),
        ("locales/en.json", b"{ \"a\": \"A\", \"b\": \"B\" }\n"),
        ("locales/de.json", b"{ \"a\": \"A\" }\n"),
    ]);
    for args in [
        ["deadcode"].as_slice(),
        &["i18n", "check"],
        &["loc"],
        &["deadcode", "--fix", "--allow-remove-files"],
    ] {
        let whole = rasp(&project, args);
        assert_ne!(whole.code, Some(crate::run::STUCK_CODE), "{whole:?}");
        for quarters in 2..16 {
            let limit = format!("ulimit -v {}", quarters * (1 << 18));
            project.write("extra.js", "export const extra = 1;\n");
            let mut command = project.command(args, Some(&limit));
            let ran = run(command.env("RUST_MIN_STACK", (1 << 28).to_string()));
            assert_ne!(ran.code, Some(crate::run::STUCK_CODE), "{limit}: {ran:?}");
            assert!(
                ran.code != Some(0) || whole.code == Some(0),
                "{limit}: {ran:?}"
            );
        }
    }
}
