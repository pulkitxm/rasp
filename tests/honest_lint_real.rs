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
        Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(&self.root)
            .env("RASP_CACHE_DIR", self.cache.path().join("rasp"))
            .env("GOMODCACHE", self.cache.path().join("go"))
            .env("CARGO_HOME", self.cache.path().join("cargo"))
            .env_remove("CARGO_TARGET_DIR")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap()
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
        pairs(&[("d/d.go", "left out by its Go build constraints")]),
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
fn broken_sql_is_a_finding_and_another_dialect_is_counted() {
    let project = Project::new(&[
        ("open.sql", "SELECT ARRAY[1, 2 FROM b;\n"),
        ("tag.sql", "SELECT (a FROM b; -- {{ note }}\n"),
        ("other.sql", "CREATE TABLE a (b int) FROBNICATE zz;\n"),
    ]);
    for _ in 0..2 {
        let ran = project.lint(&[]);
        assert_eq!(
            ran.rules,
            pairs(&[("open.sql", "sqruff/PRS"), ("tag.sql", "sqruff/PRS")]),
            "{}",
            ran.text
        );
        assert_eq!(ran.skipped.len(), 1, "{}", ran.text);
        assert_eq!(ran.skipped[0].0, "other.sql", "{}", ran.text);
        assert_eq!(ran.code, Some(1), "{}", ran.text);
    }
}
