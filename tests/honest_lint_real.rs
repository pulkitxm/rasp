use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

struct Project {
    root: PathBuf,
    cache: tempfile::TempDir,
    _dir: tempfile::TempDir,
}

struct Ran {
    code: Option<i32>,
    rules: Vec<(String, String)>,
    skipped: Vec<(String, String)>,
    failed: Vec<String>,
    text: String,
}

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        for (name, text) in files {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Self {
            root,
            cache: tempfile::tempdir().unwrap(),
            _dir: dir,
        }
    }

    fn rasp(&self, args: &[&str]) -> std::process::Output {
        self.command(args).output().unwrap()
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        _ = command
            .args(args)
            .current_dir(&self.root)
            .env("RASP_CACHE_DIR", self.cache.path().join("rasp"))
            .env("GOMODCACHE", self.cache.path().join("go"))
            .env("CARGO_HOME", self.cache.path().join("cargo"))
            .env_remove("CARGO_TARGET_DIR")
            .env_remove("RUSTC_WRAPPER")
            .env_remove("GITHUB_ACTIONS");
        command
    }

    fn lint(&self, paths: &[&str]) -> Ran {
        let output = self.rasp(&[&["lint", "--output-format", "json"], paths].concat());
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let report: Value = serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|error| panic!("{error}: {text}"));
        let pairs = |list: &str, first: &str, second: &str| {
            report[list]
                .as_array()
                .unwrap()
                .iter()
                .map(|item| {
                    (
                        item[first].as_str().unwrap().to_owned(),
                        item[second].as_str().unwrap().to_owned(),
                    )
                })
                .collect()
        };
        Ran {
            code: output.status.code(),
            rules: pairs("diagnostics", "path", "rule"),
            skipped: pairs("skipped", "path", "reason"),
            failed: report["failed"]
                .as_array()
                .unwrap()
                .iter()
                .map(|failure| failure["message"].as_str().unwrap().to_owned())
                .collect(),
            text,
        }
    }
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(first, second)| ((*first).to_owned(), (*second).to_owned()))
        .collect()
}

fn has_go() -> bool {
    let found = Command::new("go").arg("version").output().is_ok();
    assert!(
        found || std::env::var_os("CI").is_none(),
        "these tests need Go"
    );
    found
}

const PACKAGE: &str = "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2021\"\n";
const MODULE: &str = "module example.com/m\n\ngo 1.21\n";

#[test]
fn a_rust_file_that_no_target_compiles_is_counted() {
    let project = Project::new(&[
        ("Cargo.toml", PACKAGE),
        ("src/lib.rs", "#[path = \"in here/b.rs\"]\nmod b;\n"),
        ("src/in here/b.rs", ""),
        ("src/orphan.rs", "fn (((\n"),
        ("tests/t.rs", "#[test]\nfn t() {}\n"),
        ("build.rs", "fn main() {}\n"),
    ]);
    for _ in 0..2 {
        let ran = project.lint(&[]);
        assert_eq!(
            ran.skipped,
            pairs(&[(
                "src/orphan.rs",
                "not compiled by any target of its package here"
            )]),
            "{}",
            ran.text
        );
        assert_eq!(ran.code, Some(0), "{}", ran.text);
    }
}

#[test]
fn an_error_in_a_file_that_was_not_named_still_stops_the_run() {
    let project = Project::new(&[
        ("Cargo.toml", PACKAGE),
        ("src/lib.rs", "mod a;\nmod b;\n"),
        ("src/a.rs", ""),
        ("src/b.rs", "fn f() -> i32 {\n    \"\"\n}\n"),
    ]);
    let ran = project.lint(&["src/a.rs"]);
    assert_eq!(ran.code, Some(2), "{}", ran.text);
    assert_eq!(ran.failed.len(), 1, "{}", ran.text);
    assert!(ran.failed[0].contains("src/b.rs:2:5"), "{}", ran.text);
}

#[test]
fn a_mistake_in_clippy_toml_is_not_all_well() {
    let project = Project::new(&[
        ("Cargo.toml", PACKAGE),
        ("clippy.toml", "bogus = 1\n"),
        ("src/lib.rs", ""),
    ]);
    let ran = project.lint(&[]);
    assert_eq!(ran.code, Some(2), "{}", ran.text);
    assert!(ran.failed[0].contains("clippy.toml:1:1"), "{}", ran.text);
}

#[test]
fn packages_that_cargo_does_not_build_are_counted() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"a\"]\nresolver = \"2\"\n",
        ),
        ("a/Cargo.toml", PACKAGE),
        ("a/src/lib.rs", ""),
        ("fuzz/Cargo.toml", &PACKAGE.replace("\"a\"", "\"fuzz\"")),
        ("fuzz/src/lib.rs", ""),
        ("loose.rs", "fn main() {}\n"),
    ]);
    let ran = project.lint(&["a", "fuzz"]);
    assert_eq!(
        ran.skipped,
        pairs(&[(
            "fuzz/src/lib.rs",
            "in a package that its workspace does not list"
        )]),
        "{}",
        ran.text
    );
    assert_eq!(ran.code, Some(0), "{}", ran.text);
}

#[test]
fn crates_that_cargo_must_fetch_are_waited_for() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            &format!("{PACKAGE}[dependencies]\nb = {{ git = \"https://example.com/b\" }}\n"),
        ),
        ("src/lib.rs", ""),
    ]);
    let ran = project.lint(&[]);
    assert_eq!(
        ran.skipped,
        pairs(&[("src/lib.rs", "waiting for `cargo fetch`")]),
        "{}",
        ran.text
    );
    assert_eq!(ran.code, Some(0), "{}", ran.text);
}

#[test]
fn a_pipeline_names_skipped_files_and_does_not_remember_a_run_that_waits() {
    let project = Project::new(&[
        ("rasp.toml", "[tasks.lint]\nstep = \"lint\"\n"),
        (
            "Cargo.toml",
            &format!("{PACKAGE}[dependencies]\nb = {{ git = \"https://example.com/b\" }}\n"),
        ),
        ("src/lib.rs", ""),
    ]);
    for _ in 0..2 {
        let output = project.rasp(&["run", "lint"]);
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(text.contains("(0 cached)"), "{text}");
        assert!(
            text.contains("Skipped 1 file: 1 waiting for `cargo fetch`"),
            "{text}"
        );
    }
}

#[test]
fn go_errors_are_found_in_every_package_of_a_module() {
    if !has_go() {
        return;
    }
    let project = Project::new(&[
        ("go.mod", MODULE),
        ("a/a.go", "package a\n"),
        (
            "b/b.go",
            "package b\n\nfunc F() int { return undefined1 }\n",
        ),
        (
            "c/c.go",
            "package c\n\ntype I interface{ M(int) }\ntype T struct{}\n\nfunc (T) M() {}\n\nvar _ I = T{}\n",
        ),
        ("d/d.go", "//go:build plan9\n\npackage d\n"),
    ]);
    let ran = project.lint(&[]);
    assert_eq!(
        ran.rules,
        pairs(&[("b/b.go", "govet/compile"), ("c/c.go", "govet/compile")]),
        "{}",
        ran.text
    );
    assert_eq!(
        ran.skipped,
        pairs(&[("d/d.go", "left out of the Go build here")]),
        "{}",
        ran.text
    );
    assert_eq!(ran.failed, [""; 0], "{}", ran.text);
    assert_eq!(ran.code, Some(1), "{}", ran.text);
}

#[test]
fn a_go_import_that_no_download_brings_is_a_finding() {
    if !has_go() {
        return;
    }
    let project = Project::new(&[
        ("go.mod", MODULE),
        (
            "a.go",
            "package m\n\nimport \"example.com/m/gone\"\n\nvar _ = gone.X\n",
        ),
        ("b/b.go", "package b\n"),
    ]);
    let ran = project.lint(&[]);
    assert_eq!(
        ran.rules,
        pairs(&[("a.go", "govet/compile")]),
        "{}",
        ran.text
    );
    assert_eq!(ran.skipped, pairs(&[]), "{}", ran.text);
    assert_eq!(ran.code, Some(1), "{}", ran.text);
}

