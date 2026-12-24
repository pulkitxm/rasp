use std::path::{Path, PathBuf};
use std::process::Command;

type Files<'a> = &'a [(&'a str, &'a str)];

fn official(env: &str, name: &str) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(env) {
        return Some(PathBuf::from(path));
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "{env} must point at the official {name} in CI"
    );
    None
}

struct Project {
    dir: tempfile::TempDir,
}

struct Report {
    findings: usize,
    code: Option<i32>,
    rules: Vec<String>,
    failed: Vec<String>,
    stderr: String,
}

impl Project {
    fn new(files: Files<'_>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let project = Self { dir };
        for (rel, text) in files {
            let path = project.root().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let status = Command::new("git")
            .args(["init", "-q"])
            .current_dir(project.root())
            .status()
            .unwrap();
        assert!(status.success());
        project
    }

    fn root(&self) -> PathBuf {
        self.dir.path().join("a project")
    }

    fn lint(&self, env: &[(&str, &Path)]) -> Report {
        self.lint_paths(&["."], env)
    }

    fn lint_paths(&self, paths: &[&str], env: &[(&str, &Path)]) -> Report {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        _ = command
            .args(["lint", "--output-format", "json"])
            .args(paths)
            .current_dir(self.root())
            .env("NO_COLOR", "1")
            .env_remove("GITHUB_ACTIONS")
            .env_remove("BUNDLE_GEMFILE")
            .env_remove("CARGO_TARGET_DIR")
            .env_remove("GOFLAGS")
            .env_remove("GOTOOLCHAIN");
        for (key, value) in env {
            _ = command.env(key, value);
        }
        let output = command.output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        let report: serde_json::Value = serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|error| panic!("{error}: {stderr}"));
        let text = |value: &serde_json::Value| value.as_str().unwrap().to_owned();
        let mut rules: Vec<String> = report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| format!("{}:{} {}", text(&d["path"]), d["line"], text(&d["rule"])))
            .collect();
        let findings = rules.len();
        rules.sort();
        rules.dedup();
        Report {
            findings,
            code: output.status.code(),
            rules,
            failed: report["failed"]
                .as_array()
                .unwrap()
                .iter()
                .map(|failure| text(&failure["message"]))
                .collect(),
            stderr,
        }
    }
}

fn empty() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

const VERSIONED: &str = "module example.com/app\n\ngo 1.21\n\nrequire example.com/missing v1.0.0\n";
const PRINTF: &str = "import \"fmt\"\n\nfunc F() {\n\tfmt.Printf(\"%d\\n\", \"x\")\n}\n";
const MISSING: &str = "import _ \"example.com/missing\"\n\nfunc G(x int) {\n\tx = x\n\tfmt.Printf(\"%d\\n\", \"x\")\n}\n";

fn go_files() -> Vec<(&'static str, String)> {
    vec![
        ("go.mod", VERSIONED.to_owned()),
        ("whole/a.go", format!("package whole\n\n{PRINTF}")),
        (
            "needs it/a.go",
            format!("package needs\n\nimport \"fmt\"\n{MISSING}"),
        ),
        (
            "needs it/below/a.go",
            format!("package below\n\nimport \"fmt\"\n{MISSING}"),
        ),
        ("tested/a.go", format!("package tested\n\n{PRINTF}")),
        (
            "tested/a_test.go",
            format!("package tested\n\nimport \"fmt\"\n{MISSING}"),
        ),
    ]
}

fn go_project(files: &[(&'static str, String)]) -> Project {
    let files: Vec<(&str, &str)> = files.iter().map(|(rel, text)| (*rel, &**text)).collect();
    Project::new(&files)
}

#[test]
fn packages_whose_modules_are_there_are_vetted_and_the_others_are_named() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let cache = empty();
    let report = go_project(&go_files()).lint(&[("RASP_GO", &go), ("GOMODCACHE", cache.path())]);
    assert_eq!(
        report.rules,
        [
            "needs it/a.go:7 govet/assign",
            "needs it/below/a.go:7 govet/assign",
            "tested/a.go:6 govet/printf",
            "tested/a_test.go:7 govet/assign",
            "whole/a.go:6 govet/printf",
        ],
        "{:?}",
        report.failed
    );
    let [failure] = report.failed.as_slice() else {
        panic!("{:?}", report.failed);
    };
    assert!(
        failure.ends_with("; only checked without types: needs it/..., tested (tests); not checked that go.mod is tidy"),
        "{failure}"
    );
    assert_eq!(report.code, Some(1));
}

#[test]
fn a_module_for_a_newer_go_is_checked_without_types_and_is_not_clean() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let cache = empty();
    let mut files = go_files();
    files[0].1 = "module example.com/app\n\ngo 1.999\n".to_owned();
    let report = go_project(&files).lint(&[("RASP_GO", &go), ("GOMODCACHE", cache.path())]);
    assert_eq!(report.rules.len(), 3, "{:?}", report.rules);
    assert!(
        report.failed[0].contains("1.999")
            && report.failed[0].contains("run `go mod download` first or pass --online")
            && report.failed[0]
                .ends_with("; only checked without types: ./...; not checked that go.mod is tidy"),
        "{:?}",
        report.failed
    );
    files.truncate(2);
    let report = go_project(&files).lint(&[("RASP_GO", &go), ("GOMODCACHE", cache.path())]);
    assert!(report.rules.is_empty(), "{:?}", report.rules);
    assert_eq!(report.code, Some(1), "{}", report.stderr);
}

#[test]
fn a_module_left_out_of_go_work_is_vetted_on_its_own() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let code = format!("package a\n\n{PRINTF}");
    let project = Project::new(&[
        ("go.work", "go 1.21\n\nuse ./in\n"),
        ("in/go.mod", "module example.com/in\n\ngo 1.21\n"),
        ("in/a.go", &code),
        ("out/go.mod", "module example.com/out\n\ngo 1.21\n"),
        ("out/a.go", &code),
    ]);
    let report = project.lint(&[("RASP_GO", &go)]);
    assert_eq!(
        report.rules,
        ["in/a.go:6 govet/printf", "out/a.go:6 govet/printf"],
        "{:?}",
        report.failed
    );
    assert!(report.failed.is_empty(), "{:?}", report.failed);
}

