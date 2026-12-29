#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

struct Project {
    root: PathBuf,
    _dir: tempfile::TempDir,
    cache: tempfile::TempDir,
}

struct Ran {
    code: Option<i32>,
    report: Value,
    text: String,
}

impl Ran {
    fn rules(&self) -> Vec<&str> {
        self.report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|found| found["rule"].as_str().unwrap())
            .collect()
    }

    fn skipped(&self) -> Vec<(&str, &str)> {
        self.report["skipped"]
            .as_array()
            .unwrap()
            .iter()
            .map(|file| {
                (
                    file["path"].as_str().unwrap(),
                    file["reason"].as_str().unwrap(),
                )
            })
            .collect()
    }

    fn failed(&self) -> Vec<&str> {
        self.report["failed"]
            .as_array()
            .unwrap()
            .iter()
            .map(|failure| failure["message"].as_str().unwrap())
            .collect()
    }
}

impl Project {
    fn new(files: &[(&str, &[u8])]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        for (name, bytes) in files {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
        Self {
            root,
            _dir: dir,
            cache: tempfile::tempdir().unwrap(),
        }
    }

    fn tool(&self, name: &str, body: &str) -> PathBuf {
        let path = self.cache.path().join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn lint(&self, tool: Option<(&str, &PathBuf)>) -> Ran {
        let first = self.once(tool);
        let second = self.once(tool);
        assert_eq!(first.code, second.code, "{}\n{}", first.text, second.text);
        for part in ["diagnostics", "failed", "skipped"] {
            assert_eq!(first.report[part], second.report[part]);
        }
        second
    }

    fn once(&self, tool: Option<(&str, &PathBuf)>) -> Ran {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        _ = command
            .args(["lint", "--output-format", "json"])
            .current_dir(&self.root)
            .env("RASP_CACHE_DIR", self.cache.path().join("cache"))
            .env_remove("GITHUB_ACTIONS")
            .env_remove("RUSTC_WRAPPER");
        if let Some((name, path)) = tool {
            _ = command.env(name, path);
        }
        let output = command.output().unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        Ran {
            code: output.status.code(),
            report: serde_json::from_slice(&output.stdout)
                .unwrap_or_else(|error| panic!("{error}: {text}")),
            text,
        }
    }
}

const FAKE_GO: &str = r#"case "$1" in
mod)
  case "$PWD" in
  */docs) echo 'diff current/go.mod tidy/go.mod'; exit 1;;
  esac;;
list) printf '{\n\t"Dir": "%s",\n\t"GoFiles": [\n\t\t"main.go"\n\t]\n}\n' "$PWD";;
vet)
  case "$PWD" in
  */fence) echo 'go: error reading go.mod: missing module declaration. To specify the module path:' >&2; exit 1;;
  */docs) echo 'go: warning: "./..." matched no packages' >&2; echo 'no packages to vet' >&2; exit 1;;
  */syntax) echo '# example.com/syntax' >&2; echo "vet: ./s.go:3:9: expected ')', found '{'" >&2; exit 1;;
  */crash) echo 'panic: out of range' >&2; exit 2;;
  */away) echo 'main.go:3:8: module lookup disabled by GOPROXY=off' >&2; exit 1;;
  esac
  printf '{"example.com/app":{"printf":[{"posn":"%s/main.go:3:2","message":"bad call"}]}}\n' "$PWD";;
esac
exit 0"#;

fn modules(names: &[&str]) -> Project {
    let files: Vec<(String, String)> = names
        .iter()
        .flat_map(|name| {
            let source = if *name == "syntax" { "s.go" } else { "main.go" };
            [
                (
                    format!("{name}/go.mod"),
                    format!("module example.com/{name}\n\ngo 1.22\n"),
                ),
                (
                    format!("{name}/{source}"),
                    format!("package {name}\n\nfunc F() {{\n}}\n"),
                ),
            ]
        })
        .filter(|(path, _)| path != "docs/main.go")
        .collect();
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_bytes()))
        .collect();
    Project::new(&files)
}