#[test]
fn correct_go_projects_stay_free_of_failures() {
    if !has_go() {
        return;
    }
    let project = Project::new(&[
        ("go.work", "go 1.21\n\nuse ./x\n"),
        ("x/go.mod", &MODULE.replace("/m", "/x")),
        ("x/x.go", "package x\n"),
        ("tools/go.mod", &MODULE.replace("/m", "/tools")),
        ("tools/t.go", "package tools\n"),
        ("fence/go.mod", ""),
        ("fence/f.go", "package f\n"),
        ("web/go.mod", &MODULE.replace("/m", "/web")),
        (
            "web/w.go",
            "package web\n\nimport _ \"embed\"\n\n//go:embed dist/x.txt\nvar X string\n",
        ),
    ]);
    let ran = project.lint(&[]);
    assert_eq!(ran.failed, [""; 0], "{}", ran.text);
    assert_eq!(ran.rules, [], "{}", ran.text);
    assert_eq!(
        ran.skipped,
        pairs(&[
            ("fence/f.go", "below a go.mod without a module line"),
            ("web/w.go", "waiting for the files that go:embed names"),
        ]),
        "{}",
        ran.text
    );
    assert_eq!(ran.code, Some(0), "{}", ran.text);
}

fn has_c_compiler() -> bool {
    cfg!(target_os = "linux") && Command::new("gcc").arg("--version").output().is_ok()
}

const RETURNS: &str = "pub fn f(x: i32) -> i32 {\n    return x;\n}\n";

fn two_crates(first: &str) -> Project {
    Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"a\", \"b\"]\nresolver = \"2\"\n",
        ),
        ("a/Cargo.toml", PACKAGE),
        ("a/src/lib.rs", first),
        (
            "b/Cargo.toml",
            &format!(
                "{}[dependencies]\na = {{ path = \"../a\" }}\n",
                PACKAGE.replace("\"a\"", "\"b\"")
            ),
        ),
        ("b/src/lib.rs", RETURNS),
    ])
}

#[test]
fn a_crate_behind_an_error_is_never_all_well() {
    for first in [
        "#![deny(clippy::needless_return)]\npub fn g(x: i32) -> i32 {\n    return x;\n}\n",
        "pub fn g() -> i32 {\n    \"\"\n}\n",
    ] {
        let project = two_crates(first);
        for _ in 0..2 {
            let ran = project.lint(&["b"]);
            assert_eq!(ran.code, Some(2), "{}", ran.text);
            assert!(ran.failed[0].contains("a/src/lib.rs"), "{}", ran.text);
            let ran = project.lint(&[]);
            assert_eq!(ran.code, Some(1), "{}", ran.text);
            assert_eq!(
                ran.skipped,
                pairs(&[(
                    "b/src/lib.rs",
                    "not reached, because clippy stopped at an error before"
                )]),
                "{}",
                ran.text
            );
        }
    }
}

#[test]
fn an_error_in_another_crate_does_not_fail_a_file_that_was_linted() {
    let project = two_crates("");
    std::fs::create_dir_all(project.root.join("b/tests")).unwrap();
    std::fs::write(project.root.join("b/tests/t.rs"), "const A: u8 = \"\";\n").unwrap();
    let ran = project.lint(&["a"]);
    assert_eq!(ran.code, Some(0), "{}", ran.text);
    assert_eq!(ran.skipped, [], "{}", ran.text);
}

#[test]
fn a_failing_build_script_is_a_failure_whatever_it_prints() {
    for said in [
        "unclosed {{ in page.hbs",
        "run npm ci --offline first",
        "needs the cargo-clippy wrapper",
        "plain",
    ] {
        let project = Project::new(&[
            ("Cargo.toml", PACKAGE),
            (
                "build.rs",
                &format!(
                    "fn main() {{\n    eprintln!(\"{{}}\", {said:?});\n    std::process::exit(1);\n}}\n"
                ),
            ),
            ("src/lib.rs", ""),
        ]);
        let ran = project.lint(&["src/lib.rs"]);
        assert_eq!(ran.code, Some(2), "{}", ran.text);
        assert!(
            ran.failed[0].contains("custom build command"),
            "{}",
            ran.text
        );
    }
}

#[test]
fn a_path_dependency_that_is_not_there_is_not_waited_for() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            &format!("{PACKAGE}[dependencies]\nb = {{ path = \"b\" }}\n"),
        ),
        ("src/lib.rs", ""),
    ]);
    let ran = project.lint(&[]);
    assert_eq!(ran.code, Some(2), "{}", ran.text);
}

#[test]
fn a_warning_of_the_c_compiler_changes_nothing() {
    if !has_go() || !has_c_compiler() {
        return;
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let project = Project::new(&[
        ("go.mod", MODULE),
        (
            "main.go",
            "package main\n\nimport \"example.com/m/dep\"\n\nfunc main() { _ = dep.F() }\n",
        ),
        (
            "dep/dep.go",
            &format!(
                "package dep\n\n/*\n#warning old header {stamp}\nstatic int call(int a) {{ return a; }}\n*/\nimport \"C\"\n\nfunc F() int {{ return int(C.call(1)) }}\n"
            ),
        ),
    ]);
    for _ in 0..2 {
        let ran = project.lint(&[]);
        assert_eq!(ran.rules, [], "{}", ran.text);
        assert_eq!(ran.code, Some(0), "{}", ran.text);
    }
}

#[test]
fn a_go_package_that_cannot_load_does_not_hide_the_others() {
    if !has_go() {
        return;
    }
    let wrong = "import \"fmt\"\n\nfunc F() {\n\tfmt.Printf(\"%d\", \"a\")\n}\n";
    let project = Project::new(&[
        ("go.mod", MODULE),
        ("ok/a.go", &format!("package ok\n\n{wrong}")),
        (
            "line/a.go",
            &format!(
                "package line\n\n{}",
                wrong.replace("func", "//line expr.y:13\nfunc")
            ),
        ),
        ("broken/x.go", "package broken\n\nvar X = nope\n"),
        (
            "behind/b.go",
            "package behind\n\nimport \"example.com/m/broken\"\n\nvar B = broken.X\n",
        ),
        (
            "web/w.go",
            "package web\n\nimport _ \"embed\"\n\n//go:embed dist/x.txt\nvar X string\n",
        ),
        ("two/x.go", "package x\n"),
        ("two/y.go", "package y\n"),
    ]);
    let ran = project.lint(&[]);
    assert_eq!(
        ran.rules,
        pairs(&[
            ("broken/x.go", "govet/compile"),
            ("line/expr.y", "govet/printf"),
            ("ok/a.go", "govet/printf"),
        ]),
        "{}",
        ran.text
    );
    assert_eq!(
        ran.skipped,
        pairs(&[
            (
                "behind/b.go",
                "not reached, because a package it imports does not compile"
            ),
            ("two/x.go", "in a package that go could not load"),
            ("two/y.go", "in a package that go could not load"),
            ("web/w.go", "waiting for the files that go:embed names"),
        ]),
        "{}",
        ran.text
    );
    assert_eq!(ran.failed.len(), 1, "{}", ran.text);
    assert!(ran.failed[0].contains("found packages x"), "{}", ran.text);
    assert_eq!(ran.code, Some(2), "{}", ran.text);
}

#[test]
fn a_cuda_file_waits_for_the_toolkit() {
    let project = Project::new(&[("a.cu", "__global__ void f(int *a) { a[0] = 1; }\n")]);
    let ran = project.lint(&[]);
    if ran.skipped.is_empty() {
        assert_eq!(ran.failed, [""; 0], "{}", ran.text);
        return;
    }
    assert_eq!(
        ran.skipped,
        pairs(&[(
            "a.cu",
            "waiting for the CUDA toolkit, which it is written for"
        )]),
        "{}",
        ran.text
    );
    assert_eq!(ran.code, Some(0), "{}", ran.text);
}

#[test]
fn templates_and_test_data_are_counted_and_not_judged() {
    let project = Project::new(&[
        ("{{name}}/main.go", "package {{name}}\n"),
        ("testdata/bad.go", "package a\n\nfunc F( {\n"),
        ("tpl/go.mod", "module {{module}}\n"),
        ("tpl/a.go", "package a\n"),
        ("crate/Cargo.toml", "[package]\nname = \"{{name}}\"\n"),
        ("crate/src/lib.rs", ""),
    ]);
    let ran = project.lint(&[]);
    assert_eq!(
        ran.skipped,
        pairs(&[
            ("crate/src/lib.rs", "in the template of a package"),
            ("testdata/bad.go", "in a folder that go vet leaves out"),
            ("tpl/a.go", "in the template of a module"),
            ("{{name}}/main.go", "in the template of a module"),
        ]),
        "{}",
        ran.text
    );
    assert_eq!(ran.rules, [], "{}", ran.text);
    assert_eq!(ran.code, Some(0), "{}", ran.text);
}

#[test]
fn a_pipeline_remembers_a_clean_run_and_none_that_waits_in_any_format() {
    let waiting = format!("{PACKAGE}[dependencies]\nb = {{ git = \"https://example.com/b\" }}\n");
    for (manifest, remembered) in [(waiting.as_str(), false), (PACKAGE, true)] {
        let project = Project::new(&[
            (
                "rasp.toml",
                "[tasks.lint]\nstep = \"lint\"\nargs = [\"--output-format\", \"concise\"]\n",
            ),
            ("Cargo.toml", manifest),
            ("src/lib.rs", "// waiting for v2\n"),
        ]);
        drop(project.rasp(&["run", "lint"]));
        let output = project.rasp(&["run", "lint"]);
        let text = String::from_utf8_lossy(&output.stdout);
        assert_eq!(text.contains("(1 cached)"), remembered, "{text}");
    }
}

#[test]
fn broken_sql_is_a_finding_and_another_dialect_fails_the_lint() {
    let project = Project::new(&[
        ("open.sql", "SELECT ARRAY[1, 2 FROM b;\n"),
        ("tag.sql", "SELECT (a FROM b; -- {{ note }}\n"),
        ("other.sql", "CREATE TABLE a (b int) FROBNICATE zz;\n"),
    ]);
    for _ in 0..2 {
        let ran = project.lint(&[]);
        assert_eq!(
            ran.rules,
            pairs(&[("open.sql", "sqruff/????"), ("tag.sql", "sqruff/????")]),
            "{}",
            ran.text
        );
        assert!(
            ran.text.contains(
                "sqruff could not lint other.sql: it could not be parsed as ansi SQL at line 1"
            ),
            "{}",
            ran.text
        );
        assert_eq!(ran.code, Some(2), "{}", ran.text);
    }
}

#[test]
fn a_denied_lint_does_not_vouch_for_files_that_were_not_compiled() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            &format!("{PACKAGE}\n[lints.clippy]\nneedless_return = \"deny\"\n"),
        ),
        (
            "src/lib.rs",
            "mod a;\npub fn f() -> bool {\n    return a::A;\n}\n",
        ),
        ("src/a.rs", "pub const A: bool = true;\n"),
        ("src/bin/x.rs", "fn main() {\n    let _x: i32 = \"\";\n}\n"),
        ("src/orphan.rs", "fn (((\n"),
    ]);
    let ran = project.lint(&["src/bin/x.rs", "src/orphan.rs"]);
    assert_eq!(ran.code, Some(2), "{}", ran.text);
    assert_eq!(ran.skipped.len(), 2, "{}", ran.text);
    let ran = project.lint(&[]);
    assert_eq!(ran.code, Some(1), "{}", ran.text);
    let not_reached = "not reached, because clippy stopped at an error before";
    assert_eq!(
        ran.skipped,
        pairs(&[
            ("src/bin/x.rs", not_reached),
            (
                "src/orphan.rs",
                "not compiled by any target of its package here"
            )
        ]),
        "{}",
        ran.text
    );
}