#[test]
fn a_folder_or_file_whose_modules_are_there_gets_all_of_go_vet() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let cache = empty();
    let project = go_project(&go_files());
    let env: [(&str, &Path); 2] = [("RASP_GO", &go), ("GOMODCACHE", cache.path())];
    for path in ["whole", "whole/a.go"] {
        let report = project.lint_paths(&[path], &env);
        assert_eq!(report.rules, ["whole/a.go:6 govet/printf"], "{path}");
        assert!(
            report
                .failed
                .iter()
                .all(|failure| failure.starts_with("go mod tidy ")),
            "{:?}",
            report.failed
        );
        assert_eq!(report.code, Some(1), "{}", report.stderr);
    }
    let report = project.lint_paths(&["needs it"], &env);
    assert!(
        report.failed[0].contains("only checked without types: needs it/...")
            && report.failed[0].ends_with("; not checked that go.mod is tidy"),
        "{:?}",
        report.failed
    );
    assert_eq!(report.code, Some(1));
}

#[test]
fn a_folder_with_only_tests_keeps_its_types_and_a_broken_compiler_is_told_too() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let cache = empty();
    let mut files = go_files();
    files.push((
        "e2e/a_test.go",
        "package e2e\n\nimport \"testing\"\n\nfunc TestA(t *testing.T) {\n\tt.Errorf(\"%d\", \"x\")\n}\n".to_owned(),
    ));
    let env: [(&str, &Path); 2] = [("RASP_GO", &go), ("GOMODCACHE", cache.path())];
    let report = go_project(&files).lint(&env);
    assert!(
        report
            .rules
            .contains(&"e2e/a_test.go:6 govet/printf".to_owned()),
        "{:?}",
        report.rules
    );
    files.push((
        "native/a.go",
        "package native\n\n// int one(void) { return 1; }\nimport \"C\"\n\nvar One = C.one()\n"
            .to_owned(),
    ));
    let compiler = Path::new("no-such-compiler");
    let report = go_project(&files).lint(&[
        env[0],
        env[1],
        ("CC", compiler),
        ("CGO_ENABLED", Path::new("1")),
    ]);
    assert!(
        report.failed[0].contains("no-such-compiler"),
        "{:?}",
        report.failed
    );
    assert!(
        report.failed[0]
            .contains("only checked without types: native, needs it/..., tested (tests)"),
        "{:?}",
        report.failed
    );
    assert_eq!(report.code, Some(1));
}

#[test]
fn a_package_that_go_cannot_build_does_not_hide_the_findings_of_the_others() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let cache = empty();
    let mut files = go_files();
    let long: Vec<String> = (0..160).map(|n| format!("p{n:0>180}/a.go")).collect();
    for rel in &long {
        files.push((rel.clone().leak(), "package p\n".to_owned()));
    }
    files.push((
        "zz/a.go",
        "package zz\n\n// int one(void) { return 1; }\nimport \"C\"\n\nvar One = C.one()\n"
            .to_owned(),
    ));
    let report = go_project(&files).lint(&[
        ("RASP_GO", &go),
        ("GOMODCACHE", cache.path()),
        ("CC", Path::new("no-such-compiler")),
        ("CGO_ENABLED", Path::new("1")),
    ]);
    assert!(
        report
            .rules
            .contains(&"whole/a.go:6 govet/printf".to_owned()),
        "{:?}",
        report.rules
    );
    assert!(
        report.failed[0]
            .contains("; only checked without types: needs it/..., zz, tested (tests);"),
        "{:?}",
        report.failed
    );
}

const EQUAL: &str = "pub fn f(v: i32) -> bool {\n    v == v\n}\n";

fn package(name: &str, rest: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n{rest}")
}

#[test]
fn crates_that_need_a_download_are_named_and_the_other_workspaces_are_linted() {
    let home = empty();
    let project = Project::new(&[
        (
            "one/Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"dir/b\"]\n",
        ),
        (
            "one/a/Cargo.toml",
            &package("a", "[dependencies]\nno-such-crate-here = \"1\"\n"),
        ),
        ("one/a/src/lib.rs", EQUAL),
        ("one/dir/b/Cargo.toml", &package("other", "")),
        ("one/dir/b/src/lib.rs", EQUAL),
        ("two/Cargo.toml", &package("two", "")),
        ("two/src/lib.rs", EQUAL),
    ]);
    let report = project.lint(&[("CARGO_HOME", home.path())]);
    assert_eq!(report.rules, ["two/src/lib.rs:2 clippy/eq_op"]);
    let [failure] = report.failed.as_slice() else {
        panic!("{:?}", report.failed);
    };
    assert!(
        failure.starts_with("clippy could not lint one/Cargo.toml: ")
            && failure.contains("no-such-crate-here")
            && failure.contains("run `cargo fetch` first or pass --online")
            && failure.ends_with("; unchecked crates: a, other (dir/b)"),
        "{failure}"
    );
    assert_eq!(report.code, Some(1));
}

#[test]
fn crates_behind_one_that_does_not_build_are_named_next_to_the_findings() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\", \"c\"]\nexclude = [\"native\"]\n",
        ),
        ("native/Cargo.toml", &package("native", "")),
        (
            "native/build.rs",
            "fn main() {\n    std::process::exit(3)\n}\n",
        ),
        ("native/src/lib.rs", ""),
        ("a/Cargo.toml", &package("a", "")),
        ("a/src/lib.rs", EQUAL),
        (
            "b/Cargo.toml",
            &package("b", "[dependencies]\nnative = { path = \"../native\" }\n"),
        ),
        ("b/src/lib.rs", EQUAL),
        (
            "c/Cargo.toml",
            &package("c", "[dependencies]\nb = { path = \"../b\" }\n"),
        ),
        ("c/src/lib.rs", EQUAL),
    ]);
    let report = project.lint(&[]);
    assert_eq!(report.rules, ["a/src/lib.rs:2 clippy/eq_op"]);
    assert!(
        report.failed.iter().any(|failure| failure
            .starts_with("clippy could not lint Cargo.toml: ")
            && failure.ends_with("; unchecked crates: b, c")),
        "{:?}",
        report.failed
    );
}

#[test]
fn a_crate_with_only_findings_leaves_nothing_unchecked() {
    let gated = "[[bin]]\nname = \"tool\"\npath = \"src/tool.rs\"\nrequired-features = [\"x\"]\n\n[features]\nx = []\n";
    let mut files = vec![
        ("Cargo.toml", package("app", gated)),
        ("src/lib.rs", EQUAL.to_owned()),
        ("src/tool.rs", "fn main() {}\n".to_owned()),
    ];
    let lint = |files: &[(&str, String)]| {
        let files: Vec<(&str, &str)> = files.iter().map(|(rel, text)| (*rel, &**text)).collect();
        Project::new(&files).lint(&[])
    };
    let report = lint(&files);
    assert_eq!(report.rules, ["src/lib.rs:2 clippy/eq_op"]);
    assert_eq!(report.findings, 1, "a finding is reported twice");
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    files.push(("tests/t.rs", format!("#[test]\nfn t() {{}}\n\n{EQUAL}")));
    files[1].1 = EQUAL.replace("v == v", "gone");
    let report = lint(&files);
    assert_eq!(report.rules, ["src/lib.rs:2 rustc/E0425"]);
    assert!(
        report.failed[0].ends_with("; unchecked crates: app"),
        "{:?}",
        report.failed
    );
}