#[test]
fn a_go_module_that_cannot_be_vetted_keeps_the_findings_of_the_others() {
    let project = modules(&["app", "docs", "syntax"]);
    let go = project.tool("go", FAKE_GO);
    let ran = project.lint(Some(("RASP_GO", &go)));
    assert_eq!(
        ran.rules(),
        ["govet/printf", "govet/compile"],
        "{}",
        ran.text
    );
    assert_eq!(ran.report["diagnostics"][1]["path"], "syntax/s.go");
    assert_eq!(ran.failed(), [""; 0], "{}", ran.text);
    assert_eq!(ran.code, Some(1), "{}", ran.text);

    let project = modules(&["app", "crash"]);
    let go = project.tool("go", FAKE_GO);
    let ran = project.lint(Some(("RASP_GO", &go)));
    assert_eq!(ran.rules(), ["govet/printf"], "{}", ran.text);
    assert_eq!(
        ran.failed(),
        ["go vet could not lint crash/go.mod: panic: out of range"],
        "{}",
        ran.text
    );
    assert_eq!(ran.code, Some(2), "{}", ran.text);
}

#[test]
fn a_go_module_without_its_downloads_is_skipped_and_named() {
    let project = modules(&["app", "away"]);
    let go = project.tool("go", FAKE_GO);
    let ran = project.lint(Some(("RASP_GO", &go)));
    assert_eq!(ran.rules(), ["govet/printf"], "{}", ran.text);
    assert_eq!(
        ran.skipped(),
        [("away/main.go", "waiting for `go mod download`")]
    );
    assert_eq!(ran.code, Some(1), "{}", ran.text);
    assert!(
        ran.text
            .contains("warning: go vet could not load the modules that away/go.mod needs"),
        "{}",
        ran.text
    );
}

#[test]
fn a_go_file_that_waits_for_a_download_still_gets_the_checks_without_types() {
    let project = modules(&["app", "away"]);
    let text = "package away\n\nfunc F(x int) {\n\tx = x\n}\n";
    std::fs::write(project.root.join("away/assign.go"), text).unwrap();
    std::fs::write(
        project.root.join("away/broken.go"),
        "package away\n\nfunc {\n",
    )
    .unwrap();
    let go = project.tool("go", FAKE_GO);
    let ran = project.lint(Some(("RASP_GO", &go)));
    assert_eq!(
        ran.rules(),
        ["govet/printf", "govet/assign", "govet/compile"],
        "{}",
        ran.text
    );
    let wait = "waiting for `go mod download`";
    assert_eq!(
        ran.skipped(),
        ["away/assign.go", "away/broken.go", "away/main.go"].map(|name| (name, wait))
    );
    assert_eq!(ran.code, Some(1), "{}", ran.text);
}

#[test]
fn a_go_mod_without_a_module_line_only_skips_its_files() {
    let project = modules(&["app", "fence"]);
    let go = project.tool("go", FAKE_GO);
    let ran = project.lint(Some(("RASP_GO", &go)));
    assert_eq!(ran.rules(), ["govet/printf"], "{}", ran.text);
    assert_eq!(
        ran.skipped(),
        [("fence/main.go", "below a go.mod without a module line")]
    );
    assert_eq!(ran.code, Some(1), "{}", ran.text);
}

#[test]
fn skipped_files_are_counted_next_to_python_findings() {
    let project = Project::new(&[("a.py", b"x = 1\n"), ("b.md", b"# \xe9\n")]);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("lint")
        .current_dir(&project.root)
        .env("RASP_CACHE_DIR", project.cache.path().join("cache"))
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("Skipped 1 file: 1 not UTF-8 text"), "{text}");
}