#[test]
fn a_member_without_a_target_does_not_silence_its_workspace() {
    for (member, manifest) in [
        ("b", PACKAGE.replace("\"a\"", "\"b\"")),
        ("{{project}}", PACKAGE.replace("\"a\"", "\"{{project}}\"")),
    ] {
        let project = Project::new(&[
            (
                "Cargo.toml",
                &format!("[workspace]\nmembers = [\"a\", \"{member}\"]\n"),
            ),
            ("a/Cargo.toml", PACKAGE),
            ("a/src/lib.rs", "pub fn f() -> i32 {\n    \"\"\n}\n"),
            (&format!("{member}/Cargo.toml"), &manifest),
            (&format!("{member}/src/helper.rs"), ""),
        ]);
        let ran = project.lint(&[]);
        assert_eq!(ran.code, Some(2), "{}", ran.text);
        assert!(
            ran.failed.iter().any(|failure| failure.contains(member)),
            "{}",
            ran.text
        );
        assert!(ran.text.contains("\"filesChecked\": 0"), "{}", ran.text);
    }
}

#[test]
fn a_source_outside_its_package_is_linted_with_it() {
    let project = Project::new(&[
        ("a/Cargo.toml", PACKAGE),
        (
            "a/src/lib.rs",
            "#[path = \"../../shared/s.rs\"]\npub mod s;\n",
        ),
        ("shared/s.rs", "pub fn f() -> bool {\n    return true;\n}\n"),
        ("shared/other.rs", ""),
    ]);
    let ran = project.lint(&[]);
    assert_eq!(
        ran.rules,
        pairs(&[("shared/s.rs", "clippy/needless_return")]),
        "{}",
        ran.text
    );
    assert_eq!(
        ran.skipped,
        pairs(&[("shared/other.rs", "outside a cargo package, so not linted")]),
        "{}",
        ran.text
    );
}

#[test]
fn a_go_package_whose_tests_cannot_load_is_counted_and_waited_for() {
    if !has_go() {
        return;
    }
    let project = Project::new(&[
        (
            "rasp.toml",
            &format!(
                "[tasks.outer]\nrun = '\"{}\" run lint'\ninputs = [\"**\"]\n",
                env!("CARGO_BIN_EXE_rasp").replace('\\', "/")
            ),
        ),
        (
            "go.mod",
            &format!("{MODULE}\nrequire github.com/pkg/errors v0.9.1\n"),
        ),
        (
            "go.sum",
            "github.com/pkg/errors v0.9.1 h1:FEBLx1zS214owpjy7qsBeixbURkuhQAwrK5UwLGTwt4=\ngithub.com/pkg/errors v0.9.1/go.mod h1:bwawxfHBFNV+L2hUp1rHADufV3IMtnDRdf1r5NINEl0=\n",
        ),
        ("ok/a.go", "package ok\n"),
        ("web/w.go", "package web\n"),
        (
            "web/w_test.go",
            "package web\n\nimport _ \"github.com/pkg/errors\"\n",
        ),
    ]);
    let ran = project.lint(&[]);
    let wait = "waiting for `go mod download`";
    assert_eq!(
        ran.skipped,
        pairs(&[("web/w_test.go", wait)]),
        "{}",
        ran.text
    );
    for task in ["lint", "lint", "outer", "outer"] {
        let output = project.rasp(&["run", task]);
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        assert!(text.contains("(0 cached)"), "{task}: {text}");
        assert!(output.status.success(), "{task}: {text}");
    }
}

#[test]
fn go_names_the_file_that_uses_an_internal_package() {
    if !has_go() {
        return;
    }
    let project = Project::new(&[
        ("go.mod", MODULE),
        ("other/internal/x/x.go", "package x\n"),
        (
            "intr/a.go",
            "package intr\n\nimport _ \"example.com/m/other/internal/x\"\n",
        ),
    ]);
    let ran = project.lint(&[]);
    assert_eq!(
        ran.rules,
        pairs(&[("intr/a.go", "govet/compile")]),
        "{}",
        ran.text
    );
}

#[test]
fn modules_of_one_go_workspace_share_their_findings() {
    if !has_go() {
        return;
    }
    let project = Project::new(&[
        ("go.work", "go 1.21\n\nuse (\n\t./a\n\t./b\n)\n"),
        ("a/go.mod", "module example.com/a\n\ngo 1.21\n"),
        ("a/a.go", "package a\n\nfunc F() int { return \"\" }\n"),
        (
            "b/go.mod",
            "module example.com/b\n\ngo 1.21\n\nrequire example.com/a v0.0.0 // see {{docs}}\n",
        ),
        (
            "b/b.go",
            "package b\n\nimport \"example.com/a\"\n\nvar B = a.F()\n",
        ),
    ]);
    let ran = project.lint(&[]);
    assert_eq!(
        ran.rules,
        pairs(&[("a/a.go", "govet/compile")]),
        "{}",
        ran.text
    );
    assert_eq!(ran.code, Some(1), "{}", ran.text);
    std::fs::write(
        project.root.join("a/a.go"),
        "package a\n\nfunc F() int { return 1 }\n",
    )
    .unwrap();
    let ran = project.lint(&[]);
    assert_eq!(ran.code, Some(0), "{}", ran.text);
    assert!(
        ran.text
            .contains("could not check whether b/go.mod is tidy: it requires a module that only go.work provides"),
        "{}",
        ran.text
    );
}