#[test]
fn a_crate_that_its_workspace_does_not_know_is_named() {
    let project = Project::new(&[
        ("Cargo.toml", &package("app", "[workspace]\n")),
        ("src/lib.rs", ""),
        ("fixtures/x/Cargo.toml", &package("x", "")),
        ("fixtures/x/src/lib.rs", EQUAL),
        ("broken/Cargo.toml", "[package\n"),
        ("broken/src/lib.rs", EQUAL),
    ]);
    let report = project.lint(&[]);
    assert!(report.rules.is_empty(), "{:?}", report.rules);
    assert_eq!(report.failed.len(), 2, "{:?}", report.failed);
    for (failure, name) in report.failed.iter().zip(["broken", "fixtures/x"]) {
        assert!(
            failure.starts_with(&format!("clippy could not lint {name}/Cargo.toml: ")),
            "{failure}"
        );
    }
    assert_eq!(report.code, Some(1));
}

const GONE: &str = "pub fn g() {\n    gone()\n}\n";

#[test]
fn a_crate_whose_error_is_not_among_the_findings_is_named() {
    let unseen = Project::new(&[
        ("Cargo.toml", &package("app", "")),
        ("src/lib.rs", "mod x;\nmod y;\n"),
        ("src/x.rs", GONE),
        ("src/y.rs", EQUAL),
    ]);
    let report = unseen.lint_paths(&["src/y.rs"], &[]);
    assert!(report.rules.is_empty(), "{:?}", report.rules);
    assert!(
        report.failed[0].ends_with("; unchecked crates: app"),
        "{:?}",
        report.failed
    );
    assert_eq!(report.code, Some(2));
    let generated = Project::new(&[
        ("Cargo.toml", &package("app", "")),
        (
            "build.rs",
            "fn main() {\n    let dir = std::env::var(\"OUT_DIR\").unwrap();\n    std::fs::write(dir + \"/g.rs\", \"pub fn g() { gone() }\").unwrap();\n}\n",
        ),
        (
            "src/lib.rs",
            "include!(concat!(env!(\"OUT_DIR\"), \"/g.rs\"));\n",
        ),
    ]);
    let spanless = Project::new(&[
        ("Cargo.toml", &package("app", "")),
        ("src/main.rs", "#![no_std]\n#![no_main]\n"),
    ]);
    for project in [generated, spanless] {
        let report = project.lint(&[]);
        assert!(
            report.failed[0].ends_with("; unchecked crates: app"),
            "{:?}",
            report.failed
        );
        assert_eq!(report.code, Some(1));
    }
}

#[test]
fn a_crate_with_only_a_gated_program_is_named_when_its_build_fails() {
    let tool = "[dependencies]\nnative = { path = \"../native\" }\n\n[features]\ndefault = [\"cli\"]\ncli = []\n\n[[bin]]\nname = \"tool\"\npath = \"src/main.rs\"\nrequired-features = [\"cli\"]\n";
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"tool\", \"native\"]\n",
        ),
        ("tool/Cargo.toml", &package("tool", tool)),
        ("tool/src/main.rs", "fn main() {}\n"),
        ("native/Cargo.toml", &package("native", "")),
        (
            "native/build.rs",
            "fn main() {\n    std::process::exit(3)\n}\n",
        ),
        ("native/src/lib.rs", ""),
    ]);
    let report = project.lint(&[]);
    assert!(
        report.failed[0].ends_with("; unchecked crates: native, tool"),
        "{:?}",
        report.failed
    );
    assert_eq!(report.code, Some(1));
}

#[test]
fn a_file_is_checked_when_only_another_file_of_its_crate_has_a_finding() {
    let project = Project::new(&[
        ("Cargo.toml", &package("app", "exclude = [\"fix\"]\n")),
        ("src/lib.rs", "pub mod a;\npub mod c;\n"),
        ("src/a.rs", "pub fn a() {}\n"),
        ("src/c.rs", EQUAL),
        ("fix/Cargo.toml", &package("fix", "[workspace]\n")),
        ("fix/src/lib.rs", ""),
        ("src/lost.rs", ""),
        ("tests/it.rs", ""),
    ]);
    let report = project.lint_paths(&["src/lost.rs"], &[]);
    assert!(
        report.failed[0].ends_with("; unchecked crates: app"),
        "{:?}",
        report.failed
    );
    let report = project.lint_paths(
        &["src/a.rs", "fix"],
        &[
            ("CARGO_TERM_VERBOSE", Path::new("true")),
            ("CARGO_BUILD_BUILD_DIR", Path::new("elsewhere")),
        ],
    );
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let report = project.lint_paths(&["src/a.rs", "fix"], &[]);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.code, Some(0), "{}", report.stderr);
}

#[test]
fn a_crate_whose_source_is_outside_its_folder_is_named() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\", \"native\"]\n",
        ),
        (
            "a/Cargo.toml",
            &package(
                "a",
                "[lib]\npath = \"../shared/a.rs\"\n\n[dependencies]\nnative = { path = \"../native\" }\n",
            ),
        ),
        ("shared/a.rs", ""),
        ("b/Cargo.toml", &package("b", "")),
        (
            "b/src/lib.rs",
            "#[path = \"../../inc/common.rs\"]\npub mod common;\n",
        ),
        ("inc/common.rs", EQUAL),
        ("native/Cargo.toml", &package("native", "")),
        (
            "native/build.rs",
            "fn main() {\n    std::process::exit(3)\n}\n",
        ),
        ("native/src/lib.rs", ""),
    ]);
    let report = project.lint_paths(&["b", "shared"], &[]);
    assert!(
        report.failed[0].ends_with("; unchecked crates: a"),
        "{:?}",
        report.failed
    );
    let report = project.lint_paths(&["b", "inc"], &[]);
    assert!(
        report
            .rules
            .iter()
            .any(|found| found.starts_with("inc/common.rs:")),
        "{:?}",
        report.rules
    );
}

