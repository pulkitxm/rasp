use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::Value;

struct Bare {
    _dir: tempfile::TempDir,
    root: PathBuf,
    nothing: PathBuf,
}

struct Ran {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

impl Ran {
    fn new(output: &Output) -> Self {
        Self {
            code: output.status.code(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }

    fn both(&self) -> String {
        format!("{:?}\n{}\n{}", self.code, self.stdout, self.stderr)
    }

    fn report(&self) -> Value {
        serde_json::from_str(&self.stdout)
            .unwrap_or_else(|error| panic!("{error}: {}", self.both()))
    }
}

const OVERRIDES: [&str; 28] = [
    "RASP_ACTIONLINT",
    "RASP_BUF",
    "RASP_CARGO",
    "RASP_CHECKSTYLE",
    "RASP_CLANG_FORMAT",
    "RASP_CLANG_TIDY",
    "RASP_DART",
    "RASP_GO",
    "RASP_GOOGLE_JAVA_FORMAT",
    "RASP_GOOGLE_JAVA_FORMAT_JAR",
    "RASP_HADOLINT",
    "RASP_JAVA",
    "RASP_KTLINT",
    "RASP_LYCHEE",
    "RASP_MAGO",
    "RASP_PMD",
    "RASP_RUBOCOP",
    "RASP_RUSTFMT",
    "RASP_RUSTUP",
    "RASP_SHELLCHECK",
    "RASP_SHFMT",
    "RASP_STRICT",
    "RASP_SWIFTLINT",
    "RASP_SWIFT_FORMAT",
    "RASP_TERRAFORM",
    "RASP_TFLINT",
    "JAVA_HOME",
    "GITHUB_ACTIONS",
];

impl Bare {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::Builder::new()
            .prefix("missing tools ")
            .tempdir()
            .unwrap();
        let base = dunce::canonicalize(dir.path()).unwrap();
        let root = base.join("project");
        let nothing = base.join("nothing");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::create_dir_all(&nothing).unwrap();
        let project = Self {
            _dir: dir,
            root,
            nothing,
        };
        for (path, text) in files {
            project.write(path, text);
        }
        project
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        _ = command
            .args(args)
            .current_dir(&self.root)
            .env("PATH", &self.nothing)
            .env("HOME", &self.nothing)
            .env("RASP_OFFLINE", "1")
            .env("RASP_CACHE_DIR", self.nothing.join("cache"))
            .env("RASP_TOOLS_DIR", self.nothing.join("tools"))
            .env("NO_COLOR", "1");
        for name in OVERRIDES {
            _ = command.env_remove(name);
        }
        command
    }

    fn rasp(&self, args: &[&str]) -> Ran {
        Ran::new(&self.command(args).output().unwrap())
    }

    fn piped(&self, args: &[&str], text: &str) -> Ran {
        let mut child = self
            .command(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
        Ran::new(&child.wait_with_output().unwrap())
    }
}

struct Lints {
    files: &'static [(&'static str, &'static str)],
    unchecked: &'static [&'static str],
    config: &'static str,
    program: &'static str,
    problem: &'static str,
    off: &'static str,
}

const DOWNLOADED: &str = "notInstalled";
const FROM_THE_HOST: &str = "missing";

const LINTERS: &[Lints] = &[
    Lints {
        files: &[
            ("a.c", "int a;\n"),
            (".clang-tidy", "Checks: bugprone-*\n"),
            ("compile_commands.json", "[]\n"),
        ],
        unchecked: &["a.c"],
        config: "",
        program: "clang-tidy",
        problem: DOWNLOADED,
        off: "clang-tidy",
    },
    Lints {
        files: &[("a b/a.sh", "#!/bin/sh\r\necho é\r\n"), ("empty.sh", "")],
        unchecked: &["a b/a.sh", "empty.sh"],
        config: "",
        program: "shellcheck",
        problem: DOWNLOADED,
        off: "shellcheck",
    },
    Lints {
        files: &[("Dockerfile", "\u{feff}FROM alpine:3")],
        unchecked: &["Dockerfile"],
        config: "",
        program: "hadolint",
        problem: DOWNLOADED,
        off: "hadolint",
    },
    Lints {
        files: &[(
            ".github/workflows/ci.yml",
            "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: ls\n",
        )],
        unchecked: &[".github/workflows/ci.yml"],
        config: "",
        program: "shellcheck",
        problem: DOWNLOADED,
        off: "actionlint",
    },
    Lints {
        files: &[("a.swift", "let a = 1\n"), (".swiftlint.yml", "disabled_rules: []\n")],
        unchecked: &["a.swift"],
        config: "",
        program: "swiftlint",
        problem: DOWNLOADED,
        off: "swiftlint",
    },
    Lints {
        files: &[("a.proto", "syntax = \"proto3\";\n\npackage a;\n")],
        unchecked: &["a.proto"],
        config: "",
        program: "buf",
        problem: DOWNLOADED,
        off: "buf",
    },
    Lints {
        files: &[("a.php", "<?php\n\n$a = 1;\n")],
        unchecked: &["a.php"],
        config: "",
        program: "mago",
        problem: DOWNLOADED,
        off: "mago",
    },
    Lints {
        files: &[("a.md", "# a\n")],
        unchecked: &["a.md"],
        config: "",
        program: "lychee",
        problem: DOWNLOADED,
        off: "links",
    },
    Lints {
        files: &[("main.tf", "locals {}\n")],
        unchecked: &["main.tf"],
        config: "",
        program: "tflint",
        problem: DOWNLOADED,
        off: "tflint",
    },
    Lints {
        files: &[("a.kt", "val a = 1\n"), ("b.kts", "val b = (((\n")],
        unchecked: &["a.kt", "b.kts"],
        config: "",
        program: "Java",
        problem: FROM_THE_HOST,
        off: "ktlint",
    },
    Lints {
        files: &[("A.java", "class A {}\n")],
        unchecked: &["A.java"],
        config: "",
        program: "Java",
        problem: FROM_THE_HOST,
        off: "checkstyle",
    },
    Lints {
        files: &[("A.java", "class A {}\n")],
        unchecked: &["A.java"],
        config: "[lint.java]\nengine = \"pmd\"\n",
        program: "Java",
        problem: FROM_THE_HOST,
        off: "pmd",
    },
    Lints {
        files: &[("a.dart", "var a = 1;\n")],
        unchecked: &["a.dart"],
        config: "",
        program: "the Dart SDK",
        problem: FROM_THE_HOST,
        off: "dart",
    },
    Lints {
        files: &[
            ("a.rb", "puts 1\n"),
            ("Gemfile", ""),
            (".rubocop.yml", "AllCops:\n  NewCops: enable\n"),
        ],
        unchecked: &["Gemfile", "a.rb"],
        config: "",
        program: "RuboCop",
        problem: FROM_THE_HOST,
        off: "rubocop",
    },
    Lints {
        files: &[
            (
                "Cargo.toml",
                "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
            ),
            ("src/lib.rs", "pub fn a() {}\n"),
        ],
        unchecked: &["src/lib.rs"],
        config: "",
        program: "cargo",
        problem: FROM_THE_HOST,
        off: "clippy",
    },
    Lints {
        files: &[
            ("go.mod", "module example.com/a\n\ngo 1.22\n"),
            ("main.go", "package main\n\nfunc main() {}\n"),
        ],
        unchecked: &["go.mod", "main.go"],
        config: "",
        program: "Go",
        problem: FROM_THE_HOST,
        off: "govet",
    },
];

fn paths(report: &Value) -> Vec<&str> {
    report["skipped"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| file["path"].as_str().unwrap())
        .collect()
}

#[test]
fn a_linter_that_is_not_installed_makes_the_run_incomplete() {
    for case in LINTERS {
        let project = Bare::new(case.files);
        project.write("rasp.toml", case.config);
        let ran = project.rasp(&["lint", "--output-format", "json"]);
        let both = ran.both();
        assert_eq!(ran.code, Some(2), "{both}");
        let report = ran.report();
        assert_eq!(report["summary"]["complete"], false, "{both}");
        assert_eq!(report["filesChecked"], 0, "{both}");
        let failed = report["failed"].as_array().unwrap();
        assert_eq!(failed.len(), 1, "{both}");
        assert_eq!(failed[0]["tool"], case.program, "{both}");
        assert_eq!(failed[0]["problem"], case.problem, "{both}");
        assert_eq!(paths(&report), case.unchecked, "{both}");
        for file in report["skipped"].as_array().unwrap() {
            assert!(file.get("byDesign").is_none(), "{both}");
        }
        for args in [&["lint"][..], &["lint", "-q"], &["lint", "--exit-zero"]] {
            let ran = project.rasp(args);
            let both = ran.both();
            assert_eq!(ran.code, Some(2), "{args:?}: {both}");
            assert!(ran.stdout.contains("incomplete"), "{args:?}: {both}");
            assert!(ran.stdout.contains(case.program), "{args:?}: {both}");
            assert!(ran.stderr.contains(case.program), "{args:?}: {both}");
            assert!(!ran.stdout.contains("no problems"), "{args:?}: {both}");
        }
    }
}

#[test]
fn a_linter_that_is_turned_off_may_be_missing() {
    for case in LINTERS {
        let project = Bare::new(case.files);
        let set_up = |rules: &str| {
            project.write("rasp.toml", &format!("{}{rules}", case.config));
        };
        for rules in [
            format!("[rules]\n{} = \"off\"\n", case.off),
            format!(
                "[[overrides]]\nfiles = [\"**\"]\nrules = {{ {} = \"off\" }}\n",
                case.off
            ),
        ] {
            set_up(&rules);
            let ran = project.rasp(&["lint", "--output-format", "json"]);
            let both = ran.both();
            assert_eq!(ran.code, Some(0), "{rules}{both}");
            let report = ran.report();
            assert_eq!(report["summary"]["complete"], true, "{rules}{both}");
            assert_eq!(paths(&report), case.unchecked, "{rules}{both}");
            for file in report["skipped"].as_array().unwrap() {
                assert_eq!(file["byDesign"], true, "{rules}{both}");
            }
            assert!(!both.contains("installed"), "{rules}{both}");
            let strict = project.rasp(&["lint", "--strict"]);
            assert_eq!(strict.code, Some(0), "{rules}{}", strict.both());
        }
        for rules in [
            format!(
                "[rules]\n{0} = \"off\"\n\"{0}/one\" = \"error\"\n",
                case.off
            ),
            format!(
                "[rules]\n{0} = \"off\"\n\n[[overrides]]\nfiles = [\"**\"]\nrules = {{ {0} = \"warn\" }}\n",
                case.off
            ),
            format!("[rules]\n\"{}/one\" = \"off\"\n", case.off),
        ] {
            set_up(&rules);
            let ran = project.rasp(&["lint"]);
            assert_eq!(ran.code, Some(2), "{rules}{}", ran.both());
        }
    }
}

#[test]
fn only_the_files_of_the_missing_linter_count() {
    let project = Bare::new(&[
        ("a.rb", "puts 1\n"),
        ("old/b.rb", "puts 2\n"),
        ("app.py", "import os\n"),
        (
            "rasp.toml",
            "[[overrides]]\nfiles = [\"old/**\"]\nrules = { rubocop = \"off\" }\n",
        ),
    ]);
    let ran = project.rasp(&["lint", "--output-format", "json"]);
    let both = ran.both();
    assert_eq!(ran.code, Some(2), "{both}");
    let report = ran.report();
    assert_eq!(report["filesChecked"], 1, "{both}");
    assert_eq!(report["diagnostics"][0]["rule"], "ruff/F401", "{both}");
    assert_eq!(report["skipped"][0]["path"], "a.rb", "{both}");
    assert!(report["skipped"][0].get("byDesign").is_none(), "{both}");
    assert_eq!(report["skipped"][1]["path"], "old/b.rb", "{both}");
    assert_eq!(report["skipped"][1]["byDesign"], true, "{both}");
    assert!(both.contains("did not lint 1 file;"), "{both}");
}

#[test]
fn a_linter_that_is_turned_off_is_not_run() {
    let project = Bare::new(&[
        ("a.sh", "#!/bin/sh\necho $1\n"),
        ("rasp.toml", "[rules]\nshellcheck = \"off\"\n"),
    ]);
    for args in [&["lint"][..], &["lint", "--fix"]] {
        let output = project
            .command(args)
            .env("RASP_SHELLCHECK", project.nothing.join("not here"))
            .output()
            .unwrap();
        let ran = Ran::new(&output);
        assert_eq!(ran.code, Some(0), "{}", ran.both());
    }
}

#[test]
fn fixing_without_the_linter_is_incomplete_and_changes_nothing() {
    let files = [
        ("a.rb", "x=1\n"),
        ("a.kt", "val a=1\n"),
        ("a.dart", "var a=1;\n"),
        ("a.php", "<?php\n$a=1;\n"),
        ("a.swift", "let a=1;\n"),
    ];
    let project = Bare::new(&files);
    let ran = project.rasp(&["lint", "--fix", "--output-format", "json"]);
    let both = ran.both();
    assert_eq!(ran.code, Some(2), "{both}");
    let mut tools: Vec<String> = ran.report()["failed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|failure| failure["tool"].as_str().unwrap().to_owned())
        .collect();
    tools.sort();
    assert_eq!(
        tools,
        ["Java", "RuboCop", "mago", "swiftlint", "the Dart SDK"],
        "{both}"
    );
    for (path, text) in files {
        assert_eq!(
            std::fs::read_to_string(project.root.join(path)).unwrap(),
            text
        );
    }
}

const FORMATTERS: &[(&str, &str, &str, &str)] = &[
    ("a.c", "int  a;\n", "clang-format", "clang-format"),
    ("a.sh", "#!/bin/sh\necho  1\n", "shfmt", "shfmt"),
    ("a.proto", "syntax=\"proto3\";\n", "buf", "buf"),
    ("a.php", "<?php\n$a=1;\n", "mago", "mago"),
    (
        "A.java",
        "class  A{}\n",
        "google-java-format",
        "google-java-format",
    ),
    ("main.tf", "locals{}\n", "terraform", "terraform"),
    ("a.rb", "x=1\n", "RuboCop", "rubocop"),
    ("a b/a.kt", "val a=1\r\n", "Java", "ktlint"),
    ("a.dart", "var a=1;", "the Dart SDK", "dart"),
    ("a.rs", "fn  a(){}\n", "rustfmt", "rustfmt"),
    ("a.swift", "let  a=1\n", "swift-format", "swift-format"),
];

#[test]
fn a_formatter_that_is_not_installed_fails_its_files() {
    for (path, text, program, tool) in FORMATTERS {
        let project = Bare::new(&[(path, text), ("good.json", "{}\n")]);
        for args in [&["fmt", "--check"][..], &["fmt"], &["fmt", path]] {
            let ran = project.rasp(args);
            let both = ran.both();
            assert_eq!(ran.code, Some(2), "{args:?}: {both}");
            assert!(
                ran.stdout.contains(&format!("failed {path}  ")),
                "{args:?}: {both}"
            );
            let summary = ran.stdout.lines().find(|line| line.contains("because "));
            assert!(
                summary.is_some_and(|line| line.contains(&format!("because {program} "))),
                "{args:?}: {both}"
            );
        }
        let ran = project.piped(&["fmt", "--stdin-filepath", path], text);
        assert_eq!(ran.code, Some(2), "{}", ran.both());
        assert_eq!(ran.stdout, "", "{}", ran.both());
        assert!(ran.stderr.contains(program), "{}", ran.both());
        assert_eq!(
            std::fs::read_to_string(project.root.join(path)).unwrap(),
            *text
        );
        project.write("rasp.toml", &format!("[fmt]\noff = [\"{tool}\"]\n"));
        for args in [
            &["fmt", "--check"][..],
            &["fmt"],
            &["fmt", "--check", "--strict", path],
        ] {
            let ran = project.rasp(args);
            let both = ran.both();
            assert_eq!(ran.code, Some(0), "{args:?}: {both}");
            assert!(ran.stdout.contains("1 file skipped"), "{args:?}: {both}");
            assert!(!both.contains("installed"), "{args:?}: {both}");
        }
        let ran = project.piped(&["fmt", "--stdin-filepath", path], text);
        assert_eq!(ran.code, Some(0), "{}", ran.both());
        assert_eq!(ran.stdout, *text, "{}", ran.both());
    }
}

#[test]
fn a_formatter_name_that_rasp_does_not_know_is_refused() {
    let project = Bare::new(&[
        ("a.json", "{}\n"),
        ("rasp.toml", "[fmt]\noff = [\"rustfmtt\"]\n"),
    ]);
    let ran = project.rasp(&["fmt", "--check"]);
    assert_eq!(ran.code, Some(2), "{}", ran.both());
    assert!(ran.stderr.contains("rustfmtt"), "{}", ran.both());
}

#[test]
fn a_missing_tool_that_nothing_asks_for_is_not_mentioned() {
    let project = Bare::new(&[
        ("a.json", "{}\n"),
        (".gitignore", "node_modules\n"),
        ("a.py", "A = 1\n"),
        (".clang-tidy", "Checks: bugprone-*\n"),
        (".clang-format", "BasedOnStyle: LLVM\n"),
        (".rubocop.yml", "AllCops:\n  NewCops: enable\n"),
        (".swiftlint.yml", "disabled_rules: []\n"),
        ("node_modules/a/a.rb", "puts 1\n"),
        ("vendor/a.kt", "val a = 1\n"),
    ]);
    for args in [&["lint"][..], &["fmt", "--check"], &["check"]] {
        let ran = project.rasp(args);
        assert_eq!(ran.code, Some(0), "{args:?}: {}", ran.both());
        assert!(!ran.both().contains("installed"), "{}", ran.both());
    }
}

#[test]
fn files_that_the_tool_would_leave_alone_do_not_need_it() {
    let project = Bare::new(&[
        ("loose.rs", "fn a() {}\n"),
        ("rasp.toml", "[fmt]\noff = [\"rustfmt\"]\n"),
    ]);
    let ran = project.rasp(&["lint"]);
    assert_eq!(ran.code, Some(0), "{}", ran.both());
    assert!(
        ran.stdout
            .contains("Skipped 1 file: 1 outside a cargo package, so not linted"),
        "{}",
        ran.both()
    );
    let project = Bare::new(&[
        ("swift/.swiftformat", "--indent 2\n"),
        ("swift/a.swift", "let  a=1\n"),
        (
            "kotlin/build.gradle.kts",
            "plugins { id(\"com.ncorti.ktfmt.gradle\") }\n",
        ),
        ("kotlin/a.kt", "val a=1\n"),
        ("rust/rustfmt.toml", "ignore = [\"a.rs\"]\n"),
        ("rust/a.rs", "fn  a(){}\n"),
    ]);
    let ran = project.rasp(&["fmt", "--check"]);
    assert!(!ran.both().contains("installed"), "{}", ran.both());
    assert_eq!(ran.code, Some(0), "{}", ran.both());
}

#[test]
fn a_go_file_without_go_keeps_the_findings_that_need_no_types() {
    let project = Bare::new(&[
        ("go.mod", "module example.com/a\n\ngo 1.22\n"),
        (
            "main.go",
            "package main\n\nfunc main() {\n\tx := 1\n\tx = x\n}\n",
        ),
        ("testdata/a.go", "package a\n"),
    ]);
    let ran = project.rasp(&["lint", "--output-format", "json"]);
    let both = ran.both();
    assert_eq!(ran.code, Some(2), "{both}");
    let report = ran.report();
    assert_eq!(report["diagnostics"][0]["rule"], "govet/assign", "{both}");
    assert!(both.contains("no types on 2 files;"), "{both}");
}

#[test]
fn init_says_which_programs_are_missing() {
    let project = Bare::new(&[("a.rb", "puts 1\n"), ("a.dart", "var a = 1;\n")]);
    let ran = project.rasp(&["init"]);
    let both = ran.both();
    assert_eq!(ran.code, Some(0), "{both}");
    for program in ["RuboCop", "the Dart SDK"] {
        assert!(
            ran.stdout.contains(&format!("{program} is not installed")),
            "{both}"
        );
    }
}

#[test]
fn an_empty_path_does_not_hide_a_program_that_is_named() {
    let project = Bare::new(&[("a.rb", "puts 1\n")]);
    let named: &Path = &project.nothing.join("rubocop");
    let output = project
        .command(&["lint"])
        .env("RASP_RUBOCOP", named)
        .output()
        .unwrap();
    let ran = Ran::new(&output);
    assert_eq!(ran.code, Some(2), "{}", ran.both());
    assert!(ran.stdout.contains("incomplete"), "{}", ran.both());
}