#[cfg(unix)]
#[test]
fn cgo_without_a_compiler_is_waited_for() {
    if !has_go() {
        return;
    }
    let project = Project::new(&[
        ("go.mod", MODULE),
        ("b/b.go", "package b\n"),
        ("c/a.go", "package c\n\nimport \"C\"\n"),
        ("c/b.go", "package c\n"),
    ]);
    let find = |name: &str| {
        std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|dir| dir.join(name))
            .find(|path| path.is_file())
            .unwrap()
    };
    let tools = tempfile::tempdir().unwrap();
    for name in ["go", "git"] {
        let real = std::fs::canonicalize(find(name)).unwrap();
        std::os::unix::fs::symlink(real, tools.path().join(name)).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json"])
        .current_dir(&project.root)
        .env("RASP_CACHE_DIR", project.cache.path())
        .env("PATH", tools.path())
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        text.contains("waiting for a C compiler, which its cgo code needs"),
        "{text}"
    );
}

const DENIED: &str = "[lints.clippy]\nneedless_return = \"deny\"\n";

fn package(name: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n")
}

#[test]
fn a_denied_lint_in_a_file_that_two_targets_share_stops_neither() {
    let project = Project::new(&[
        ("Cargo.toml", &format!("{}{DENIED}", package("one"))),
        ("tests/a.rs", "mod common;\n"),
        ("tests/b.rs", "mod common;\n"),
        (
            "tests/common/mod.rs",
            "pub fn c() -> i32 {\n    return 2;\n}\n",
        ),
    ]);
    let all = project.lint(&[]);
    assert_eq!(all.skipped, [], "{}", all.text);
    assert_eq!(all.code, Some(1), "{}", all.text);
    for name in ["tests/a.rs", "tests/b.rs"] {
        let ran = project.lint(&[name]);
        assert_eq!(ran.code, Some(0), "{}", ran.text);
        assert!(
            ran.text
                .contains("clippy also stopped at tests/common/mod.rs"),
            "{}",
            ran.text
        );
    }
}

#[test]
fn a_build_folder_of_its_own_does_not_hide_what_clippy_read() {
    let project = Project::new(&[
        ("Cargo.toml", &format!("{}{DENIED}", package("one"))),
        (".cargo/config.toml", "[build]\nbuild-dir = \"bd\"\n"),
        ("src/lib.rs", "pub mod m;\npub mod n;\n"),
        ("src/m.rs", "pub fn c() -> i32 {\n    return 2;\n}\n"),
        ("src/n.rs", "pub const N: i32 = 1;\n"),
    ]);
    let ran = project.lint(&["src/n.rs"]);
    assert_eq!(ran.skipped, [], "{}", ran.text);
    assert_eq!(ran.code, Some(0), "{}", ran.text);
}

#[test]
fn a_compile_error_without_a_place_names_its_package() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"3\"\nmembers = [\"a\", \"b\", \"c\"]\nexclude = [\"halt\"]\n",
        ),
        ("a/Cargo.toml", &format!("{}{DENIED}", package("a"))),
        ("a/src/lib.rs", "pub fn c() -> i32 {\n    return 2;\n}\n"),
        (
            "b/Cargo.toml",
            &format!(
                "{}[dependencies]\nhalt = {{ path = \"../halt\" }}\n",
                package("b")
            ),
        ),
        ("b/src/main.rs", "#![no_std]\n#![no_main]\nuse halt as _;\n"),
        ("c/Cargo.toml", &package("c")),
        ("c/src/lib.rs", "pub const N: i32 = 1;\n"),
        ("halt/Cargo.toml", &package("halt")),
        (
            "halt/src/lib.rs",
            "#![no_std]\n#[panic_handler]\nfn halt(_: &core::panic::PanicInfo) -> ! {\n    loop {}\n}\n",
        ),
    ]);
    let whole = project.lint(&["a", "b", "c"]);
    assert_eq!(whole.code, Some(2), "{}", whole.text);
    assert!(
        whole
            .failed
            .iter()
            .any(|said| said.contains("b/Cargo.toml") && said.contains("unwinding")),
        "{}",
        whole.text
    );
    let own = project.lint(&["b"]);
    assert_eq!(own.code, Some(2), "{}", own.text);
    assert_eq!(own.failed.len(), 1, "{}", own.text);
    assert!(own.failed[0].contains("b/Cargo.toml"), "{}", own.text);
    std::fs::write(project.root.join("a/src/lib.rs"), "pub const N: i32 = 1;\n").unwrap();
    let other = project.lint(&["c"]);
    assert_eq!(other.failed, [""; 0], "{}", other.text);
    assert_eq!(other.code, Some(0), "{}", other.text);
    assert!(
        other.text.contains("clippy also stopped at b/Cargo.toml"),
        "{}",
        other.text
    );
}

#[test]
fn a_rust_file_that_is_only_read_as_text_is_counted() {
    let project = Project::new(&[
        ("Cargo.toml", &package("one")),
        (
            "src/lib.rs",
            "pub const A: &str = include_str!(\"tpl.rs\");\n",
        ),
        ("src/tpl.rs", "fn {\n"),
    ]);
    let ran = project.lint(&[]);
    assert_eq!(
        ran.skipped,
        pairs(&[(
            "src/tpl.rs",
            "only read as text by an include_str! or include_bytes!"
        )]),
        "{}",
        ran.text
    );
    assert_eq!(ran.code, Some(0), "{}", ran.text);
}

#[test]
fn a_rust_file_of_two_packages_is_reported_once() {
    let shared = "#[path = \"../../shared/x.rs\"]\npub mod x;\n";
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"3\"\nmembers = [\"one\", \"two\"]\n",
        ),
        ("one/Cargo.toml", &format!("{}{DENIED}", package("one"))),
        ("one/src/lib.rs", shared),
        ("two/Cargo.toml", &format!("{}{DENIED}", package("two"))),
        ("two/src/lib.rs", shared),
        ("shared/x.rs", "pub fn c() -> i32 {\n    return 2;\n}\n"),
    ]);
    let ran = project.lint(&[]);
    assert_eq!(
        ran.rules,
        pairs(&[("shared/x.rs", "clippy/needless_return")]),
        "{}",
        ran.text
    );
    let fixed = project.lint(&["--fix"]);
    assert_eq!(fixed.code, Some(0), "{}", fixed.text);
    let text = std::fs::read_to_string(project.root.join("shared/x.rs")).unwrap();
    assert_eq!(text, "pub fn c() -> i32 {\n    2\n}\n");
}

#[test]
fn a_tidy_failure_that_the_workspace_does_not_explain_is_told() {
    if !has_go() {
        return;
    }
    let project = Project::new(&[
        ("go.work", "go 1.22\n\nuse (\n\t./x\n\t./y\n)\n"),
        (
            "x/go.mod",
            "module example.com/x\n\ngo 1.22\n\nrequire example.com/y v0.0.0\n\nreplace example.com/y => ../y\n",
        ),
        ("x/x.go", "package x\n\nimport _ \"example.com/y\"\n"),
        (
            "x/w_windows.go",
            "package x\n\nimport _ \"example.org/gone/foo\"\n",
        ),
        ("y/go.mod", "module example.com/y\n\ngo 1.22\n"),
        ("y/y.go", "package y\n"),
    ]);
    let ran = project.lint(&[]);
    assert!(
        ran.text
            .contains("could not check whether x/go.mod is tidy"),
        "{}",
        ran.text
    );
}

#[test]
fn one_go_syntax_error_is_one_finding() {
    if !has_go() {
        return;
    }
    let project = Project::new(&[
        ("go.work", "go 1.22\n\nuse (\n\t./x\n\t./y\n)\n"),
        ("x/go.mod", "module example.com/x\n\ngo 1.22\n"),
        ("x/x.go", "package x\n\nimport _ \"example.com/y\"\n"),
        ("y/go.mod", "module example.com/y\n\ngo 1.22\n"),
        ("y/y.go", "package y\n\nfunc {\n}\n"),
    ]);
    let ran = project.lint(&[]);
    assert_eq!(
        ran.rules,
        pairs(&[("y/y.go", "govet/compile")]),
        "{}",
        ran.text
    );
}

#[test]
fn a_go_syntax_error_below_an_import_that_is_not_there_is_shown() {
    if !has_go() {
        return;
    }
    let project = Project::new(&[
        ("go.mod", MODULE),
        (
            "a.go",
            "package a\n\nimport _ \"example.com/m/nosub\"\n\nfunc F() int {\n\treturn 1 +\n}\n",
        ),
    ]);
    let ran = project.lint(&[]);
    assert!(
        ran.text.contains("expected operand"),
        "{:?}\n{}",
        ran.rules,
        ran.text
    );
}