#[test]
fn a_file_is_checked_when_only_a_test_beside_its_crate_does_not_compile() {
    let project = Project::new(&[
        ("Cargo.toml", &package("app", "")),
        ("src/lib.rs", ""),
        (
            "tests/t.rs",
            "#[test]\nfn t() {\n    let _: u8 = \"\";\n}\n",
        ),
    ]);
    let report = project.lint_paths(&["src/lib.rs"], &[]);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.code, Some(0));
}

#[test]
fn a_package_that_imports_one_with_a_type_error_is_named_and_partly_checked() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let report = go_project(&[
        ("go.mod", "module example.com/m\n\ngo 1.21\n".to_owned()),
        ("p/p.go", "package p\n\nvar P int = \"\"\n".to_owned()),
        ("p/q.go", "package p\n\nfunc Q(x int) {\n\tx = x\n}\n".to_owned()),
        (
            "r/r.go",
            "package r\n\nimport \"example.com/m/p\"\n\ntype T struct {\n\tA int `json:\"a`\n}\n\nvar R = p.P\n".to_owned(),
        ),
        ("s/s.go", "package s\n".to_owned()),
        ("u/u.go", "package u\n".to_owned()),
        ("u/u_test.go", "package u\n\nvar U int = \"\"\n".to_owned()),
        (
            "u/x_test.go",
            "package u_test\n\nimport \"example.com/m/v\"\n\nvar V = v.V\n".to_owned(),
        ),
        (
            "v/v.go",
            "package v\n\nimport _ \"example.com/m/u\"\n\nvar V int\n".to_owned(),
        ),
        ("t/t.go", "package t\n\nfunc F(x int) {\n\tx = x\n}\n".to_owned()),
        (
            "t/t_test.go",
            "package t\n\nimport \"example.com/m/p\"\n\nvar P = p.P\n".to_owned(),
        ),
    ])
    .lint(&[("RASP_GO", &go)]);
    for rule in [
        "p/p.go:3 govet/compile",
        "p/q.go:4 govet/assign",
        "r/r.go:6 govet/structtag",
        "t/t.go:4 govet/assign",
    ] {
        assert!(
            report.rules.contains(&rule.to_owned()),
            "{:?}",
            report.rules
        );
    }
    assert!(
        report.failed[0]
            .contains("only checked without types, because their tests or a package they import do not compile: r, t, u"),
        "{:?}",
        report.failed
    );
    assert_eq!(report.code, Some(1));
}

#[test]
fn a_test_file_that_cannot_be_read_is_told_next_to_the_findings_of_others() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    for other in ["\tx = x\n", "\tx = \"\"\n"] {
        let report = go_project(&[
            ("go.mod", "module example.com/m\n\ngo 1.21\n".to_owned()),
            (
                "k/k.go",
                format!("package k\n\nfunc K(x int) {{\n{other}}}\n"),
            ),
            ("s/s.go", "package s\n".to_owned()),
            ("s/s_test.go", "package s\n\nfunc T( {\n".to_owned()),
        ])
        .lint(&[("RASP_GO", &go)]);
        assert!(
            report
                .rules
                .contains(&"s/s_test.go:3 govet/compile".to_owned()),
            "{:?}",
            report.rules
        );
        assert!(
            report.failed[0].ends_with("not checked: s"),
            "{:?}",
            report.failed
        );
    }
}

#[test]
fn the_files_that_the_build_tags_choose_are_checked() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let file = |tag: &str, name: &str, result: &str| {
        format!(
            "//go:build {tag}\n\npackage t\n\nfunc {name}(x int) int {{\n\tx = x\n\treturn {result}\n}}\n"
        )
    };
    let report = go_project(&[
        ("go.mod", "module example.com/m\n\ngo 1.21\n".to_owned()),
        ("t/a.go", file("special", "A", "\"\"")),
        ("t/b.go", file("!special", "B", "1")),
    ])
    .lint(&[("RASP_GO", &go), ("GOFLAGS", Path::new("-tags=special"))]);
    assert_eq!(
        report.rules,
        ["t/a.go:6 govet/assign", "t/a.go:7 govet/compile"]
    );
}

#[test]
fn a_config_that_excludes_every_file_needs_no_gem() {
    let config = "plugins: rubocop-graphql\nAllCops:\n  Exclude:\n    - \"**/*\"\n";
    let Some(report) = ruby_with(&[(".rubocop.yml", config), ("a.rb", "puts 1  \n")]) else {
        return;
    };
    assert!(report.failed.is_empty(), "{:?}", report.failed);
}

#[test]
fn a_build_script_beside_a_crate_does_not_hide_that_nothing_was_compiled() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            &package("app", "[dependencies]\nnot-there-xyz = \"1\"\n"),
        ),
        ("build.rs", "fn main() {}\n"),
        (
            "src/lib.rs",
            "#[path = \"../common/util.rs\"]\npub mod util;\n",
        ),
        ("common/util.rs", EQUAL),
        ("gen.rs", ""),
    ]);
    for path in ["common/util.rs", "build.rs", "gen.rs", "src/lib.rs"] {
        let report = project.lint_paths(&[path], &[]);
        assert!(
            report.failed[0].ends_with("; unchecked crates: app"),
            "{path}: {:?}",
            report.failed
        );
        assert_eq!(report.code, Some(2), "{path}");
    }
}

#[test]
fn files_that_rubocop_never_got_to_are_told() {
    for config in [QUIET, "AllCops:\n  SuggestExtensions: false\n"] {
        let configs = [(".rubocop", "--fail-fast\n"), (".rubocop.yml", config)];
        let Some(report) = ruby_with(&configs) else {
            return;
        };
        assert!(
            report.failed[0].contains("RuboCop stopped after 1 of 5 files; 4 files not checked"),
            "{:?}",
            report.failed
        );
        assert_eq!(report.code, Some(1));
    }
}