#[test]
fn php_with_other_bytes_keeps_its_findings() {
    for text in [
        &b"<?php\n# c\n$a = \"\xe9\";\n"[..],
        b"<?php\n# c\n$a = \"\0\x01\xe9\";\n",
    ] {
        let project = Project::new(&[("a.php", text)]);
        let ran = project.lint(None);
        assert!(
            ran.rules().contains(&"mago/no-hash-comment"),
            "{}",
            ran.text
        );
        assert_eq!(ran.skipped(), [("", ""); 0], "{}", ran.text);
    }
}

#[test]
fn a_go_file_outside_a_module_with_a_syntax_error_is_a_finding() {
    let project = Project::new(&[("a.go", b"package a\n\nfunc F( {\n")]);
    let ran = project.lint(None);
    assert_eq!(ran.rules(), ["govet/compile"], "{}", ran.text);
    assert_eq!(ran.code, Some(1), "{}", ran.text);
}

#[test]
fn a_rust_file_outside_a_package_is_counted() {
    let project = Project::new(&[("a.rs", b"fn main() { let x = ; }\n")]);
    let cargo = project.tool("cargo", "exit 0");
    let ran = project.lint(Some(("RASP_CARGO", &cargo)));
    assert_eq!(
        ran.skipped(),
        [("a.rs", "outside a cargo package, so not linted")]
    );
    assert_eq!(ran.report["filesChecked"], 0, "{}", ran.text);
    assert_eq!(ran.code, Some(0), "{}", ran.text);
}

#[test]
fn crates_that_are_not_downloaded_skip_and_a_broken_build_script_fails() {
    let files: &[(&str, &[u8])] = &[
        ("Cargo.toml", b"[package]\nname = \"a\"\n"),
        ("src/main.rs", b"fn main() {}\n"),
    ];
    let project = Project::new(files);
    let cargo = |error: &str| {
        format!(
            "case \"$1\" in\nlocate-project) echo \"$PWD/Cargo.toml\"; exit 0;;\nesac\necho '{error}' >&2\nexit 101"
        )
    };
    let offline = project.tool(
        "offline",
        &cargo("error: no matching package named `x` found\nhelp: you may wish to retry without `--offline`"),
    );
    let ran = project.lint(Some(("RASP_CARGO", &offline)));
    assert_eq!(
        ran.skipped(),
        [("src/main.rs", "waiting for `cargo fetch`")]
    );
    assert_eq!(ran.code, Some(0), "{}", ran.text);
    let broken = project.tool(
        "broken",
        &cargo("error: failed to run custom build command for `a v0.1.0`"),
    );
    let ran = project.lint(Some(("RASP_CARGO", &broken)));
    assert_eq!(
        ran.failed(),
        [
            "clippy could not lint Cargo.toml: error: failed to run custom build command for `a v0.1.0`"
        ],
        "{}",
        ran.text
    );
    assert_eq!(ran.code, Some(2), "{}", ran.text);
}

#[test]
fn a_format_in_the_hadolint_config_does_not_hide_its_findings() {
    let project = Project::new(&[
        ("Dockerfile", b"FROM debian:12\nRUN cd /tmp && echo hi\n"),
        (".hadolint.yaml", b"format: tty\n"),
    ]);
    let ran = project.lint(None);
    assert_eq!(ran.rules(), ["hadolint/DL3003"], "{}", ran.text);
    assert_eq!(ran.failed(), [""; 0], "{}", ran.text);
}

#[test]
fn every_format_that_hadolint_knows_leaves_its_findings() {
    for format in [
        "tty",
        "json",
        "checkstyle",
        "codeclimate",
        "gitlab_codeclimate",
        "gnu",
        "codacy",
        "sonarqube",
        "sarif",
    ] {
        let value = PathBuf::from(format);
        let config = format!("format: {format}\n");
        let image = b"FROM debian:12\nRUN cd /tmp && echo hi\n";
        let project = Project::new(&[("Dockerfile", image), (".hadolint.yaml", config.as_bytes())]);
        for environment in [None, Some(("HADOLINT_FORMAT", &value))] {
            let ran = project.lint(environment);
            assert_eq!(ran.rules(), ["hadolint/DL3003"], "{format} {}", ran.text);
            assert_eq!(ran.failed(), [""; 0], "{format} {}", ran.text);
        }
    }
}