#[test]
fn only_files_that_cgo_leaves_out_are_blamed_on_cgo() {
    if !has_go() {
        return;
    }
    let project = Project::new(&[
        ("go.mod", "module example.com/x\n\ngo 1.22\n"),
        ("x.go", "package x\n"),
        ("c.go", "package x\n\nimport \"C\"\n"),
        ("c_plan9.go", "package x\n\nimport \"C\"\n"),
        (
            "list_plan9.go",
            "package x\n\nvar L = []string{\n\t\"C\",\n}\n",
        ),
    ]);
    let file = project.root.join("goenv");
    std::fs::write(&file, "CGO_ENABLED=0\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json"])
        .current_dir(&project.root)
        .env("RASP_CACHE_DIR", project.cache.path().join("rasp"))
        .env("GOENV", &file)
        .env_remove("CGO_ENABLED")
        .output()
        .unwrap();
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let skipped: Vec<(&str, &str)> = report["skipped"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            (
                item["path"].as_str().unwrap(),
                item["reason"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        skipped,
        [
            (
                "c.go",
                "left out, because it needs cgo and CGO_ENABLED is 0"
            ),
            ("c_plan9.go", "left out of the Go build here"),
            ("list_plan9.go", "left out of the Go build here"),
        ]
    );
}

#[test]
fn firmware_whose_tests_cannot_be_built_is_linted() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            &format!("{}[profile.dev]\npanic = \"abort\"\n", package("one")),
        ),
        (
            "src/main.rs",
            "#![no_std]\n#![no_main]\nmod led;\n\n#[panic_handler]\nfn halt(_: &core::panic::PanicInfo) -> ! {\n    led::on();\n    loop {}\n}\n",
        ),
        ("src/led.rs", "pub const fn on() {}\n"),
    ]);
    let ran = project.lint(&[]);
    assert_eq!(ran.failed, [""; 0], "{}", ran.text);
    assert_eq!(ran.skipped, [], "{}", ran.text);
    assert_eq!(ran.code, Some(0), "{}", ran.text);
}

#[test]
fn terraform_files_whose_config_cannot_load_do_not_count_as_linted() {
    let variable = "variable \"a\" {\n  type = string\n}\n";
    let project = Project::new(&[
        ("good/main.tf", variable),
        ("own/main.tf", variable),
        (
            "own/.tflint.hcl",
            "plugin \"not-there\" {\n  enabled = true\n}\n",
        ),
    ]);
    let ran = project.lint(&[]);
    assert_eq!(ran.code, Some(2), "{}", ran.text);
    assert_eq!(ran.failed.len(), 1, "{}", ran.text);
    assert!(ran.failed[0].contains("own/.tflint.hcl"), "{}", ran.text);
    assert!(ran.text.contains("\"filesChecked\": 1,"), "{}", ran.text);
}

#[test]
fn a_file_that_failed_never_counts_as_checked_next_to_other_languages() {
    let project = Project::new(&[
        ("a.js", "const a = 1;\nconsole.log(a);\n"),
        ("a.py", "x = 1\n"),
        ("own/main.tf", "variable \"a\" {\n  type = string\n}\n"),
        (
            "own/.tflint.hcl",
            "plugin \"not-there\" {\n  enabled = true\n}\n",
        ),
    ]);
    let ran = project.lint(&[]);
    assert_eq!(ran.failed.len(), 1, "{}", ran.text);
    assert!(ran.text.contains("\"filesChecked\": 2,"), "{}", ran.text);
}

fn firmware(files: &[(&str, &str)]) -> Option<Project> {
    let target = "thumbv7em-none-eabi";
    let project = Project::new(files);
    std::fs::write(project.root.join("Cargo.toml"), package("one")).unwrap();
    std::fs::create_dir_all(project.root.join(".cargo")).unwrap();
    std::fs::write(
        project.root.join(".cargo/config.toml"),
        format!("[build]\ntarget = \"{target}\"\n"),
    )
    .unwrap();
    has_rust_target(target).then_some(project)
}

const HALT: &str = "#[panic_handler]\nfn halt(_: &core::panic::PanicInfo) -> ! {\n    loop {}\n}\n";
const NO_HARNESS: &str =
    "in no target that can be built here, where the test harness of Rust is missing";

#[test]
fn firmware_libraries_are_correct_however_they_test() {
    let test = "#[test]\nfn a() {}\n";
    for (library, tests) in [
        (
            "#![no_std]\npub mod led;\n\n#[cfg(test)]\nmod tests;\n",
            "src/tests.rs",
        ),
        (
            "#![cfg_attr(not(test), no_std)]\npub mod led;\n#[cfg(test)]\nmod tests;\n",
            "src/tests.rs",
        ),
        (
            "#![no_std]\npub mod led;\n#[cfg(test)]\nextern crate std;\n#[cfg(test)]\nmod tests;\n",
            "src/tests.rs",
        ),
        ("#![no_std]\npub mod led;\n", "tests/host.rs"),
    ] {
        let Some(project) = firmware(&[
            ("src/lib.rs", library),
            ("src/led.rs", "pub const fn on() {}\n"),
            (tests, test),
        ]) else {
            return;
        };
        let ran = project.lint(&[]);
        assert_eq!(ran.failed, [""; 0], "{}", ran.text);
        assert_eq!(ran.rules, [], "{}", ran.text);
        assert_eq!(ran.skipped, pairs(&[(tests, NO_HARNESS)]), "{}", ran.text);
        assert_eq!(ran.code, Some(0), "{}", ran.text);
        assert_eq!(
            ran.text
                .contains("did not lint the test code of src/lib.rs"),
            library.contains("cfg(test)"),
            "{}",
            ran.text
        );
    }
}

#[test]
fn firmware_that_does_not_build_fails_even_if_its_tests_fail_first() {
    let main = "#![no_std]\n#![no_main]\nmod led;\n";
    let led = ("src/led.rs", "pub const fn on() {}\n");
    for tests in [
        "",
        "#[cfg(test)]\nmod tests {\n    #[test]\n    fn a() {\n        assert_eq!(1, 1);\n    }\n}\n",
        "#[cfg(test)]\n#[panic_handler]\nfn halt(_: &core::panic::PanicInfo) -> ! {\n    loop {}\n}\n",
    ] {
        let Some(project) = firmware(&[("src/main.rs", &format!("{main}{tests}")), led]) else {
            return;
        };
        let ran = project.lint(&[]);
        assert_eq!(ran.code, Some(2), "{}", ran.text);
        assert!(
            ran.failed.iter().any(|said| said.contains("panic_handler")),
            "{}",
            ran.text
        );
    }
}

#[test]
fn a_firmware_program_behind_a_denied_lint_is_not_reached() {
    let Some(project) = firmware(&[
        (
            "src/lib.rs",
            "#![no_std]\n#![deny(clippy::needless_return)]\npub fn f() -> i32 {\n    return 1;\n}\n",
        ),
        (
            "src/main.rs",
            &format!("#![no_std]\n#![no_main]\nmod ui;\n{HALT}"),
        ),
        ("src/ui.rs", "pub fn g(x: i32) -> i32 {\n    return x;\n}\n"),
    ]) else {
        return;
    };
    let ran = project.lint(&["src/ui.rs"]);
    assert_eq!(ran.code, Some(2), "{}", ran.text);
    assert!(ran.failed[0].contains("src/lib.rs:4:5"), "{}", ran.text);
}

#[test]
fn a_member_that_cannot_be_built_here_does_not_fail_its_neighbours() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"tool\", \"fw\"]\nresolver = \"2\"\n",
        ),
        ("tool/Cargo.toml", &package("tool")),
        (
            "tool/src/main.rs",
            "#[cfg(target_os = \"none\")]\nmod other;\nfn main() {\n    println!(\"hello\");\n}\n",
        ),
        ("tool/src/other.rs", "\n"),
        ("fw/Cargo.toml", &package("fw")),
        (
            "fw/src/main.rs",
            &format!("#![no_std]\n#![no_main]\n{HALT}"),
        ),
    ]);
    let ran = project.lint(&["tool"]);
    assert_eq!(ran.failed, [""; 0], "{}", ran.text);
    assert_eq!(
        ran.skipped,
        pairs(&[(
            "tool/src/other.rs",
            "not compiled by any target of its package here"
        )]),
        "{}",
        ran.text
    );
    assert_eq!(ran.code, Some(0), "{}", ran.text);
}

fn has_rust_target(target: &str) -> bool {
    Command::new("rustc")
        .args(["--print", "target-libdir", "--target", target])
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .is_some_and(|folder| std::path::Path::new(folder.trim()).is_dir())
}