#[test]
fn a_file_that_no_finished_target_read_is_never_called_clean() {
    let dependency = "[dependencies]\nbad = { path = \"../bad\" }\n";
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"user\", \"fine\", \"bad\", \"early\"]\n",
        ),
        ("user/Cargo.toml", &package("user", dependency)),
        (
            "user/src/lib.rs",
            "#[path = \"../../fine/shared/s.rs\"]\npub mod s;\n",
        ),
        ("fine/Cargo.toml", &package("fine", "")),
        ("fine/src/lib.rs", ""),
        ("fine/shared/s.rs", ""),
        ("bad/Cargo.toml", &package("bad", "")),
        ("bad/src/lib.rs", "pub fn f() -> u8 {\n    \"\"\n}\n"),
        (
            "early/Cargo.toml",
            &package("early", "[lints.rust]\nunused_imports = \"deny\"\n"),
        ),
        (
            "early/src/lib.rs",
            "pub mod a;\npub mod b;\nuse std::fmt;\n",
        ),
        ("early/src/a.rs", "pub fn f() -> u8 {\n    \"\"\n}\n"),
        ("early/src/b.rs", ""),
    ]);
    for (path, crates) in [
        ("fine/shared/s.rs", "bad, early, user"),
        ("early/src/b.rs", "early"),
    ] {
        let report = project.lint_paths(&[path], &[]);
        assert!(
            report
                .failed
                .iter()
                .any(|told| told.ends_with(&format!("; unchecked crates: {crates}"))),
            "{path}: {:?}",
            report.failed
        );
        assert_eq!(report.code, Some(2), "{path}");
    }
    let report = project.lint_paths(&["fine/src/lib.rs"], &[]);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.code, Some(0));
}

#[test]
fn tests_that_never_started_behind_a_finding_are_told() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\", \"c\"]\n",
        ),
        (
            "a/Cargo.toml",
            &package(
                "a",
                "[features]\nx = []\n\n[[example]]\nname = \"e\"\nrequired-features = [\"x\"]\n\n[dev-dependencies]\nb = { path = \"../b\" }\n",
            ),
        ),
        (
            "a/src/lib.rs",
            "#![deny(clippy::len_zero)]\npub mod old;\n#[cfg(test)]\nmod checks;\n",
        ),
        (
            "a/src/old.rs",
            "#[must_use]\npub fn f(v: &[u8]) -> bool {\n    v.len() == 0\n}\n",
        ),
        (
            "a/src/checks.rs",
            "#[test]\nfn t() {\n    let _: u8 = \"\";\n}\n",
        ),
        ("a/examples/e.rs", "fn main() {}\n"),
        (
            "b/Cargo.toml",
            &package(
                "b",
                "[dependencies]\na = { path = \"../a\", features = [\"x\"] }\n",
            ),
        ),
        ("b/src/lib.rs", ""),
        ("c/Cargo.toml", &package("c", "")),
        ("c/src/lib.rs", ""),
    ]);
    for path in ["a/src/checks.rs", "a/src/old.rs", "a/examples/e.rs"] {
        let report = project.lint_paths(&[path], &[]);
        assert!(
            report
                .failed
                .iter()
                .any(|told| told.ends_with("; unchecked crates: a")),
            "{path}: {:?}",
            report.failed
        );
        assert_eq!(report.code, Some(2), "{path}");
    }
    let report = project.lint(&[]);
    assert!(
        report.failed[0].ends_with("; unchecked crates: a, b"),
        "{:?}",
        report.failed
    );
    let report = project.lint_paths(&["c/src/lib.rs"], &[]);
    assert_eq!(report.code, Some(0), "{:?}", report.failed);
}

#[test]
fn a_file_with_a_shown_finding_is_not_called_unchecked() {
    let project = Project::new(&[
        ("Cargo.toml", &package("app", "")),
        ("src/lib.rs", "pub mod m;\n"),
        ("src/m.rs", EQUAL),
        ("tests/it.rs", ""),
    ]);
    for path in ["src/m.rs", "src/lib.rs"] {
        let report = project.lint_paths(&[path], &[]);
        assert!(report.failed.is_empty(), "{path}: {:?}", report.failed);
    }
    let report = project.lint(&[]);
    assert!(
        report.failed[0].ends_with("; unchecked crates: app"),
        "{:?}",
        report.failed
    );
}

#[test]
fn a_shared_file_keeps_the_error_that_one_of_its_crates_asks_for() {
    let shared = "#[path = \"../../shared/s.rs\"]\npub mod s;\n";
    let strict = format!("#![deny(clippy::len_zero)]\n{shared}");
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\", \"c\"]\n",
        ),
        ("a/Cargo.toml", &package("a", "")),
        ("a/src/lib.rs", shared),
        (
            "b/Cargo.toml",
            &package("b", "[dependencies]\na = { path = \"../a\" }\n"),
        ),
        ("b/src/lib.rs", &strict),
        (
            "c/Cargo.toml",
            &package("c", "[dependencies]\na = { path = \"../a\" }\n"),
        ),
        ("c/src/lib.rs", shared),
        (
            "shared/s.rs",
            "#[must_use]\npub fn f(v: &[u8]) -> bool {\n    v.len() == 0\n}\n",
        ),
    ]);
    let report = project.lint(&[]);
    assert_eq!(report.rules, ["shared/s.rs:3 clippy/len_zero"]);
    assert_eq!(report.code, Some(1));
}

#[cfg(unix)]
#[test]
fn a_file_that_two_crates_share_through_a_link_is_reported_once() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\"]\n",
        ),
        ("a/Cargo.toml", &package("a", "")),
        ("a/src/lib.rs", "pub mod s;\n"),
        ("a/src/s.rs", EQUAL),
        ("b/Cargo.toml", &package("b", "")),
        ("b/src/lib.rs", "pub mod s;\n"),
    ]);
    std::os::unix::fs::symlink("../../a/src/s.rs", project.root().join("b/src/s.rs")).unwrap();
    let alone = Project::new(&[("Cargo.toml", &package("a", "")), ("src/lib.rs", EQUAL)]);
    assert_eq!(project.lint(&[]).findings, alone.lint(&[]).findings);
}

#[cfg(unix)]
#[test]
fn a_member_behind_a_link_is_checked() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"link\"]\n",
        ),
        ("real/Cargo.toml", &package("real", "")),
        ("real/src/lib.rs", EQUAL),
    ]);
    std::os::unix::fs::symlink("real", project.root().join("link")).unwrap();
    let report = project.lint(&[]);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert!(
        report
            .rules
            .iter()
            .any(|found| found.starts_with("real/src/lib.rs:")),
        "{:?}",
        report.rules
    );
}

#[test]
fn a_crate_nobody_asked_about_does_not_stop_the_others() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\"]\n",
        ),
        ("a/Cargo.toml", &package("a", "")),
        ("a/src/lib.rs", EQUAL),
        ("b/Cargo.toml", &package("b", "")),
        ("b/src/lib.rs", GONE),
    ]);
    let report = project.lint_paths(&["a"], &[]);
    assert_eq!(report.rules, ["a/src/lib.rs:2 clippy/eq_op"]);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
}

