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

const OVERRIDES: [&str; 29] = [
    "CI",
    "RASP_ACTIONLINT",
    "RASP_BUF",
    "RASP_CARGO",
    "RASP_CHECKSTYLE",
    "RASP_CLANG_FORMAT",
    "RASP_CLANG_TIDY",
    "RASP_DART",
    "RASP_GO",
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
    "RUBOCOP_OPTS",
    "XDG_CONFIG_HOME",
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
            .env("USERPROFILE", &self.nothing)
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

const OWN_CHECK: &str = "<module name=\"Checker\"><module name=\"TreeWalker\"><module name=\"org.example.OwnCheck\"/></module></module>\n";

const OWN_PMD_RULE: &str = "<ruleset name=\"own\" xmlns=\"http://pmd.sourceforge.net/ruleset/2.0.0\"><description>Own</description><rule name=\"Own\" language=\"java\" message=\"Own\" class=\"net.sourceforge.pmd.lang.rule.xpath.XPathRule\"><properties><property name=\"xpath\"><value>//ForStatement</value></property></properties></rule></ruleset>\n";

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
        files: &[
            ("a.swift", "let a = 1\n"),
            (".swiftlint.yml", "disabled_rules: []\n"),
        ],
        unchecked: &["a.swift"],
        config: "",
        program: "swiftlint",
        problem: DOWNLOADED,
        off: "swiftlint",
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
        files: &[("a.kt", "val a = 1\n"), ("b.kts", "val b = (((\n")],
        unchecked: &["a.kt", "b.kts"],
        config: "",
        program: "Java",
        problem: FROM_THE_HOST,
        off: "ktlint",
    },
    Lints {
        files: &[("A.java", "class A {}\n"), ("checkstyle.xml", OWN_CHECK)],
        unchecked: &["A.java"],
        config: "",
        program: "Java",
        problem: FROM_THE_HOST,
        off: "checkstyle",
    },
    Lints {
        files: &[("A.java", "class A {}\n"), ("pmd.xml", OWN_PMD_RULE)],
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
            assert!(
                ran.stderr.contains("turn it off with `"),
                "{args:?}: {both}"
            );
            assert!(
                ran.stderr.contains(" = \"off\"` under [rules]"),
                "{args:?}: {both}"
            );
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
            for args in [["lint", "--strict"], ["lint", "--fix"]] {
                let ran = project.rasp(&args);
                assert_eq!(ran.code, Some(0), "{args:?} {rules}{}", ran.both());
            }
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
    for (file, text, family, variable) in [
        (
            "a.sh",
            "#!/bin/sh\necho $1\n",
            "shellcheck",
            "RASP_SHELLCHECK",
        ),
        ("a.rb", "x=1\n", "rubocop", "RASP_RUBOCOP"),
        ("a.php", "<?php\n$a=1;\n", "mago", "RASP_MAGO"),
        ("src/lib.rs", "pub fn a(){}\n", "clippy", "RASP_CARGO"),
        ("main.go", "package main\n", "govet", "RASP_GO"),
    ] {
        let project = Bare::new(&[
            (file, text),
            ("go.mod", "module example.com/a\n\ngo 1.22\n"),
            ("Cargo.toml", "[package]\nname = \"a\"\n"),
        ]);
        for rules in [
            format!("[rules]\n{family} = \"off\"\ngovet = \"off\"\n"),
            format!(
                "[[overrides]]\nfiles = [\"**\"]\nrules = {{ {family} = \"off\", govet = \"off\" }}\n"
            ),
        ] {
            let rules = if family == "govet" {
                rules
                    .replacen("govet = \"off\"", "", 1)
                    .replace("{ , ", "{ ")
            } else {
                rules
            };
            project.write("rasp.toml", &rules);
            for args in [&["lint"][..], &["lint", "--fix"]] {
                let output = project
                    .command(args)
                    .env(variable, project.nothing.join("not here"))
                    .output()
                    .unwrap();
                let ran = Ran::new(&output);
                assert_eq!(ran.code, Some(0), "{args:?} {rules}{}", ran.both());
                assert!(
                    ran.stdout.contains("turned off in the config"),
                    "{}",
                    ran.both()
                );
            }
            assert_eq!(
                std::fs::read_to_string(project.root.join(file)).unwrap(),
                text
            );
        }
    }
}

#[test]
fn a_family_that_stays_on_keeps_its_program_needed() {
    for (main, other, program) in [("clippy", "rustc", "cargo"), ("govet", "gomod", "Go")] {
        let project = Bare::new(&[
            ("Cargo.toml", "[package]\nname = \"a\"\n"),
            ("src/lib.rs", "pub fn a() {}\n"),
            ("go/go.mod", "module example.com/a\n\ngo 1.22\n"),
            ("go/a.go", "package a\n"),
            (
                "rasp.toml",
                &format!("[rules]\n{main} = \"off\"\n{other} = \"error\"\n"),
            ),
        ]);
        let ran = project.rasp(&["lint"]);
        let both = ran.both();
        assert_eq!(ran.code, Some(2), "{both}");
        assert!(
            ran.stderr.contains(&format!("{program} is not installed")),
            "{both}"
        );
        let hint = format!("or turn it off with `{other} = \"off\"` under [rules]");
        assert!(ran.stderr.contains(&hint), "{both}");
    }
}