#[test]
fn an_error_whose_source_names_the_test_harness_is_a_finding() {
    let project = Project::new(&[
        ("Cargo.toml", &package("one")),
        (
            "src/lib.rs",
            "pub const A: [&str; 1] = [\"can't find crate for `test`\", \"(which `test` depends on)\"];\n",
        ),
    ]);
    let ran = project.lint(&[]);
    assert_eq!(
        ran.rules,
        pairs(&[("src/lib.rs", "rustc/E0308")]),
        "{}",
        ran.text
    );
    assert_eq!(ran.code, Some(1), "{}", ran.text);
}

#[test]
fn an_example_that_the_docs_include_is_no_text() {
    let project = Project::new(&[
        ("Cargo.toml", &package("one")),
        (
            "src/lib.rs",
            "#![doc = include_str!(\"../examples/demo.rs\")]\n#![deny(clippy::needless_return)]\npub fn a() -> i32 {\n    return 1;\n}\n",
        ),
        (
            "examples/demo.rs",
            "fn main() {\n    let _: i32 = \"a\";\n}\n",
        ),
    ]);
    let ran = project.lint(&["examples/demo.rs"]);
    assert_eq!(ran.code, Some(2), "{}", ran.text);
    assert!(ran.failed[0].contains("src/lib.rs:4:5"), "{}", ran.text);
}

#[test]
fn a_dependency_outside_the_run_that_does_not_link_fails_the_run() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"a\", \"b\"]\nresolver = \"2\"\n",
        ),
        (
            "a/Cargo.toml",
            &format!(
                "{}[dependencies]\nb = {{ path = \"../b\" }}\n",
                package("a")
            ),
        ),
        ("a/src/lib.rs", "pub const A: i32 = \"a\";\n"),
        (
            "b/Cargo.toml",
            &format!(
                "{}[lib]\ncrate-type = [\"rlib\", \"cdylib\"]\n",
                package("b")
            ),
        ),
        ("b/src/lib.rs", "#![no_std]\n"),
    ]);
    let ran = project.lint(&["a"]);
    assert_eq!(ran.code, Some(2), "{}", ran.text);
    assert!(
        ran.failed[0].contains("b/Cargo.toml has an error"),
        "{}",
        ran.text
    );
}

#[test]
fn a_proto_file_with_a_missing_import_is_judged_only_by_what_is_certain() {
    let extended = "syntax = \"proto2\";\npackage shop.v1;\nimport \"vendor/base.proto\";\nimport \"google/protobuf/descriptor.proto\";\nextend vendor.Request { optional string shop_id = 1000; }\nextend vendor.Response { optional string shop_name = 1000; }\nextend google.protobuf.FieldOptions { optional vendor.Rules rules = 50001; }\nmessage Item { optional string name = 1 [(rules).min_len = 1]; }\n";
    let project = Project::new(&[
        ("build.gradle", "\n"),
        ("src/main/proto/shop/v1/a.proto", extended),
        (
            "src/main/proto/shop/v1/b.proto",
            "syntax = \"proto3\";\npackage shop.v1;\nimport \"shop/v1/a.proto\";\nmessage B { Item item = 1; }\n",
        ),
    ]);
    let ran = project.lint(&[]);
    assert_eq!(ran.rules, [], "{}", ran.text);
    assert_eq!(ran.skipped.len(), 2, "{}", ran.text);
    assert_eq!(ran.code, Some(0), "{}", ran.text);
    let alone = project.lint(&["src/main/proto/shop/v1/b.proto"]);
    assert_eq!(alone.skipped.len(), 1, "{}", alone.text);
    assert_eq!(alone.code, Some(0), "{}", alone.text);
    std::fs::write(
        project.root.join("src/main/proto/shop/v1/a.proto"),
        format!("{extended}message Item {{}}\n"),
    )
    .unwrap();
    let ran = project.lint(&[]);
    assert_eq!(ran.rules.len(), 1, "{}", ran.text);
    assert_eq!(ran.code, Some(1), "{}", ran.text);
}

#[test]
fn proto_files_that_buf_never_read_do_not_count_as_checked() {
    let project = Project::new(&[
        ("buf.yaml", "version: v9\n"),
        ("a.proto", "syntax = \"proto3\";\n"),
        ("b.proto", "syntax = \"proto3\";\n"),
    ]);
    let ran = project.lint(&[]);
    assert_eq!(ran.code, Some(2), "{}", ran.text);
    assert!(ran.text.contains("\"filesChecked\": 0,"), "{}", ran.text);
}

#[test]
fn a_missing_header_of_the_project_in_a_cuda_file_is_a_finding() {
    let project = Project::new(&[
        ("a.cu", "#include \"cuda_helpers.h\"\n"),
        (
            ".clang-tidy",
            "Checks: 'clang-diagnostic-*'\nExtraArgs: ['-nocudainc', '-nocudalib']\n",
        ),
    ]);
    let ran = project.lint(&[]);
    assert_eq!(ran.skipped, [], "{}", ran.text);
    assert_eq!(ran.code, Some(1), "{}", ran.text);
}

const LOGIC: &str = "#![no_std]\npub fn on() -> u32 {\n    1\n}\n#[cfg(test)]\nmod unit;\n";

fn logic_and_firmware(unit: &str, host: &str) -> Project {
    Project::new(&[
        (
            "Cargo.toml",
            &format!("{}[profile.dev]\npanic = \"abort\"\n", package("one")),
        ),
        ("src/lib.rs", LOGIC),
        ("src/unit.rs", unit),
        ("tests/host.rs", host),
        ("src/main.rs", &format!("#![no_std]\n#![no_main]\n{HALT}")),
    ])
}

#[test]
fn a_program_without_a_harness_does_not_hide_errors_in_other_tests() {
    let unit = "#[test]\nfn a() {\n    assert_eq!(super::on(), 1);\n}\n";
    let host = "#[test]\nfn a() {\n    assert_eq!(one::on(), 1);\n}\n";
    let ran = logic_and_firmware(unit, host).lint(&[]);
    assert_eq!(ran.skipped, [], "{}", ran.text);
    assert_eq!(ran.code, Some(0), "{}", ran.text);
    let broken = |text: &str| text.replace("on()", "off()");
    let ran = logic_and_firmware(&broken(unit), &broken(host)).lint(&[]);
    assert_eq!(
        ran.rules,
        pairs(&[
            ("src/unit.rs", "rustc/E0425"),
            ("tests/host.rs", "rustc/E0425")
        ]),
        "{}",
        ran.text
    );
    assert_eq!(ran.code, Some(1), "{}", ran.text);
}

#[test]
fn a_fix_keeps_an_import_that_only_tests_use() {
    let unit = "use super::*;\n#[test]\nfn a() {\n    assert_eq!(max(on(), 2), 2);\n}\n";
    let library = LOGIC.replacen('\n', "\nuse core::cmp::max;\n", 1);
    let project = logic_and_firmware(unit, "\n");
    std::fs::write(project.root.join("src/lib.rs"), &library).unwrap();
    drop(project.lint(&["--fix"]));
    let after = std::fs::read_to_string(project.root.join("src/lib.rs")).unwrap();
    assert_eq!(after, library);
    let Some(project) = firmware(&[("src/lib.rs", &library), ("src/unit.rs", unit)]) else {
        return;
    };
    drop(project.lint(&["--fix"]));
    let after = std::fs::read_to_string(project.root.join("src/lib.rs")).unwrap();
    assert_eq!(after, library);
}

#[test]
fn a_file_behind_a_broken_dependency_is_not_reached() {
    let workspace = "[workspace]\nmembers = [\"app\", \"kit\"]\nresolver = \"2\"\n";
    let kit = "[dev-dependencies]\nkit = { path = \"../kit\" }\n";
    let tool = "[features]\ndefault = [\"cli\"]\ncli = []\n[[bin]]\nname = \"tool\"\npath = \"src/lib.rs\"\nrequired-features = [\"cli\"]\n[dependencies]\nkit = { path = \"../kit\" }\n";
    for (manifest, library) in [
        (kit, "#[cfg(test)]\nmod checks;\n"),
        (tool, "mod checks;\nfn main() {}\n"),
    ] {
        let project = Project::new(&[
            ("Cargo.toml", workspace),
            ("app/Cargo.toml", &format!("{}{manifest}", package("app"))),
            ("app/src/lib.rs", library),
            ("app/src/checks.rs", "pub const N: u32 = \"\";\n"),
            ("kit/Cargo.toml", &package("kit")),
            ("kit/src/lib.rs", "pub const N: u32 = \"\";\n"),
        ]);
        let ran = project.lint(&["app"]);
        assert_eq!(ran.code, Some(2), "{}", ran.text);
        assert!(
            ran.failed[0].contains("kit/src/lib.rs:1:20 has an error that stops it"),
            "{}",
            ran.text
        );
    }
}