#[test]
fn packages_go_refuses_or_that_do_not_parse_are_named() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let cache = empty();
    let mut files = go_files();
    for (rel, text) in [
        ("part~1/a.go", format!("package part\n\n{PRINTF}")),
        ("syntax/a.go", "package syntax\n\nfunc F( {\n".to_owned()),
        ("syntax/b.go", format!("package syntax\n\n{PRINTF}")),
        ("two/a.go", "package two\n".to_owned()),
        ("two/b.go", "package other\n".to_owned()),
    ] {
        files.push((rel, text));
    }
    let report = go_project(&files).lint(&[("RASP_GO", &go), ("GOMODCACHE", cache.path())]);
    assert!(
        report.failed[0].ends_with("; only checked without types: needs it/..., part~1, tested (tests); not checked: syntax, two; not checked that go.mod is tidy"),
        "{:?}",
        report.failed
    );
    assert!(
        report
            .rules
            .contains(&"whole/a.go:6 govet/printf".to_owned())
    );
    let without = Path::new("no-such-go");
    let bare = go_project(&files).lint(&[("PATH", without)]);
    assert_eq!(bare.failed.len(), 2, "{:?}", bare.failed);
    assert_eq!(
        bare.failed[0],
        "go vet could not lint syntax: its Go files cannot be read as one package"
    );
    assert_eq!(bare.code, Some(1));
}

fn ruby(config: &str) -> Option<Report> {
    ruby_with(&[(".rubocop.yml", config)])
}

fn ruby_with(configs: Files<'_>) -> Option<Report> {
    let rubocop = official("RASP_PARITY_RUBOCOP", "rubocop")?;
    let files = [
        (
            "a.rb",
            "# frozen_string_literal: true\n\nputs 1 # rubocop:disable GraphQL/Foo\nx = 1 if x = 2\nputs 2 # rubocop:disable Lint/Void\n",
        ),
        ("broken.rb", "# frozen_string_literal: true\n\ndef (\n"),
        (
            "spec/crlf.rb",
            "# frozen_string_literal: true\r\n\r\nputs 1  \r\n",
        ),
        ("empty.rb", ""),
        (
            "engines/an engine/b.rb",
            "# frozen_string_literal: true\n\nputs 'é'  \ny = 1 if y = 2\n",
        ),
    ];
    let project = Project::new(&[configs, &files].concat());
    Some(project.lint(&[("RASP_RUBOCOP", &rubocop)]))
}

const QUIET: &str = "AllCops:\n  NewCops: disable\n  SuggestExtensions: false\nLayout/EndOfLine:\n  Enabled: false\n";

#[test]
fn the_cops_of_the_plugins_that_loaded_run_and_the_missing_plugin_is_named() {
    let Some(plain) = ruby(QUIET) else {
        return;
    };
    let config = format!("{QUIET}GraphQL/Foo:\n  Enabled: true\n");
    for key in ["plugins", "require"] {
        let Some(report) = ruby(&format!("{key}:\n  - rubocop-graphql\n{config}")) else {
            return;
        };
        let expected: Vec<&String> = plain
            .rules
            .iter()
            .filter(|rule| !rule.ends_with("Directive") && !rule.ends_with("DirectiveSyntax"))
            .collect();
        assert!(expected.len() > 2 && expected.len() < plain.rules.len());
        assert_eq!(report.rules.iter().collect::<Vec<_>>(), expected);
        assert_eq!(
            report.failed,
            [
                "rubocop could not lint .rubocop.yml: rubocop-graphql did not load, so 5 files were not checked by its cops or by Lint/CopDirectiveSyntax, Lint/MissingCopEnableDirective, Lint/RedundantCopDisableDirective, Lint/RedundantCopEnableDirective, Migration/DepartmentName, Style/DirectiveScope, Style/DisableCopsWithinSourceCodeDirective; run `gem install rubocop-graphql`"
            ]
        );
        assert_eq!(report.code, Some(1));
    }
    let report = ruby(&config).unwrap();
    assert!(
        report.failed[0].ends_with(
            "Style/DisableCopsWithinSourceCodeDirective; list rubocop-graphql under `plugins` in that config"
        ),
        "{:?}",
        report.failed
    );
}

#[test]
fn a_missing_gem_that_may_configure_every_cop_leaves_only_the_syntax_check() {
    for config in [
        "inherit_gem:\n  rubocop-no-such-style: rubocop.yml\n",
        "plugins: rubocop-no-such-style\n",
        "require: rubocop-no-such-style\n",
    ] {
        let Some(report) = ruby(&format!("{config}{QUIET}")) else {
            return;
        };
        assert_eq!(
            report.rules,
            ["broken.rb:3 rubocop/Lint/Syntax"],
            "{config}"
        );
        assert_eq!(
            report.failed,
            [
                "rubocop could not lint .rubocop.yml: rubocop-no-such-style did not load, so only the syntax of 5 files was checked; run `gem install rubocop-no-such-style`"
            ]
        );
    }
}

#[test]
fn a_missing_plugin_invents_nothing_and_a_misspelled_cop_is_still_told() {
    let plugin = "plugins: rubocop-rails\n";
    let Some(report) = ruby_with(&[
        (
            ".rubocop.yml",
            &format!(
                "{plugin}AllCops:\n  NewCops: disable\n  SuggestExtensions: false\n  MigratedSchemaVersion: '20250101000000'\nLayout/EndOfLine:\n  Enabled: false\n"
            ),
        ),
        ("db/migrate/20200101000000_old.rb", "puts 1  \n"),
        ("db/migrate/20260101000000_new.rb", "puts 1  \n"),
        (
            "app.rb",
            "# frozen_string_literal: true\n\nputs 1 # rubocop:disable Rails\n",
        ),
    ]) else {
        return;
    };
    let about = |path: &str| {
        report
            .rules
            .iter()
            .filter(|rule| rule.starts_with(path))
            .count()
    };
    assert_eq!(
        about("db/migrate/20200101000000_old.rb"),
        0,
        "{:?}",
        report.rules
    );
    assert!(
        about("db/migrate/20260101000000_new.rb") > 0,
        "{:?}",
        report.rules
    );
    assert_eq!(about("app.rb"), 0, "{:?}", report.rules);
    let report = ruby(&format!(
        "{plugin}{QUIET}Style/NoSuchCop:\n  Enabled: true\n"
    ))
    .unwrap();
    assert!(
        report.failed[0].contains("unrecognized cop or department Style/NoSuchCop"),
        "{:?}",
        report.failed
    );
}