type Files = &'static [(&'static str, &'static str)];

const LINTERS: [(&str, &str, Files); 13] = [
    (
        "JAVA",
        "checkstyle",
        &[
            ("A.java", "class A {}\n"),
            (
                "checkstyle.xml",
                "<module name=\"Checker\"><module name=\"com.example.Own\"/></module>\n",
            ),
        ],
    ),
    (
        "JAVA",
        "pmd",
        &[
            ("A.java", "class A {}\n"),
            ("rasp.toml", "[lint.java]\nengine = \"pmd\"\n"),
            (
                "pmd.xml",
                "<ruleset name=\"own\" xmlns=\"http://pmd.sourceforge.net/ruleset/2.0.0\"><description>Own</description><rule name=\"Own\" language=\"java\" message=\"Own\" class=\"net.sourceforge.pmd.lang.rule.xpath.XPathRule\"><properties><property name=\"xpath\"><value>//ForStatement</value></property></properties></rule></ruleset>\n",
            ),
        ],
    ),
    (
        "SHELLCHECK",
        "shellcheck",
        &[("a.sh", "#!/bin/sh\necho hi\n")],
    ),
    (
        "BUF",
        "buf",
        &[
            ("buf.yaml", "version: v2\nplugins:\n  - plugin: a\n"),
            ("a.proto", "syntax = \"proto3\";\npackage a;\n"),
        ],
    ),
    ("MAGO", "mago", &[("a.php", "<?php\necho 1;\n")]),
    ("RUBOCOP", "rubocop", &[("a.rb", "puts 1\n")]),
    ("LYCHEE", "lychee", &[("a.md", "# a\n\n[b](b.md)\n")]),
    (
        "TFLINT",
        "tflint",
        &[
            (".tflint.hcl", "plugin \"aws\" {\n  enabled = true\n}\n"),
            ("a.tf", "locals {\n  a = 1\n}\n"),
        ],
    ),
    (
        "CLANG_TIDY",
        "clang-tidy",
        &[("a.c", "int main(void) { return 0; }\n")],
    ),
    (
        "DART",
        "dart",
        &[
            ("pubspec.yaml", "name: a\n"),
            ("lib/a.dart", "int a = 1;\n"),
        ],
    ),
    (
        "GO",
        "go vet",
        &[("go.mod", "module a\n\ngo 1.21\n"), ("a.go", "package a\n")],
    ),
    (
        "CARGO",
        "cargo",
        &[
            ("Cargo.toml", "[package]\nname = \"a\"\n"),
            ("src/lib.rs", ""),
        ],
    ),
    (
        "CARGO",
        "clippy",
        &[
            ("Cargo.toml", "[package]\nname = \"b\"\n"),
            ("src/lib.rs", ""),
        ],
    ),
];
const SILENT_WHEN_CLEAN: [&str; 4] = ["buf", "mago", "clang-tidy", "dart"];
const WITHOUT_LIMIT: [&str; 3] = ["go vet", "cargo", "clippy"];
const PLAIN_TEXT: [&str; 2] = ["clang-tidy", "dart"];