#[test]
fn a_development_dependency_that_needs_std_only_costs_the_tests() {
    let Some(project) = firmware(&[
        ("src/lib.rs", LOGIC),
        ("src/unit.rs", "#[test]\nfn a() {}\n"),
        ("tests/host.rs", "#[test]\nfn a() {}\n"),
        (
            "kit/src/lib.rs",
            "pub fn say() {\n    println!(\"a\");\n}\n",
        ),
    ]) else {
        return;
    };
    std::fs::write(project.root.join("kit/Cargo.toml"), package("kit")).unwrap();
    std::fs::write(
        project.root.join("Cargo.toml"),
        format!(
            "{}[dev-dependencies]\nkit = {{ path = \"kit\" }}\n[workspace]\nexclude = [\"kit\"]\n",
            package("one")
        ),
    )
    .unwrap();
    let ran = project.lint(&["src", "tests"]);
    assert_eq!(ran.failed, [""; 0], "{}", ran.text);
    assert_eq!(
        ran.skipped,
        pairs(&[("src/unit.rs", NO_HARNESS), ("tests/host.rs", NO_HARNESS)]),
        "{}",
        ran.text
    );
    assert_eq!(ran.code, Some(0), "{}", ran.text);
}

#[test]
fn targets_without_tests_are_complete_without_them() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"app\", \"bad\"]\nresolver = \"2\"\n",
        ),
        (
            "app/Cargo.toml",
            &format!(
                "{}[features]\nextra = []\n[lib]\ntest = false\nbench = false\n[[test]]\nname = \"slow\"\ntest = false\n",
                package("app")
            ),
        ),
        (
            "app/src/lib.rs",
            "#[cfg(feature = \"extra\")]\npub mod extra;\n",
        ),
        ("app/src/extra.rs", "\n"),
        ("app/tests/slow.rs", "\n"),
        ("bad/Cargo.toml", &package("bad")),
        ("bad/src/lib.rs", "pub const N: u32 = \"\";\n"),
    ]);
    let ran = project.lint(&["app"]);
    assert_eq!(ran.failed, [""; 0], "{}", ran.text);
    let reason = "not compiled by any target of its package here";
    assert_eq!(
        ran.skipped,
        pairs(&[("app/src/extra.rs", reason), ("app/tests/slow.rs", reason)]),
        "{}",
        ran.text
    );
    assert_eq!(ran.code, Some(0), "{}", ran.text);
}

#[test]
fn test_code_behind_a_broken_dependency_is_never_all_well_and_never_harmed() {
    let library = "use std::cmp::max;\npub const N: u32 = 1;\n#[cfg(test)]\nmod tests {\n    use super::*;\n    #[test]\n    fn a() {\n        assert_eq!(max(N, kit::N), 1);\n    }\n}\n";
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"app\", \"kit\"]\nresolver = \"2\"\n",
        ),
        (
            "app/Cargo.toml",
            &format!(
                "{}[dev-dependencies]\nkit = {{ path = \"../kit\" }}\n",
                package("app")
            ),
        ),
        ("app/src/lib.rs", library),
        ("kit/Cargo.toml", &package("kit")),
        (
            "kit/src/lib.rs",
            "#![deny(clippy::approx_constant)]\npub const N: u32 = 1;\npub const P: f64 = 3.14;\n",
        ),
    ]);
    drop(project.lint(&["--fix"]));
    let path = project.root.join("app/src/lib.rs");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), library);
    std::fs::write(&path, library.replace("use std::cmp::max;\n", "")).unwrap();
    let ran = project.lint(&["app"]);
    assert_eq!(
        ran.skipped,
        pairs(&[(
            "app/src/lib.rs",
            "without its test code, because clippy stopped at an error before"
        )]),
        "{}",
        ran.text
    );
    assert_eq!(ran.code, Some(2), "{}", ran.text);
}

#[test]
fn a_fix_still_removes_an_import_next_to_a_denied_lint_elsewhere() {
    let project = Project::new(&[
        ("Cargo.toml", &package("one")),
        (
            "src/lib.rs",
            "#![deny(clippy::approx_constant)]\nuse std::cmp::max;\npub const P: f64 = 3.14;\n",
        ),
    ]);
    drop(project.lint(&["--fix"]));
    let after = std::fs::read_to_string(project.root.join("src/lib.rs")).unwrap();
    assert!(!after.contains("max"), "{after}");
}

#[test]
fn a_feature_that_only_tests_switch_on_does_not_fail_firmware() {
    let Some(project) = firmware(&[
        ("fw/src/lib.rs", LOGIC),
        ("fw/src/unit.rs", "#[test]\nfn a() {}\n"),
        (
            "kit/src/lib.rs",
            "#![no_std]\n#[cfg(feature = \"std\")]\nextern crate std;\npub const N: u32 = 1;\n",
        ),
    ]) else {
        return;
    };
    let write = |name: &str, text: &str| std::fs::write(project.root.join(name), text).unwrap();
    write(
        "Cargo.toml",
        "[workspace]\nmembers = [\"fw\", \"kit\"]\nresolver = \"2\"\n",
    );
    write(
        "kit/Cargo.toml",
        &format!("{}[features]\nstd = []\n", package("kit")),
    );
    write(
        "fw/Cargo.toml",
        &format!(
            "{}[dependencies]\nkit = {{ path = \"../kit\" }}\n[dev-dependencies]\nkit = {{ path = \"../kit\", features = [\"std\"] }}\n",
            package("fw")
        ),
    );
    let ran = project.lint(&[]);
    assert_eq!(ran.failed, [""; 0], "{}", ran.text);
    assert_eq!(ran.rules, [], "{}", ran.text);
    assert_eq!(
        ran.skipped,
        pairs(&[("fw/src/unit.rs", NO_HARNESS)]),
        "{}",
        ran.text
    );
    assert_eq!(ran.code, Some(0), "{}", ran.text);
}

const TESTED: &str = "pub fn two() -> u32 {\n    2\n}\n#[cfg(test)]\nmod tests {\n    use super::two;\n    #[test]\n    fn a() {\n        assert_eq!(two(), 2);\n    }\n}\n";
const USES_KIT: &str = "use std::cmp::max;\n#[cfg(test)]\nmod tests {\n    use super::*;\n    #[test]\n    fn a() {\n        assert_eq!(max(1, kit::N), 1);\n    }\n}\n";
const DENIED_KIT: &str =
    "#![deny(clippy::approx_constant)]\npub const N: u32 = 1;\npub const P: f64 = 3.14;\n";
const NO_TESTS: &str = "without its test code, because clippy stopped at an error before";

#[test]
fn a_denied_lint_in_other_test_code_gives_the_same_answer_every_time() {
    let project = Project::new(&[
        ("Cargo.toml", &package("one")),
        (
            "src/lib.rs",
            "#![deny(clippy::approx_constant)]\npub mod a;\npub mod b;\n",
        ),
        (
            "src/a.rs",
            "#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {\n        let x: f64 = 3.14;\n        assert!(x > 1.0);\n    }\n}\n",
        ),
        ("src/b.rs", TESTED),
    ]);
    for _ in 0..2 {
        let ran = project.lint(&["src/b.rs"]);
        assert_eq!(ran.failed, [""; 0], "{}", ran.text);
        assert_eq!(ran.skipped, [], "{}", ran.text);
        assert_eq!(ran.code, Some(0), "{}", ran.text);
        std::thread::sleep(std::time::Duration::from_millis(1500));
    }
}

#[test]
fn a_warning_in_a_file_does_not_hide_that_its_test_code_was_not_reached() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"app\", \"kit\"]\nresolver = \"2\"\n",
        ),
        (
            "app/Cargo.toml",
            &format!(
                "{}[lib]\ntest = false\n[dev-dependencies]\nkit = {{ path = \"../kit\" }}\n",
                package("app")
            ),
        ),
        ("app/src/lib.rs", USES_KIT),
        ("kit/Cargo.toml", &package("kit")),
        ("kit/src/lib.rs", DENIED_KIT),
    ]);
    let ran = project.lint(&["app"]);
    assert_eq!(
        ran.skipped,
        pairs(&[("app/src/lib.rs", NO_TESTS)]),
        "{}",
        ran.text
    );
    assert!(ran.text.contains("unused_imports"), "{}", ran.text);
    assert_eq!(ran.code, Some(2), "{}", ran.text);
}