#[test]
fn a_local_cop_file_that_needs_a_missing_plugin_leaves_only_the_syntax_check() {
    for (text, told) in [
        (
            "require 'rubocop-performance'\n",
            "rubocop-performance and ./lib/cops.rb (cannot load such file -- rubocop-performance)",
        ),
        ("raise 'boom'\n", "rubocop-graphql and ./lib/cops.rb (boom)"),
    ] {
        let plugin = if told.contains("graphql") {
            "plugins: rubocop-graphql\n"
        } else {
            ""
        };
        let config = format!("{plugin}require: ./lib/cops.rb\n{QUIET}");
        let Some(report) = ruby_with(&[(".rubocop.yml", &config), ("lib/cops.rb", text)]) else {
            return;
        };
        assert_eq!(report.rules, ["broken.rb:3 rubocop/Lint/Syntax"], "{told}");
        assert!(
            report.failed[0].starts_with(&format!(
                "rubocop could not lint .rubocop.yml: {told} did not load, so only the syntax"
            )),
            "{:?}",
            report.failed
        );
    }
}

#[test]
fn many_configs_that_need_the_same_gem_are_told_in_one_message() {
    for gem in ["rubocop-graphql", "rubocop-md"] {
        let needs = format!("plugins: {gem}\n{QUIET}");
        let short = format!("{needs}Layout/LineLength:\n  Enabled: false\n");
        let Some(report) = ruby_with(&[
            ("a/.rubocop.yml", &needs),
            ("a/a.rb", "puts 1  \n"),
            ("b/.rubocop.yml", &short),
            ("b/b.rb", "puts 1  \n"),
        ]) else {
            return;
        };
        assert_eq!(report.failed.len(), 1, "{:?}", report.failed);
        let told = format!(
            "rubocop could not lint a/.rubocop.yml, b/.rubocop.yml: {gem} did not load, so 2 files were not checked"
        );
        assert!(report.failed[0].starts_with(&told), "{:?}", report.failed);
        for path in ["a/a.rb", "b/b.rb"] {
            let below = format!("{path}:1 rubocop/Layout/TrailingWhitespace");
            assert!(report.rules.contains(&below), "{:?}", report.rules);
        }
    }
}

fn told(report: &Report, wanted: &str) {
    let told = report.failed.iter().any(|failed| failed.contains(wanted));
    assert!(told, "{wanted}: {:?}", report.failed);
    assert_eq!(report.code, Some(1), "{}", report.stderr);
}

#[test]
fn a_batch_that_rubocop_never_finished_is_told_next_to_the_others() {
    let stop = "exit!(3) if ARGV.any? { |file| file.end_with?('z.rb') }\n";
    let names: Vec<String> = (0..256).map(|index| format!("a{index:03}.rb")).collect();
    for (plugin, all) in [("", 1), ("plugins: rubocop-graphql\n", 2)] {
        let config = format!("{plugin}require: ./stop.rb\n{QUIET}");
        let ruby = names.iter().map(|name| (name.as_str(), "puts 1  \n"));
        let mut files: Vec<(&str, &str)> = ruby.collect();
        files.extend([(".rubocop.yml", config.as_str()), ("z.rb", "puts 1  \n")]);
        files.push(("stop.rb", stop));
        let Some(rubocop) = official("RASP_PARITY_RUBOCOP", "rubocop") else {
            return;
        };
        let project = Project::new(&files);
        let report = project.lint(&[("RASP_RUBOCOP", &rubocop)]);
        assert_eq!(report.failed.len(), all, "{:?}", report.failed);
        told(&report, "; this is about ");
        told(&report, " to z.rb");
    }
}

#[test]
fn a_config_whose_rubocop_never_ends_leaves_the_others_checked() {
    let Some(rubocop) = official("RASP_PARITY_RUBOCOP", "rubocop") else {
        return;
    };
    let slow = format!("require: ./slow.rb\n{QUIET}");
    for gemfile in ["Gemfile", "none.txt"] {
        let project = Project::new(&[
            ("rasp.toml", "[limits]\ntimeout = 10\n"),
            ("p/.rubocop.yml", &slow),
            (&format!("p/{gemfile}"), ""),
            ("p/slow.rb", "sleep 300\n"),
            ("q/.rubocop.yml", QUIET),
            (&format!("q/{gemfile}"), ""),
            ("q/b.rb", "puts 1  \n"),
        ]);
        let report = project.lint(&[("RASP_RUBOCOP", &rubocop)]);
        let below = "q/b.rb:1 rubocop/Layout/TrailingWhitespace".to_owned();
        assert!(report.rules.contains(&below), "{:?}", report.rules);
        assert_eq!(report.failed.len(), 1, "{:?}", report.failed);
        told(&report, "rubocop could not lint p/.rubocop.yml: ");
        told(&report, "timed out");
    }
}

#[test]
fn a_cop_that_fails_on_a_file_is_told() {
    let cop = "module RuboCop\n  module Cop\n    module Lint\n      class Boom < Base\n        def on_send(node)\n          raise 'boom' if node.method?(:boom)\n        end\n      end\n    end\n  end\nend\n";
    let config = format!("require: ./boom.rb\n{QUIET}");
    let Some(report) = ruby_with(&[
        (".rubocop.yml", &config),
        ("boom.rb", cop),
        ("a b/c.rb", "boom 1  \n"),
        ("d.rb", "boom 1\n"),
        ("e.rb", "boom 1\n"),
        ("f.rb", "boom 1\n"),
    ]) else {
        return;
    };
    let found = "a b/c.rb:1 rubocop/Layout/TrailingWhitespace".to_owned();
    assert!(report.rules.contains(&found), "{:?}", report.rules);
    assert_eq!(
        report.failed,
        [
            "rubocop could not lint a b/c.rb, d.rb, e.rb, f.rb: RuboCop itself failed in Lint/Boom, so that cop did not finish"
        ]
    );
    assert_eq!(report.code, Some(1));
}

#[test]
fn a_plugin_that_is_not_listed_excludes_nothing() {
    let Some(rubocop) = official("RASP_PARITY_RUBOCOP", "rubocop") else {
        return;
    };
    let config = format!("{QUIET}Rails/Output:\n  Enabled: true\n");
    let project = Project::new(&[(".rubocop.yml", &config), ("bin/x.rb", "def (\n")]);
    let report = project.lint(&[("RASP_RUBOCOP", &rubocop)]);
    assert_eq!(report.rules, ["bin/x.rb:1 rubocop/Lint/Syntax"]);
    told(&report, "list rubocop-rails under `plugins` in that config");
}