#[test]
fn a_workflow_can_do_without_shellcheck() {
    let workflow =
        "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: ls\n";
    for rule in ["shellcheck", "\"actionlint/shellcheck\""] {
        let project = Bare::new(&[
            (".github/workflows/ci.yml", workflow),
            ("rasp.toml", &format!("[rules]\n{rule} = \"off\"\n")),
        ]);
        let ran = project.rasp(&["lint"]);
        assert!(!ran.both().contains("shellcheck"), "{}", ran.both());
        assert!(ran.stderr.contains("actionlint"), "{}", ran.both());
    }
    let project = Bare::new(&[
        (".github/workflows/ci.yml", workflow),
        (
            "rasp.toml",
            "[rules]\nshellcheck = \"off\"\n\"actionlint/shellcheck\" = \"warn\"\n",
        ),
    ]);
    let ran = project.rasp(&["lint"]);
    assert_eq!(ran.code, Some(2), "{}", ran.both());
    assert!(ran.stderr.contains("shellcheck"), "{}", ran.both());
}

#[test]
fn a_file_from_stdin_does_not_need_the_tools_of_the_project() {
    let project = Bare::new(&[("a.rb", "puts 1\n")]);
    for args in [
        &["lint", "--stdin-filename", "b.py", "-"][..],
        &["lint", "-"],
    ] {
        for more in [
            &[][..],
            &["--output-file", "o.json", "--output-format", "json"],
        ] {
            let ran = project.piped(&[args, more].concat(), "x = 1\n");
            assert_eq!(ran.code, Some(0), "{args:?}: {}", ran.both());
            assert!(!ran.both().contains("RuboCop"), "{}", ran.both());
        }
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
    ("a.sh", "#!/bin/sh\necho  1\n", "shfmt", "shfmt"),
    ("a.php", "<?php\n$a=1;\n", "mago", "mago"),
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
                summary.is_some_and(|line| line.contains(&format!("because {program}"))),
                "{args:?}: {both}"
            );
            assert!(
                both.contains(&format!("set `off = [\"{tool}\"]` under [fmt]")),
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
            assert_eq!(ran.stderr, "", "{args:?}: {both}");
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
}

#[test]
fn files_that_the_project_keeps_from_the_formatter_are_skipped_on_purpose() {
    for (config, setting, file, text) in [
        (
            "swift/.swiftformat",
            "--indent 2\n",
            "swift/a.swift",
            "let  a=1\n",
        ),
        (
            "a.md",
            "# a\n",
            "a.swift",
            "// swift-format-ignore-file\nlet  a=1\n",
        ),
        (
            "kotlin/build.gradle.kts",
            "plugins { id(\"com.ncorti.ktfmt.gradle\") }\n",
            "kotlin/a.kt",
            "val a=1\n",
        ),
        (
            ".editorconfig",
            "root = true\n\n[*.kt]\nktlint = disabled\n",
            "a.kt",
            "val a=1\n",
        ),
        (
            "rust/rustfmt.toml",
            "ignore = [\"a.rs\"]\n",
            "rust/a.rs",
            "fn  a(){}\n",
        ),
        (
            "rustfmt.toml",
            "disable_all_formatting = true\n",
            "a.rs",
            "fn  a(){}\n",
        ),
        ("a.md", "# a\n", "a.rs", "#![rustfmt::skip]\nfn  a(){}\n"),
        (
            "x/.rubocop.yml",
            "AllCops:\n  Exclude:\n    - gen/**/*\n    - !ruby/regexp /old/\n",
            "x/gen/b.rb",
            "x=1\n",
        ),
    ] {
        let project = Bare::new(&[(config, setting), (file, text)]);
        for args in [&["fmt", "--check"][..], &["fmt"], &["fmt", "--check", file]] {
            let ran = project.rasp(args);
            let both = ran.both();
            if config != "kotlin/build.gradle.kts" || args.contains(&file) {
                assert_eq!(ran.code, Some(0), "{file} {args:?}: {both}");
            }
            assert!(
                ran.stdout.contains("1 file skipped") || ran.stdout.contains("2 files skipped"),
                "{file} {args:?}: {both}"
            );
            assert!(
                !both.contains(&format!("failed {file}")),
                "{file} {args:?}: {both}"
            );
        }
        let ran = project.piped(&["fmt", "--stdin-filepath", file], text);
        assert_eq!(ran.code, Some(0), "{file}: {}", ran.both());
        assert_eq!(ran.stdout, text, "{file}: {}", ran.both());
    }
}

#[test]
fn files_that_the_project_keeps_from_the_linter_do_not_need_it() {
    for (config, setting, file) in [
        (
            ".rubocop.yml",
            "AllCops:\n  Exclude:\n    - gen/**/*\n",
            "gen/b.rb",
        ),
        ("README.txt", "a\n", "tmp/a.rb"),
        (
            "analysis_options.yaml",
            "analyzer:\n  exclude: [lib/gen/**]\n",
            "lib/gen/a.dart",
        ),
        (
            "t/{{name}}/Cargo.toml",
            "[package]\nname = \"{{name}}\"\n",
            "t/{{name}}/src/lib.rs",
        ),
        (
            ".editorconfig",
            "root = true\n\n[*.kt]\nktlint = disabled\n",
            "a.kt",
        ),
    ] {
        let project = Bare::new(&[(config, setting), (file, "")]);
        let folder = file.split('/').next().unwrap();
        let ran = project.rasp(&["lint", "--output-format", "json", folder]);
        let both = ran.both();
        assert_eq!(ran.code, Some(0), "{file}: {both}");
        assert_eq!(paths(&ran.report()), [file], "{both}");
    }
}

#[test]
fn files_that_only_look_kept_from_the_tool_still_need_it() {
    let release =
        "[package]\nname = \"a\"\n\n[package.metadata.release]\ntag-name = \"{{version}}\"\n";
    for (command, config, setting, file, text) in [
        (
            "lint",
            "Cargo.toml",
            release,
            "src/lib.rs",
            "pub fn a() {}\n",
        ),
        (
            "lint",
            ".rubocop.yml",
            "AllCops:\n  Exclude:\n    - db/**\n",
            "db/migrate/x.rb",
            "x=1\n",
        ),
        (
            "fmt",
            ".rubocop.yml",
            "AllCops:\n  Exclude:\n    - \"**/*\"\n",
            ".x.rb",
            "x=1\n",
        ),
        (
            "lint",
            "w{{x}}/Cargo.toml",
            "[package]\nname = \"a\"\n",
            "w{{x}}/src/lib.rs",
            "pub fn a() {}\n",
        ),
        (
            "lint",
            ".rubocop",
            "--config strict.yml\n",
            "tmp/x.rb",
            "x=1\n",
        ),
        (
            "lint",
            ".rubocop.yml",
            "A: &b\n  Exclude: []\nAllCops:\n  <<: *b\n",
            "tmp/x.rb",
            "x=1\n",
        ),
        (
            "fmt",
            ".editorconfig",
            "root = true\n\n[**/gen/**]\nktlint = disabled\n",
            "gen/a.kt",
            "val a=1\n",
        ),
        (
            "lint",
            ".editorconfig",
            "root = true\n\n[*.kt]\nktlint_standard = disabled\nktlint_standard_indent = enabled ; a\n",
            "a.kt",
            "val a=1\n",
        ),
        (
            "lint",
            "Cargo.toml",
            "[package] # {{a}}\nname = \n",
            "src/lib.rs",
            "pub fn a() {}\n",
        ),
        (
            "lint",
            ".rubocop.yml",
            "inherit_from: base.yml\n",
            "tmp/x.rb",
            "x=1\n",
        ),
        (
            "fmt",
            "a.txt",
            "",
            "a.rs",
            "mod t {\n    #![rustfmt::skip]\n    fn  a(){}\n}\n",
        ),
        (
            "fmt",
            "a.txt",
            "",
            "a.rs",
            "const A: &str = \"\n#![rustfmt::skip]\n\";\n",
        ),
        (
            "fmt",
            "a.txt",
            "",
            "a.swift",
            "let  a=1\n// swift-format-ignore-file\n",
        ),
        (
            "lint",
            ".editorconfig",
            "root = true\n\n[*.kt]\nktlint = disabled\nktlint_standard_indent = enabled\n",
            "a.kt",
            "val a=1\n",
        ),
        (
            "fmt",
            ".editorconfig",
            "root = true\n\n[b.kt]\nktlint = disabled\n",
            "a.kt",
            "val a=1\n",
        ),
    ] {
        let project = Bare::new(&[(config, setting), (file, text)]);
        let ran = project.rasp(&[command, file]);
        assert_eq!(ran.code, Some(2), "{file}: {}", ran.both());
        assert!(
            ran.both().contains("not installed"),
            "{file}: {}",
            ran.both()
        );
    }
}

#[test]
fn a_folder_above_the_project_is_no_reason_to_leave_ruby_out() {
    let config = "AllCops:\n  Exclude:\n    - \"**/vendor/**/*\"\n";
    let project = Bare::new(&[
        ("vendor/app/.git/HEAD", "ref: refs/heads/main\n"),
        ("vendor/app/.rubocop.yml", config),
        ("vendor/app/a.rb", "x=1\n"),
        ("nested/.rubocop.yml", "AllCops:\n  Exclude:\n    - k/*\n"),
        ("nested/k/a.rb", "x=1\n"),
        ("nested/k/.rubocop.yml", "AllCops:\n  NewCops: enable\n"),
        ("alone/.rubocop.yml", "AllCops:\n  Exclude:\n    - k/*\n"),
        ("alone/k/a.rb", "x=1\n"),
    ]);
    let ran = project.rasp(&["lint", "alone/k/a.rb"]);
    assert_eq!(ran.code, Some(2), "{}", ran.both());
    for file in ["vendor/app/a.rb", "nested/k/a.rb"] {
        for command in ["lint", "fmt"] {
            let ran = project.rasp(&[command, file]);
            assert_eq!(ran.code, Some(2), "{command} {file}: {}", ran.both());
            assert!(
                ran.both().contains("RuboCop is not installed"),
                "{command} {file}: {}",
                ran.both()
            );
        }
    }
}

#[test]
fn a_rubocop_config_of_the_user_can_replace_the_defaults() {
    let project = Bare::new(&[("tmp/x.rb", "x=1\n")]);
    let ran = project.rasp(&["lint"]);
    assert_eq!(ran.code, Some(0), "{}", ran.both());
    std::fs::write(
        project.nothing.join(".rubocop.yml"),
        "AllCops:\n  Exclude: []\n",
    )
    .unwrap();
    let ran = project.rasp(&["lint"]);
    assert_eq!(ran.code, Some(2), "{}", ran.both());
}

#[test]
fn the_way_out_names_everything_that_keeps_the_tool_on() {
    let ktlint = "[rules]\nktlint = \"off\"\n\"ktlint/standard/indent\" = \"warn\"\n";
    let rustc = "[rules]\nclippy = \"off\"\nrustc = \"off\"\n\"rustc/dead_code\" = \"warn\"\n";
    let folders =
        "[[overrides]]\nfiles = [\"a/**\"]\nrules = { clippy = \"off\", rustc = \"warn\" }\n";
    let shellcheck = "[rules]\nshellcheck = \"off\"\n\"shellcheck/SC2086\" = \"warn\"\n";
    let manifest = "[package]\nname = \"a\"\n";
    for (config, files, hint) in [
        (
            ktlint,
            &[("a.kt", "val a=1\n")][..],
            "turn it off with `\"ktlint/standard/indent\" = \"off\"` under [rules]\n",
        ),
        (
            rustc,
            &[("Cargo.toml", manifest), ("src/lib.rs", "")],
            "turn it off with `\"rustc/dead_code\" = \"off\"` under [rules]\n",
        ),
        (
            folders,
            &[
                ("a/Cargo.toml", manifest),
                ("a/src/lib.rs", ""),
                ("b/Cargo.toml", manifest),
                ("b/src/lib.rs", ""),
            ],
            "turn it off with `rustc = \"off\"` and `clippy = \"off\"` under [rules] and [[overrides]]\n",
        ),
        (
            shellcheck,
            &[("a.sh", "echo $1\n")],
            "turn it off with `\"shellcheck/SC2086\" = \"off\"` under [rules]\n",
        ),
    ] {
        let project = Bare::new(files);
        project.write("rasp.toml", config);
        let ran = project.rasp(&["lint"]);
        assert_eq!(ran.code, Some(2), "{}", ran.both());
        assert!(ran.stderr.contains(hint), "{hint}: {}", ran.both());
    }
}

#[test]
fn only_java_rules_that_rasp_lacks_name_java() {
    let project = Bare::new(&[("A.java", "class A {}\n")]);
    for args in [&["fmt", "--check"][..], &["lint"], &["init"]] {
        let ran = project.rasp(args);
        assert_eq!(ran.code, Some(0), "{args:?}: {}", ran.both());
        assert!(!ran.both().contains("not installed"), "{}", ran.both());
    }
    project.write("checkstyle.xml", OWN_CHECK);
    let ran = project.rasp(&["lint"]);
    assert_eq!(ran.code, Some(2), "{}", ran.both());
    for part in [
        "Java is not installed, so checkstyle did not lint 1 file",
        "✗ incomplete: Java is not installed",
    ] {
        assert!(ran.both().contains(part), "{part}: {}", ran.both());
    }
    let ran = project.rasp(&["init"]);
    assert!(
        ran.both()
            .contains("java: needs your Java to run Checkstyle or PMD; Java is not installed"),
        "{}",
        ran.both()
    );
}

#[test]
fn init_does_not_download_what_is_turned_off() {
    let project = Bare::new(&[
        ("a.sh", "echo a\n"),
        ("a.rb", "puts 1\n"),
        (
            "rasp.toml",
            "[rules]\nshellcheck = \"off\"\nrubocop = \"off\"\n\n[fmt]\noff = [\"shfmt\", \"rubocop\"]\n",
        ),
    ]);
    let ran = project.rasp(&["init"]);
    assert_eq!(ran.code, Some(0), "{}", ran.both());
    assert!(
        ran.stdout.contains("ruby: turned off in your config"),
        "{}",
        ran.both()
    );
    project.write("rasp.toml", "[rules]\nshellcheck = \"off\"\n");
    let ran = project.rasp(&["init"]);
    assert_eq!(ran.code, Some(2), "{}", ran.both());
    let markdown = Bare::new(&[("a.md", "a\n"), ("rasp.toml", "[rules]\nlinks = \"off\"\n")]);
    let ran = markdown.rasp(&["init"]);
    assert_eq!(ran.code, Some(0), "{}", ran.both());
    let go = Bare::new(&[
        ("go.mod", "module example.com/a\n\ngo 1.21\n"),
        ("a.go", "package a\n"),
        ("rasp.toml", "[rules]\ngovet = \"off\"\ngomod = \"error\"\n"),
    ]);
    let ran = go.rasp(&["init"]);
    assert!(ran.both().contains("Go is not installed"), "{}", ran.both());
}

#[test]
fn a_marker_is_read_from_the_text_on_stdin() {
    let marked = "#![rustfmt::skip]\nfn  a(){}\n";
    let plain = "fn  a(){}\n";
    let project = Bare::new(&[("marked.rs", marked), ("plain.rs", plain)]);
    let ran = project.piped(&["fmt", "--stdin-filepath", "marked.rs"], plain);
    assert_eq!(ran.code, Some(2), "{}", ran.both());
    let ran = project.piped(&["fmt", "--stdin-filepath", "plain.rs"], marked);
    assert_eq!(ran.code, Some(0), "{}", ran.both());
    assert_eq!(ran.stdout, marked);
}

#[test]
fn an_editorconfig_that_cannot_be_read_turns_nothing_off() {
    for inner in [
        "root = true\n[*.kt]\nmax_line_length 100\n",
        "root = true # stop\n",
        "root: true\n",
    ] {
        let project = Bare::new(&[
            (
                ".editorconfig",
                "root = true\n\n[*.kt]\nktlint = disabled\n",
            ),
            ("s/.editorconfig", inner),
            ("s/a.kt", "val a=1\n"),
        ]);
        let ran = project.rasp(&["lint"]);
        assert_eq!(ran.code, Some(2), "{inner}: {}", ran.both());
    }
}

#[test]
fn ruby_is_left_out_only_by_the_config_that_rubocop_reads() {
    let project = Bare::new(&[
        (".rubocop.yml", "AllCops:\n  Exclude: []\n"),
        ("above/.git/HEAD", "ref: refs/heads/main\n"),
        ("above/tmp/x.rb", "x=1\n"),
        ("a[1]/.git/HEAD", "ref: refs/heads/main\n"),
        ("a[1]/gen/x.rb", "x=1\n"),
        ("app/rasp.toml", ""),
        ("app/Gemfile", ""),
        ("app/x.rb", "x=1\n"),
    ]);
    let ran = project.rasp(&["lint", "above/tmp/x.rb"]);
    assert_eq!(ran.code, Some(2), "{}", ran.both());
    project.write(
        ".rubocop.yml",
        "AllCops:\n  Exclude:\n    - app/**/*\n    - \"**/gen/*\"\n",
    );
    for file in ["app/x.rb", "a[1]/gen/x.rb"] {
        let ran = Ran::new(
            &project
                .command(&["lint", file.rsplit_once('/').unwrap().1])
                .current_dir(project.root.join(file).parent().unwrap())
                .output()
                .unwrap(),
        );
        assert_eq!(ran.code, Some(2), "{file}: {}", ran.both());
    }
}

#[test]
fn a_rule_that_an_override_turns_off_again_does_not_keep_the_tool_on() {
    for (family, rule, file) in [
        ("rubocop", "rubocop/Layout/SpaceAroundOperators", "a.rb"),
        ("ktlint", "ktlint/standard/indent", "a.kt"),
    ] {
        let config = format!(
            "[rules]\n{family} = \"off\"\n\"{rule}\" = \"warn\"\n\n[[overrides]]\nfiles = [\"{file}\"]\nrules = {{ \"{rule}\" = \"off\" }}\n"
        );
        let project = Bare::new(&[(file, "a = 1\n"), ("rasp.toml", &config)]);
        let ran = project.rasp(&["lint"]);
        assert_eq!(ran.code, Some(0), "{}", ran.both());
        project.write(&format!("b{file}"), "a = 1\n");
        let ran = project.rasp(&["lint"]);
        assert_eq!(ran.code, Some(2), "{}", ran.both());
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_file_name_that_is_not_utf8_still_needs_the_formatter() {
    use std::os::unix::ffi::OsStrExt as _;
    let project = Bare::new(&[("b.json", "{}\n")]);
    let name = std::ffi::OsStr::from_bytes(b"a\xff.rb");
    std::fs::write(project.root.join(name), "x=1\n").unwrap();
    let ran = project.rasp(&["fmt", "--check"]);
    assert_eq!(ran.code, Some(2), "{}", ran.both());
    assert!(
        ran.both().contains("RuboCop is not installed"),
        "{}",
        ran.both()
    );
}

#[test]
fn a_file_left_out_by_its_name_needs_no_formatter() {
    let project = Bare::new(&[("a.min.rb", "x=1\n")]);
    let ran = project.rasp(&["fmt", "--check", "a.min.rb"]);
    assert_eq!(ran.code, Some(0), "{}", ran.both());
}

#[test]
fn only_files_that_wait_for_a_program_are_blamed_on_it() {
    let project = Bare::new(&[("a.rb", "x=1\n"), ("b.json", "{\n")]);
    let ran = project.rasp(&["fmt", "--check"]);
    assert_eq!(ran.code, Some(2), "{}", ran.both());
    assert!(
        ran.both()
            .contains("2 files could not be formatted; RuboCop is not installed"),
        "{}",
        ran.both()
    );
}

#[test]
fn the_folders_that_rubocop_leaves_out_count_from_where_it_runs() {
    let project = Bare::new(&[
        ("Gemfile", ""),
        (".rubocop.yml", "AllCops:\n  NewCops: enable\n"),
        ("vendor/up/.git/HEAD", "ref: refs/heads/main\n"),
        ("vendor/up/lib/x.rb", "x=1\n"),
        ("tmp/x.rb", "x=1\n"),
    ]);
    for (file, code) in [("vendor/up/lib/x.rb", 2), ("tmp/x.rb", 0)] {
        for command in [&["lint"][..], &["fmt", "--check"]] {
            let ran = project.rasp(&[command, &[file]].concat());
            assert_eq!(ran.code, Some(code), "{command:?} {file}: {}", ran.both());
        }
    }
}

#[test]
fn an_empty_rustfmt_config_ends_the_one_above_it() {
    let project = Bare::new(&[
        ("rustfmt.toml", "disable_all_formatting = true\n"),
        ("a.rs", "fn  a(){}\n"),
        ("g/rustfmt.toml", ""),
        ("g/a.rs", "fn  a(){}\n"),
    ]);
    for (file, code) in [("a.rs", 0), ("g/a.rs", 2)] {
        let ran = project.rasp(&["fmt", "--check", file]);
        assert_eq!(ran.code, Some(code), "{file}: {}", ran.both());
    }
}

#[test]
fn a_go_mod_alone_needs_go() {
    let project = Bare::new(&[("go.mod", "module example.com/a\n\nrequire (\n")]);
    let ran = project.rasp(&["lint"]);
    assert_eq!(ran.code, Some(2), "{}", ran.both());
    assert!(
        ran.both()
            .contains("Go is not installed, so go vet did not lint 1 file;"),
        "{}",
        ran.both()
    );
}

#[test]
fn a_module_whose_go_files_git_ignores_still_needs_go() {
    let project = Bare::new(&[
        (".gitignore", "gen/\n"),
        ("go.mod", "module example.com/a\n\ngo 1.21\n"),
        ("gen/a.go", "package gen\n"),
    ]);
    let ran = project.rasp(&["lint"]);
    assert_eq!(ran.code, Some(2), "{}", ran.both());
    assert!(ran.both().contains("Go is not installed"), "{}", ran.both());
}

#[test]
fn a_file_that_is_no_text_is_named_as_such() {
    let project = Bare::new(&[]);
    std::fs::write(project.root.join("a.dart"), b"var a = '\xe9';\n").unwrap();
    for args in [&["fmt", "--check"][..], &["lint"]] {
        let ran = project.rasp(args);
        assert_eq!(ran.code, Some(0), "{args:?}: {}", ran.both());
        assert!(ran.stdout.contains("kipped"), "{args:?}: {}", ran.both());
        assert!(!ran.both().contains("Dart SDK"), "{}", ran.both());
    }
}

#[cfg(unix)]
fn stub(project: &Bare, name: &str, script: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let path = project.nothing.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[test]
#[cfg(unix)]
fn a_go_that_is_too_old_makes_the_run_incomplete() {
    let project = Bare::new(&[
        ("go.mod", "module example.com/a\n\ngo 1.99\n"),
        ("main.go", "package main\n\nfunc main() {}\n"),
    ]);
    let go = stub(
        &project,
        "go",
        "echo 'go: go.mod requires go >= 1.99 (running go 1.27.0; GOTOOLCHAIN=local)' >&2; exit 1",
    );
    for (args, files) in [
        (&["lint"][..], "2 files"),
        (&["lint", "main.go"], "1 file"),
        (&["lint", "go.mod"], "1 file"),
    ] {
        let output = project.command(args).env("RASP_GO", &go).output().unwrap();
        let ran = Ran::new(&output);
        let both = ran.both();
        assert_eq!(ran.code, Some(2), "{args:?}: {both}");
        assert!(ran.stdout.contains("incomplete"), "{args:?}: {both}");
        assert_eq!(both.matches("newer Go than").count(), 1, "{args:?}: {both}");
        assert!(
            ran.stderr.contains(&format!("did not lint {files};")),
            "{args:?}: {both}"
        );
    }
    project.write("rasp.toml", "[rules]\ngovet = \"off\"\n");
    let output = project.command(&["lint"]).env("RASP_GO", &go).output();
    let ran = Ran::new(&output.unwrap());
    assert_eq!(ran.code, Some(0), "{}", ran.both());
    assert!(!ran.both().contains("newer"), "{}", ran.both());
}

#[test]
#[cfg(unix)]
fn a_toolchain_without_clippy_makes_the_run_incomplete() {
    let project = Bare::new(&[
        (
            "Cargo.toml",
            "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        ),
        ("src/lib.rs", "pub fn a() {}\n"),
    ]);
    let real = env!("CARGO");
    let no_clippy = format!(
        "case \"$1\" in clippy) echo \"error: 'cargo-clippy' is not installed for the toolchain 'stable'\" >&2; exit 1;; *) exec '{real}' \"$@\";; esac"
    );
    let no_toolchain = "echo \"error: toolchain '1.50.0' is not installed\" >&2; exit 1";
    for (script, said) in [(no_clippy.as_str(), "clippy"), (no_toolchain, "toolchain")] {
        let cargo = stub(&project, "cargo", script);
        let output = project
            .command(&["lint"])
            .env("RASP_CARGO", cargo)
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", std::env::var_os("HOME").unwrap_or_default())
            .output()
            .unwrap();
        let ran = Ran::new(&output);
        let both = ran.both();
        assert_eq!(ran.code, Some(2), "{both}");
        assert!(ran.stdout.contains("incomplete"), "{both}");
        assert!(ran.stderr.contains(said), "{both}");
        assert!(ran.stderr.contains("did not lint 1 file;"), "{both}");
    }
}

#[test]
fn doctor_says_that_swiftlint_did_not_run() {
    let project = Bare::new(&[("a.swift", "let a = 1\n")]);
    let ran = project.rasp(&["doctor", "--format", "json"]);
    assert_eq!(ran.code, Some(2), "{}", ran.both());
    assert_eq!(ran.report()["partial"], true, "{}", ran.both());
    let ran = project.rasp(&["doctor"]);
    assert_eq!(ran.code, Some(2), "{}", ran.both());
    assert!(
        ran.stdout.contains("partial score: swiftlint did not run"),
        "{}",
        ran.both()
    );
    project.write("rasp.toml", "[rules]\nswiftlint = \"off\"\n");
    let ran = project.rasp(&["doctor"]);
    assert_eq!(ran.code, Some(0), "{}", ran.both());
    assert!(
        ran.stdout
            .contains("swiftlint skipped (turned off in the config)"),
        "{}",
        ran.both()
    );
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
    project.write(
        "rasp.toml",
        "[rules]\nrubocop = \"off\"\ndart = \"off\"\n\n[fmt]\noff = [\"rubocop\", \"dart\"]\n",
    );
    let ran = project.rasp(&["init"]);
    assert!(!ran.both().contains("not installed"), "{}", ran.both());
}

#[test]
fn an_empty_path_does_not_hide_a_program_that_is_named() {
    let project = Bare::new(&[("a.rb", "puts 1\n")]);
    let named: &Path = &project.nothing.join("not here");
    let output = project
        .command(&["lint"])
        .env("RASP_RUBOCOP", named)
        .output()
        .unwrap();
    let ran = Ran::new(&output);
    assert_eq!(ran.code, Some(2), "{}", ran.both());
    assert!(ran.stdout.contains("incomplete"), "{}", ran.both());
    assert!(!ran.both().contains("is not installed"), "{}", ran.both());
    assert!(ran.stderr.contains("not here"), "{}", ran.both());
}

#[test]
fn a_formatter_that_is_turned_off_does_not_mind_another_owner() {
    for (config, setting, file, tool) in [
        (
            "build.gradle.kts",
            "plugins { id(\"com.ncorti.ktfmt.gradle\") }\n",
            "a.kt",
            "ktlint",
        ),
        (".swiftformat", "--indent 2\n", "a.swift", "swift-format"),
    ] {
        let off = format!("[fmt]\noff = [\"{tool}\"]\n");
        let project = Bare::new(&[(config, setting), (file, "x"), ("rasp.toml", &off)]);
        let ran = project.rasp(&["fmt", "--check", "--strict", file]);
        assert_eq!(ran.code, Some(0), "{file}: {}", ran.both());
        let ran = project.piped(
            &["fmt", "--check", "--strict", "--stdin-filepath", file],
            "x",
        );
        assert_eq!(ran.code, Some(0), "{file}: {}", ran.both());
        project.write("rasp.toml", "");
        let ran = project.rasp(&["fmt", "--check", "--strict", file]);
        assert_eq!(ran.code, Some(2), "{file}: {}", ran.both());
        assert!(ran.both().contains("belongs to"), "{file}: {}", ran.both());
    }
}

#[test]
fn a_script_config_that_needs_node_makes_its_run_incomplete() {
    let project = Bare::new(&[
        (
            "oxlint.config.ts",
            "const make = () => ({ rules: {} });\nexport default make();\n",
        ),
        ("a.js", "debugger;\n"),
        ("a.py", "A = 1\n"),
    ]);
    for args in [&["lint"][..], &["lint", "--output-format", "json"]] {
        let ran = project.rasp(args);
        assert_eq!(ran.code, Some(2), "{args:?}: {}", ran.both());
        assert!(ran.stderr.contains("Install Node.js"), "{}", ran.both());
    }
    let ran = project.rasp(&["lint", "--output-format", "json"]);
    assert_eq!(ran.report()["filesChecked"], 1, "{}", ran.both());
    assert_eq!(ran.report()["summary"]["complete"], false);
    let project = Bare::new(&[
        (
            "prettier.config.js",
            "module.exports = (() => ({ semi: Boolean(process.pid) }))();\n",
        ),
        ("a.js", "a()\n"),
    ]);
    let ran = project.rasp(&["fmt", "--check"]);
    assert_eq!(ran.code, Some(2), "{}", ran.both());
    assert!(ran.both().contains("install Node.js"), "{}", ran.both());
}

#[test]
fn init_asks_for_what_a_partly_turned_off_language_still_needs() {
    let go = Bare::new(&[
        ("a.go", "package a\n"),
        ("rasp.toml", "[rules]\ngovet = \"off\"\n"),
    ]);
    let ran = go.rasp(&["init"]);
    assert_eq!(ran.code, Some(0), "{}", ran.both());
    assert!(!ran.stdout.contains("turned off"), "{}", ran.both());
    assert!(!ran.stdout.contains("not installed"), "{}", ran.both());
    for (rules, is_needed) in [
        ("shellcheck = \"off\"\n", false),
        ("\"actionlint/shellcheck\" = \"off\"\n", false),
        (
            "shellcheck = \"off\"\n\"actionlint/shellcheck\" = \"warn\"\n",
            true,
        ),
        (
            "\"actionlint/shellcheck\" = \"off\"\n\n[[overrides]]\nfiles = [\"**\"]\nrules = { actionlint = \"warn\" }\n",
            true,
        ),
    ] {
        let project = Bare::new(&[
            (".github/workflows/ci.yml", "on: push\n"),
            ("rasp.toml", &format!("[rules]\n{rules}")),
        ]);
        let output = project
            .command(&["init"])
            .env("RASP_ACTIONLINT", project.nothing.join("actionlint"))
            .output()
            .unwrap();
        let ran = Ran::new(&output);
        assert_eq!(
            ran.code,
            Some(if is_needed { 2 } else { 0 }),
            "{rules}{}",
            ran.both()
        );
        assert_eq!(
            ran.both().contains("shellcheck"),
            is_needed,
            "{}",
            ran.both()
        );
    }
}

#[test]
fn a_file_the_formatter_could_not_read_is_named_for_what_it_holds() {
    let project = Bare::new(&[
        ("bin.rs", "\0\u{1}"),
        ("README.ru", "text\n"),
        ("good.json", "{}\n"),
    ]);
    std::fs::write(project.root.join("latin.dart"), b"\xff\xfex = 1\n").unwrap();
    for args in [&["fmt", "--check"][..], &["fmt"]] {
        let ran = project.rasp(args);
        let both = ran.both();
        assert_eq!(ran.code, Some(0), "{args:?}: {both}");
        assert!(!both.contains("is not installed"), "{args:?}: {both}");
        assert!(both.contains("bin.rs contains a NUL byte"), "{both}");
        assert!(both.contains("latin.dart could not be read"), "{both}");
    }
}

#[test]
fn ruby_that_only_looks_left_out_needs_rubocop() {
    let config = "AllCops:\n  Exclude:\n    - \"ex/**/*\"\n    - db/schema.rb\n    - \"one/**\"\n    - \"two.rb/**/*\"\n";
    let named = [
        "config.ru",
        "db/other.rb",
        "ex/.hidden/a.rb",
        "one/deep/a.rb",
        "two.rb",
    ];
    let project = Bare::new(&[
        (".rubocop.yml", config),
        ("ex/deep/a.rb", "x  =  1\n"),
        ("db/schema.rb", "x  =  1\n"),
    ]);
    let ran = project.rasp(&["fmt", "--check"]);
    assert_eq!(ran.code, Some(0), "{}", ran.both());
    for name in named {
        project.write(name, "x  =  1\n");
    }
    let ran = project.rasp(&["fmt", "--check"]);
    let both = ran.both();
    assert_eq!(ran.code, Some(2), "{both}");
    for name in named {
        assert!(both.contains(&format!("failed {name}  ")), "{name}: {both}");
    }
    assert_eq!(both.matches("failed ").count(), named.len(), "{both}");
}