#[test]
fn a_library_built_for_a_macro_and_a_program_is_not_called_tested() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"core1\", \"mac\", \"app\", \"kit\"]\nresolver = \"2\"\n",
        ),
        (
            "core1/Cargo.toml",
            &format!(
                "{}[dev-dependencies]\nkit = {{ path = \"../kit\" }}\n",
                package("core1")
            ),
        ),
        ("core1/src/lib.rs", USES_KIT),
        (
            "mac/Cargo.toml",
            &format!(
                "{}[lib]\nproc-macro = true\n[dependencies]\ncore1 = {{ path = \"../core1\" }}\n",
                package("mac")
            ),
        ),
        ("mac/src/lib.rs", "\n"),
        (
            "app/Cargo.toml",
            &format!(
                "{}[dependencies]\ncore1 = {{ path = \"../core1\" }}\nmac = {{ path = \"../mac\" }}\n",
                package("app")
            ),
        ),
        ("app/src/lib.rs", "\n"),
        ("kit/Cargo.toml", &package("kit")),
        ("kit/src/lib.rs", DENIED_KIT),
    ]);
    drop(project.lint(&["--fix"]));
    let after = std::fs::read_to_string(project.root.join("core1/src/lib.rs")).unwrap();
    assert_eq!(after, USES_KIT);
    let ran = project.lint(&["core1"]);
    assert_eq!(
        ran.skipped,
        pairs(&[("core1/src/lib.rs", NO_TESTS)]),
        "{}",
        ran.text
    );
}

#[test]
fn settings_of_the_cargo_terminal_change_no_answer() {
    let project = Project::new(&[
        ("Cargo.toml", &package("one")),
        (
            ".cargo/config.toml",
            "[term]\nverbose = true\nprogress = { when = \"always\", width = 80 }\n",
        ),
        (
            "src/lib.rs",
            "#![deny(clippy::approx_constant)]\npub mod a;\npub mod b;\n",
        ),
        (
            "src/a.rs",
            "#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {\n        let x: f64 = 3.14;\n        assert!(x > 1.0);\n    }\n}\n",
        ),
        ("src/b.rs", TESTED),
    ]);
    let ran = project.lint(&[]);
    assert_eq!(ran.failed, [""; 0], "{}", ran.text);
    assert_eq!(ran.skipped, [], "{}", ran.text);
    assert_eq!(ran.code, Some(1), "{}", ran.text);
    let ran = project.lint(&["src/b.rs"]);
    assert_eq!(ran.skipped, [], "{}", ran.text);
    assert_eq!(ran.code, Some(0), "{}", ran.text);
}

#[cfg(unix)]
#[test]
fn a_compiler_wrapper_that_repeats_how_clippy_ended_changes_no_answer() {
    use std::os::unix::fs::PermissionsExt as _;

    for (ending, code) in [("(exit status: 1)", 1), ("(signal: 9, SIGKILL: kill)", 2)] {
        let project = Project::new(&[
            ("Cargo.toml", &package("one")),
            (
                ".cargo/config.toml",
                "[build]\nrustc-wrapper = \"./wrap.sh\"\n",
            ),
            (
                "wrap.sh",
                &format!(
                    "#!/bin/sh\n\"$@\" && exit 0\necho \"error: process didn't exit successfully: \\`$*\\` {ending}\" >&2\nexit 1\n"
                ),
            ),
            (
                "src/lib.rs",
                "#![deny(clippy::approx_constant)]\npub fn f() -> f64 {\n    3.14\n}\n",
            ),
        ]);
        std::fs::set_permissions(
            project.root.join("wrap.sh"),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        let ran = project.lint(&["src"]);
        assert_eq!(
            ran.rules,
            pairs(&[("src/lib.rs", "clippy/approx_constant")]),
            "{}",
            ran.text
        );
        assert_eq!(ran.failed.len(), code - 1, "{}", ran.text);
        assert_eq!(ran.code, i32::try_from(code).ok(), "{}", ran.text);
    }
}

#[test]
fn a_macro_that_ends_clippy_without_an_error_is_never_hidden_by_another_finding() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"a\", \"b\", \"m\"]\nresolver = \"2\"\n",
        ),
        ("a/Cargo.toml", &package("a")),
        (
            "a/src/lib.rs",
            "#![deny(clippy::approx_constant)]\npub fn f() -> f64 {\n    3.14\n}\n",
        ),
        (
            "b/Cargo.toml",
            &format!(
                "{}[dependencies]\nm = {{ path = \"../m\" }}\n",
                package("b")
            ),
        ),
        (
            "b/src/lib.rs",
            "pub fn g() -> u32 {\n    2\n}\n#[cfg(test)]\nmod tests {\n    m::schema!();\n    #[test]\n    fn t() {\n        assert!(3.14 > super::g().into());\n    }\n}\n",
        ),
        (
            "m/Cargo.toml",
            &format!("{}[lib]\nproc-macro = true\n", package("m")),
        ),
        (
            "m/src/lib.rs",
            "use proc_macro::TokenStream;\n#[proc_macro]\npub fn schema(_: TokenStream) -> TokenStream {\n    std::process::exit(1)\n}\n",
        ),
    ]);
    for _ in 0..2 {
        let ran = project.lint(&[]);
        assert_eq!(ran.failed.len(), 1, "{}", ran.text);
        assert_eq!(ran.code, Some(2), "{}", ran.text);
    }
}

#[test]
fn an_error_in_the_same_package_is_named_and_its_own_file_counts_as_checked() {
    let broken = "pub fn two() -> u32 {\n    2\n}\n#[cfg(test)]\nmod tests {\n    use super::two;\n    #[test]\n    fn a() {\n        assert_eq!(two(), \"a\");\n    }\n}\n";
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"app\", \"kit\"]\nresolver = \"2\"\n",
        ),
        ("app/Cargo.toml", &package("app")),
        ("app/src/lib.rs", &format!("pub mod util;\n{broken}")),
        ("app/src/util.rs", TESTED),
        ("kit/Cargo.toml", &package("kit")),
        ("kit/src/lib.rs", DENIED_KIT),
    ]);
    let ran = project.lint(&["app"]);
    assert_eq!(
        ran.skipped,
        pairs(&[("app/src/util.rs", NO_TESTS)]),
        "{}",
        ran.text
    );
    assert_eq!(ran.code, Some(1), "{}", ran.text);
    for _ in 0..2 {
        let ran = project.lint(&["app/src/util.rs"]);
        assert_eq!(ran.code, Some(2), "{}", ran.text);
        assert!(
            ran.text.contains("app/src/lib.rs:10:27 has an error"),
            "{}",
            ran.text
        );
    }
}

#[cfg(unix)]
#[test]
fn a_clippy_that_ends_well_and_compiled_nothing_is_a_failure() {
    use std::os::unix::fs::PermissionsExt as _;

    let project = Project::new(&[
        (
            "Cargo.toml",
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        ("src/lib.rs", "pub fn one() -> i32 {\n    return 1;\n}\n"),
    ]);
    let cargo = project.cache.path().join("cargo-that-does-nothing");
    let foreign = r#"{"reason":"compiler-artifact","package_id":"registry+https://example.com#a@1.0.0","target":{"kind":["lib"],"name":"a","src_path":"/a/src/lib.rs"},"profile":{"test":false},"filenames":["/a/liba.rmeta"],"features":[]}"#;
    let finished = r#"{"reason":"build-finished","success":true}"#;
    for said in [finished.to_owned(), format!("{foreign}\n{finished}")] {
        let script = format!(
            "#!/bin/sh\ncase \"$1\" in clippy) echo '{said}';; *) exec cargo \"$@\";; esac\n"
        );
        std::fs::write(&cargo, script).unwrap();
        std::fs::set_permissions(&cargo, std::fs::Permissions::from_mode(0o755)).unwrap();
        let output = project
            .command(&["lint"])
            .env("RASP_CARGO", &cargo)
            .output()
            .unwrap();
        let told = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{told}");
        assert!(
            told.contains("clippy could not lint Cargo.toml: it compiled nothing"),
            "{told}"
        );
    }
}

#[test]
fn a_program_that_waits_for_a_feature_is_not_called_clean() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[features]\nx = []\n\n[[bin]]\nname = \"demo\"\npath = \"src/main.rs\"\nrequired-features = [\"x\"]\n",
        ),
        (
            "src/main.rs",
            "fn one() -> i32 {\n    return 1;\n}\n\nfn main() {\n    println!(\"{}\", one());\n}\n",
        ),
    ]);
    let ran = project.lint(&[]);
    let left = (
        "src/main.rs".to_owned(),
        "not compiled by any target of its package here".to_owned(),
    );
    assert_eq!(ran.skipped, [left], "{}", ran.text);
    assert_eq!(ran.code, Some(0), "{}", ran.text);
}