#[test]
fn a_run_that_stops_early_still_names_the_missing_plugin() {
    let config = format!("plugins: rubocop-graphql\n{QUIET}");
    let configs = [(".rubocop", "--fail-fast\n"), (".rubocop.yml", &*config)];
    let Some(report) = ruby_with(&configs) else {
        return;
    };
    told(&report, "RuboCop stopped after ");
    told(&report, "rubocop-graphql did not load, so ");
}

#[cfg(unix)]
#[test]
fn a_run_that_stops_early_says_so_when_the_temporary_folder_is_a_link() {
    let Some(rubocop) = official("RASP_PARITY_RUBOCOP", "rubocop") else {
        return;
    };
    let real = empty();
    let link = empty();
    let link = link.path().join("tmp");
    std::os::unix::fs::symlink(real.path(), &link).unwrap();
    for plugin in ["", "plugins: rubocop-graphql\n"] {
        let config = format!("{plugin}{QUIET}");
        let project = Project::new(&[
            (".rubocop", "--fail-fast\n"),
            (".rubocop.yml", &config),
            ("a.rb", "puts 1  \n"),
            ("b.rb", "puts 1  \n"),
        ]);
        let report = project.lint(&[("RASP_RUBOCOP", &rubocop), ("TMPDIR", &link)]);
        told(&report, ".rubocop.yml: RuboCop stopped after ");
        assert!(!report.stderr.contains("symlink"), "{}", report.stderr);
        let failed = report.failed.join("\n");
        assert!(!failed.contains("symlink"), "{failed}");
    }
}

#[test]
fn a_missing_plugin_of_the_home_folder_is_not_told_as_a_run_that_failed() {
    let Some(rubocop) = official("RASP_PARITY_RUBOCOP", "rubocop") else {
        return;
    };
    let home = empty();
    let config = format!("plugins: rubocop-graphql\n{QUIET}");
    std::fs::write(home.path().join(".rubocop.yml"), config).unwrap();
    let clean = "# frozen_string_literal: true\n\nputs 1\n";
    let report =
        Project::new(&[("a.rb", clean)]).lint(&[("RASP_RUBOCOP", &rubocop), ("HOME", home.path())]);
    let start = "rubocop could not lint your RuboCop config: rubocop-graphql did not load";
    told(&report, start);
}

const ENGINE: &str = "engines/an engine/.rubocop.yml";

#[test]
fn a_nested_config_that_needs_a_missing_gem_leaves_the_other_folders_checked() {
    let Some(plain) = ruby(QUIET) else {
        return;
    };
    let below = |rule: &&String| rule.starts_with("engines/");
    assert!(
        plain.rules.iter().any(|rule| below(&rule)),
        "{:?}",
        plain.rules
    );
    for (config, reason) in [
        (
            "plugins: rubocop-graphql\n",
            "rubocop-graphql did not load, so 1 file was not checked by its cops or by Lint/CopDirectiveSyntax, Lint/MissingCopEnableDirective, Lint/RedundantCopDisableDirective, Lint/RedundantCopEnableDirective, Migration/DepartmentName, Style/DirectiveScope, Style/DisableCopsWithinSourceCodeDirective; run `gem install rubocop-graphql`",
        ),
        (
            "plugins: rubocop-no-such-style\n",
            "rubocop-no-such-style did not load, so only the syntax of 1 file was checked; run `gem install rubocop-no-such-style`",
        ),
        (
            "Style/NoSuchCop:\n  Enabled: true\n",
            "failed: Error: unrecognized cop or department Style/NoSuchCop found in",
        ),
    ] {
        let nested = format!("{config}{QUIET}");
        let report = ruby_with(&[(".rubocop.yml", QUIET), (ENGINE, &nested)]).unwrap();
        let expected: Vec<&String> = plain
            .rules
            .iter()
            .filter(|rule| !below(rule) || config.contains("graphql"))
            .collect();
        assert_eq!(
            report.rules.iter().collect::<Vec<_>>(),
            expected,
            "{config}"
        );
        assert_eq!(report.failed.len(), 1, "{:?}", report.failed);
        assert!(
            report.failed[0].starts_with(&format!("rubocop could not lint {ENGINE}: {reason}")),
            "{:?}",
            report.failed
        );
        assert_eq!(report.code, Some(1));
    }
}

#[test]
fn a_project_below_that_needs_a_missing_gem_keeps_its_excludes_and_is_named() {
    let shared = "AllCops:\n  NewCops: disable\n  SuggestExtensions: false\n  Exclude:\n    - db/*schema.rb\n";
    let api = "inherit_from: config/shared.yml\nplugins: rubocop-graphql\n";
    let web = "inherit_from: ../config/shared.yml\nplugins: rubocop-sequel\n";
    let dirty = "puts 1  \n";
    let Some(report) = ruby_with(&[
        (".rubocop.yml", QUIET),
        ("api/.rubocop.yml", api),
        ("api/Gemfile", ""),
        ("api/config/shared.yml", shared),
        ("api/db/schema.rb", dirty),
        ("api/lib/a.rb", dirty),
        ("my web/.config/.rubocop.yml", web),
        ("my web/Gemfile", ""),
        ("my web/config/shared.yml", shared),
        ("my web/lib/b.rb", dirty),
    ]) else {
        return;
    };
    let trailing: Vec<&str> = report
        .rules
        .iter()
        .filter_map(|rule| rule.strip_suffix(":1 rubocop/Layout/TrailingWhitespace"))
        .collect();
    assert!(trailing.contains(&"api/lib/a.rb"), "{:?}", report.rules);
    assert!(!trailing.contains(&"api/db/schema.rb"), "{trailing:?}");
    assert_eq!(report.failed.len(), 2, "{:?}", report.failed);
    for told in [
        "rubocop could not lint api/.rubocop.yml: rubocop-graphql did not load",
        "rubocop could not lint my web/.config/.rubocop.yml: rubocop-sequel did not load",
    ] {
        assert!(
            report.failed.iter().any(|failed| failed.starts_with(told)),
            "{:?}",
            report.failed
        );
    }
    assert_eq!(report.code, Some(1));
}

#[test]
fn a_cop_that_does_not_exist_still_stops_rubocop() {
    let Some(report) = ruby(&format!("{QUIET}Style/NoSuchCop:\n  Enabled: true\n")) else {
        return;
    };
    assert!(report.rules.is_empty(), "{:?}", report.rules);
    assert!(
        report.failed[0].contains("unrecognized cop or department Style/NoSuchCop"),
        "{:?}",
        report.failed
    );
    assert_eq!(report.code, Some(1));
}