#[test]
fn a_linter_that_gives_no_answer_never_means_no_problems() {
    for (what, body) in [
        ("a crash", "echo boom >&2\nexit 1"),
        ("a kill", "kill -KILL $$"),
        ("nothing at all", "exit 0"),
        ("half of a report", "printf '[{\"code\":\"DL3'\nexit 1"),
        ("half of a report and success", "printf '[{\"code\":\"DL3'"),
        ("an odd exit code", "echo boom >&2\nexit 77"),
        ("an odd exit code without a word", "exit 77"),
        ("no end", "exec sleep 60"),
    ] {
        for (variable, name, files) in LINTERS {
            let excused = (what == "nothing at all" && SILENT_WHEN_CLEAN.contains(&name))
                || (what == "half of a report and success" && PLAIN_TEXT.contains(&name))
                || (what == "no end" && WITHOUT_LIMIT.contains(&name));
            if excused {
                continue;
            }
            let mut files: Vec<(&str, &[u8])> = files
                .iter()
                .map(|(path, text)| (*path, text.as_bytes()))
                .collect();
            if what == "no end" {
                files.retain(|(path, _)| *path != "rasp.toml");
                let limited: &[u8] = if name == "pmd" {
                    b"[limits]\ntimeout = 1\n[lint.java]\nengine = \"pmd\"\n"
                } else {
                    b"[limits]\ntimeout = 1\n"
                };
                files.push(("rasp.toml", limited));
            }
            let project = Project::new(&files);
            let body = if name == "clippy" {
                format!("if [ \"$1\" = metadata ]; then exec cargo \"$@\"; fi\n{body}")
            } else if variable == "JAVA" {
                format!(
                    "case \" $* \" in *\" -version \"*) echo 'openjdk version \"21.0.1\"' >&2; exit 0;; esac\n{body}"
                )
            } else {
                body.to_owned()
            };
            let tool = project.tool("fake", &body);
            let ran = project.lint(Some((&format!("RASP_{variable}"), &tool)));
            let context = format!("{name}, {what}: {}", ran.text);
            assert_eq!(ran.code, Some(2), "{context}");
            assert!(
                ran.failed().iter().any(|failure| {
                    failure.starts_with(if name == "cargo" { "clippy" } else { name })
                        && !failure.trim_end().ends_with(':')
                }),
                "{context}"
            );
            assert_eq!(ran.report["summary"]["complete"], false, "{context}");
            assert!(!ran.text.contains("no problems"), "{context}");
        }
    }
}

#[test]
fn text_that_a_linter_cannot_decode_is_counted() {
    let utf16: Vec<u8> = "# a\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let project = Project::new(&[("a.md", &utf16), ("b.swift", b"// \xe9t\xe9\n")]);
    let ran = project.lint(None);
    assert_eq!(
        ran.skipped(),
        [("a.md", "not UTF-8 text"), ("b.swift", "not UTF-8 text")]
    );
    assert_eq!(
        ran.failed(),
        [
            "cannot check a.md: it is not UTF-8 text",
            "cannot check b.swift: it is not UTF-8 text"
        ]
    );
    assert_eq!(ran.code, Some(2), "{}", ran.text);
}

#[test]
fn a_file_with_a_nul_byte_is_not_called_another_encoding() {
    let project = Project::new(&[
        ("a.md", b"# a\0\n"),
        ("b.swift", b"let a = 1\0\n"),
        ("c.php", b"<?php\necho 1;\0\n"),
    ]);
    let ran = project.lint(None);
    let reason = "contains a NUL byte";
    assert_eq!(
        ran.skipped(),
        [("a.md", reason), ("b.swift", reason), ("c.php", reason)]
    );
    assert!(!ran.text.contains("UTF-8"), "{}", ran.text);
    assert_eq!(ran.code, Some(2), "{}", ran.text);
}

#[cfg(feature = "sql")]
#[test]
fn sql_that_sqruff_reads_only_in_part_is_named_and_fails_the_lint() {
    for text in [&b"SELECX a FORM b;\n"[..], b"select from where ((;\n"] {
        let project = Project::new(&[("a.sql", text)]);
        let ran = project.lint(None);
        assert!(
            ran.text
                .contains("could not lint a.sql: it could not be parsed"),
            "{}",
            ran.text
        );
        assert_eq!(ran.code, Some(2), "{}", ran.text);
    }
}
