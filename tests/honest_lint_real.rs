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
    Command::new("go").arg("version").output().is_ok()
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
    assert_eq!(
        ran.skipped,
        pairs(&[("b/b.go", "in a module that go vet could not load")]),
        "{}",
        ran.text
    );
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
