use std::path::{Path, PathBuf};
use std::process::{Command, Output};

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
        Self::lint_in(&self.root(), paths, env)
    }

    fn command(dir: &Path, args: &[&str], env: &[(&str, &Path)]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        _ = command
            .arg("lint")
            .args(args)
            .current_dir(dir)
            .env("NO_COLOR", "1")
            .env_remove("GITHUB_ACTIONS")
            .env_remove("BUNDLE_GEMFILE")
            .env_remove("CARGO_TARGET_DIR")
            .env_remove("GOFLAGS")
            .env_remove("GOTOOLCHAIN");
        for (key, value) in env {
            _ = command.env(key, value);
        }
        command.output().unwrap()
    }

    fn lint_in(dir: &Path, paths: &[&str], env: &[(&str, &Path)]) -> Report {
        let args = [&["--output-format", "json"], paths].concat();
        let output = Self::command(dir, &args, env);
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

impl Report {
    fn unchecked(&self) -> Vec<&str> {
        let mut crates: Vec<&str> = self
            .failed
            .iter()
            .filter_map(|told| told.strip_prefix("clippy could not lint "))
            .filter_map(|told| told.split_once("Cargo.toml: "))
            .map(|(folder, _)| folder.trim_end_matches('/'))
            .collect();
        crates.sort_unstable();
        crates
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

#[test]
fn an_error_in_a_c_file_is_reported_in_the_folder_of_its_package() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let project = Project::new(&[
        ("go.mod", "module example.com/app\n\ngo 1.21\n"),
        ("bridge.c", "\n\n"),
        ("app/bridge.c", "\n\n"),
        ("pkg/native/a.go", "package native\n\nimport \"C\"\n"),
        ("pkg/native/bridge.c", "\n#include \"no_such_file.h\"\n"),
        ("inc/x.h", "\n"),
        ("pkg/header/a.go", "package header\n\nimport \"C\"\n"),
        ("pkg/header/x.c", "#include \"inc/x.h\"\n"),
        ("pkg/header/inc/x.h", "\n#error broken\n"),
    ]);
    let report = project.lint(&[("RASP_GO", &go), ("CGO_ENABLED", Path::new("1"))]);
    assert!(
        report
            .rules
            .contains(&"pkg/native/bridge.c:2 govet/compile".to_owned()),
        "{:?} {:?}",
        report.rules,
        report.failed
    );
    let vetted = report.rules.iter().filter(|rule| rule.contains(" govet/"));
    assert_eq!(
        vetted.collect::<Vec<_>>(),
        [
            "pkg/header/inc/x.h:2 govet/compile",
            "pkg/native/bridge.c:2 govet/compile"
        ]
    );
    assert_eq!(report.code, Some(1));
}

#[test]
fn a_broken_go_work_is_told_and_invents_no_error() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let project = Project::new(&[
        ("go.work", "go 1.21\n\nuse (\n\t./a\n\t./gone\n)\n"),
        ("a/go.mod", "module example.com/a\n\ngo 1.21\n"),
        ("a/a.go", "package a\n\nfunc F(x int) {\n\tx = x\n}\n"),
    ]);
    let report = project.lint(&[("RASP_GO", &go)]);
    assert_eq!(report.rules, ["a/a.go:4 govet/assign"]);
    assert!(
        report.failed[0].contains("gone")
            && report.failed[0].contains("only checked without types: a"),
        "{:?}",
        report.failed
    );
    assert_eq!(report.code, Some(1));
}

#[test]
fn an_error_above_the_root_only_counts_for_what_imports_it() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let project = Project::new(&[
        ("go.mod", "module example.com/up\n\ngo 1.21\n"),
        ("sib/a.go", "package sib\n\nvar A = gone\n"),
        ("sub/a/a.go", "package a\n\nfunc F() {}\n"),
    ]);
    let sub = project.root().join("sub");
    let status = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&sub)
        .status()
        .unwrap();
    assert!(status.success());
    let env: [(&str, &Path); 1] = [("RASP_GO", &go)];
    let report = Project::lint_in(&sub, &["."], &env);
    assert!(report.rules.is_empty(), "{:?}", report.rules);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.code, Some(0), "{}", report.stderr);
    let importer = "package a\n\nimport _ \"example.com/up/sib\"\n";
    std::fs::write(sub.join("a/b.go"), importer).unwrap();
    let report = Project::lint_in(&sub, &["."], &env);
    assert!(
        report.failed[0].contains("undefined: gone") && report.failed[0].ends_with(": a"),
        "{:?}",
        report.failed
    );
    assert_eq!(report.code, Some(1));
}

#[test]
fn settings_that_go_env_wrote_choose_the_files() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let project = Project::new(&[
        ("env", "GOFLAGS=-tags=foo\n"),
        (
            "p/a.go",
            "//go:build foo\n\npackage p\n\nfunc F(x int) {\n\tx = x\n}\n\ntype T struct{}\n",
        ),
        ("p/a_test.go", "package p\n\nfunc ExampleT_M() {\n}\n"),
    ]);
    let config = project.root().join("env");
    let report = project.lint(&[("RASP_GO", &go), ("GOENV", &config)]);
    assert_eq!(
        report.rules,
        ["p/a.go:6 govet/assign", "p/a_test.go:3 govet/tests"]
    );
}

#[test]
fn a_c_error_in_another_module_names_what_imports_it() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let healthy = "int f(void) { return 1; }\n";
    let project = Project::new(&[
        (
            "go.mod",
            "module (\n\texample.com/app\n)\n\ngo 1.21\n\nrequire example.com/apptools v1.0.0\n\nreplace example.com/apptools => ./b\n",
        ),
        ("x.c", healthy),
        ("tools/x.c", healthy),
        (
            "tools/a.go",
            "package tools\n\n// int f(void);\nimport \"C\"\n\nvar A = C.f()\n",
        ),
        (
            "use/a.go",
            "package use\n\nimport _ \"example.com/apptools\"\n",
        ),
        ("b/go.mod", "module example.com/apptools\n\ngo 1.21\n"),
        ("b/a.go", "package apptools\n\nimport \"C\"\n"),
        ("b/x.c", "#include \"no_such_file.h\"\n"),
    ]);
    let env = [("RASP_GO", &*go), ("CGO_ENABLED", Path::new("1"))];
    let report = project.lint(&env);
    let vetted = report.rules.iter().filter(|rule| rule.contains(" govet/"));
    assert_eq!(vetted.collect::<Vec<_>>(), ["b/x.c:1 govet/compile"]);
    assert!(
        report
            .failed
            .iter()
            .any(|failure| failure.contains("go.mod") && failure.ends_with(": use")),
        "{:?}",
        report.failed
    );
    assert_eq!(report.code, Some(1));
}

#[test]
fn an_error_in_a_module_cache_inside_the_project_names_what_imports_it() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let project = Project::new(&[
        (".gitignore", "cache/\n"),
        (
            "go.mod",
            "module example.com/app\n\ngo 1.21\n\nrequire example.com/dep v1.0.0\n\nreplace example.com/dep => ./cache/dep@v1.0.0\n",
        ),
        ("use/a.go", "package use\n\nimport _ \"example.com/dep\"\n"),
        (
            "cache/dep@v1.0.0/go.mod",
            "module example.com/dep\n\ngo 1.21\n",
        ),
        ("cache/dep@v1.0.0/a.go", "package dep\n\nvar A = gone\n"),
    ]);
    let report = project.lint(&[("RASP_GO", &go)]);
    assert!(report.rules.is_empty(), "{:?}", report.rules);
    assert!(
        report.failed[0].contains("undefined: gone") && report.failed[0].ends_with(": use"),
        "{:?}",
        report.failed
    );
    assert_eq!(report.code, Some(1));
}

#[cfg(unix)]
#[test]
fn a_project_reached_through_a_link_keeps_its_paths() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let project = Project::new(&[
        ("go.mod", "module example.com/app\n\ngo 1.21\n"),
        ("p/a.go", "package p\n\nfunc F(x int) {\n\tx = x\n}\n"),
        ("c/a.go", "package c\n\nimport \"C\"\n"),
        ("c/x.c", "#include \"no_such_file.h\"\n"),
    ]);
    let link = project.dir.path().join("link");
    std::os::unix::fs::symlink(project.root(), &link).unwrap();
    let env = [
        ("RASP_GO", &*go),
        ("CGO_ENABLED", Path::new("1")),
        ("PWD", &*link),
    ];
    let report = Project::lint_in(&link, &["."], &env);
    let vetted = report.rules.iter().filter(|rule| rule.contains(" govet/"));
    assert_eq!(
        vetted.collect::<Vec<_>>(),
        ["c/x.c:1 govet/compile", "p/a.go:4 govet/assign"]
    );
}

#[test]
fn a_module_with_nothing_to_build_here_is_checked_file_by_file() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let cache = empty();
    let tools = "//go:build tools\n\npackage tools\n\nimport _ \"fmt\"\n";
    let mut files = vec![
        ("go.mod", "module example.com/tools\n\ngo 1.21\n"),
        ("tools.go", tools),
    ];
    let env: [(&str, &Path); 2] = [("RASP_GO", &go), ("GOMODCACHE", cache.path())];
    let report = Project::new(&files).lint(&env);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.code, Some(0), "{}", report.stderr);
    files.push(("b/a.go", "//go:build tools\n\npackage b\n\nfunc {\n"));
    let report = Project::new(&files).lint(&env);
    assert_eq!(report.rules, ["b/a.go:5 govet/compile"]);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
}

fn loose_files() -> Vec<(&'static str, String)> {
    let assign = |name: &str| format!("func {name}(x int) {{\n\tx = x\n}}\n");
    vec![
        (
            "mod/go.mod",
            "module example.com/app\n\ngo 1.21\n".to_owned(),
        ),
        ("mod/a.go", "package app\n".to_owned()),
        (
            "scripts one/a.go",
            format!("package main\n\n{}\nfunc main() {{}}\n", assign("run")),
        ),
        (
            "scripts one/b.go",
            "package main\n\nvar run func()\n\nfunc main() {\n\tif run == nil {\n\t}\n}\n"
                .to_owned(),
        ),
        (
            "whole/a.go",
            format!("\u{feff}package p\r\n\r\n{}", assign("é")),
        ),
        (
            "whole/b.go",
            "package p\n\ntype T struct{}\n\nfunc (T) M() {}\n".to_owned(),
        ),
        (
            "whole/b_test.go",
            "package p\n\nfunc ExampleT_M() {\n}\n\nfunc ExampleT_N() {\n}".to_owned(),
        ),
        ("broken/a.go", "package p\n\nfunc {\n".to_owned()),
        ("broken/b.go", format!("package p\n\n{}", assign("b"))),
        ("broken/_c.go", "func {\n".to_owned()),
        ("empty/a.go", String::new()),
        ("testdata/a.go", "func {\n".to_owned()),
        ("vendor/x/a.go", "func {\n".to_owned()),
    ]
}

#[test]
fn go_files_outside_every_module_are_checked_without_types_and_told() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let project = go_project(&loose_files());
    let report = project.lint(&[("RASP_GO", &go)]);
    assert_eq!(
        report.rules,
        [
            "broken/_c.go:1 govet/compile",
            "broken/a.go:3 govet/compile",
            "broken/b.go:4 govet/assign",
            "empty/a.go:1 govet/compile",
            "scripts one/a.go:4 govet/assign",
            "whole/a.go:4 govet/assign",
            "whole/b_test.go:6 govet/tests",
        ],
        "{:?}",
        report.failed
    );
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert!(
        report.stderr.contains(
            "warning: 9 Go files are in no module, so go vet only ran the checks that need no types: broken, empty, scripts one, whole\n"
        ),
        "{}",
        report.stderr
    );
    assert!(
        report.stderr.contains(
            "warning: 1 Go file is left out by Go because of a name such as testdata, vendor or _x.go or an ignore line in go.mod, so go vet did not run: testdata\n"
        ),
        "{}",
        report.stderr
    );
    assert_eq!(report.code, Some(1));
}

#[test]
fn a_loose_folder_that_is_not_whole_invents_no_missing_method() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let example = "package p\n\ntype T struct{}\n\nfunc ExampleT_M() {\n}\n";
    let project = Project::new(&[
        ("parse/a_test.go", example),
        ("parse/m.go", "package p\n\nfunc (T) M() {}\n\nfunc {\n"),
        ("twice/a_test.go", example),
        (
            "twice/b.go",
            "package p\n\nfunc (T) M() {}\n\nfunc F() {}\n",
        ),
        ("twice/c.go", "package p\n\nfunc F() {}\n"),
        (
            "own/a.go",
            "package p\n\nfunc append(a []int) int { return len(a) }\n",
        ),
        (
            "own/a_plan9.go",
            "package p\n\nfunc F() int {\n\treturn append([]int{})\n}\n",
        ),
    ]);
    let env: [(&str, &Path); 1] = [("RASP_GO", &go)];
    let report = project.lint(&env);
    assert_eq!(report.rules, ["parse/m.go:5 govet/compile"]);
    let report = project.lint_paths(&["parse/a_test.go"], &env);
    assert!(report.rules.is_empty(), "{:?}", report.rules);
    assert_eq!(report.code, Some(0), "{}", report.stderr);
}

#[test]
fn loose_go_files_that_a_constraint_or_a_folder_hides_are_checked() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let assign = "package main\n\nfunc main() {\n\tx := 1\n\tx = x\n}\n";
    let ignored = format!("//go:build ignore\n\n{assign}");
    let project = Project::new(&[
        ("gen/a.go", &ignored),
        ("gen/b.go", "//go:build ignore\n\npackage main\n\nfunc {\n"),
        (".ci/a.go", assign),
        ("_t/a.go", assign),
    ]);
    let env: [(&str, &Path); 1] = [("RASP_GO", &go)];
    let report = project.lint_paths(&["gen", ".ci/a.go", "_t/a.go"], &env);
    assert_eq!(
        report.rules,
        [
            ".ci/a.go:5 govet/assign",
            "_t/a.go:5 govet/assign",
            "gen/a.go:7 govet/assign",
            "gen/b.go:5 govet/compile",
        ]
    );
    std::fs::write(project.dir.path().join("out.go"), assign).unwrap();
    let report = project.lint_paths(&["../out.go"], &env);
    assert_eq!(
        report.rules.len(),
        1,
        "{:?} {}",
        report.rules,
        report.stderr
    );
    assert_eq!(report.code, Some(1), "{}", report.stderr);
}

#[test]
fn a_named_go_file_outside_every_module_is_checked_in_its_package() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let mut files = loose_files();
    files.push((
        "whole/c_test.go",
        "package p\n\nfunc ExampleT_M() {\n}\n".to_owned(),
    ));
    let project = go_project(&files);
    let env: [(&str, &Path); 1] = [("RASP_GO", &go)];
    let report = project.lint_paths(&["whole/c_test.go"], &env);
    assert!(report.rules.is_empty(), "{:?}", report.rules);
    assert!(
        report.stderr.contains("warning: 1 Go file is in no module"),
        "{}",
        report.stderr
    );
    assert_eq!(report.code, Some(0), "{}", report.stderr);
    let report = project.lint_paths(&["whole/a.go"], &env);
    assert_eq!(report.rules, ["whole/a.go:4 govet/assign"]);
    let report = project.lint_paths(&["mod"], &env);
    assert!(!report.stderr.contains("in no module"), "{}", report.stderr);
    assert_eq!(report.code, Some(0), "{}", report.stderr);
}

#[test]
fn go_files_outside_every_module_are_checked_without_a_go_toolchain() {
    let project = go_project(&loose_files());
    let bare = empty();
    let report = project.lint(&[("PATH", bare.path())]);
    assert_eq!(report.rules.len(), 7, "{:?}", report.rules);
    assert!(
        report
            .stderr
            .contains("warning: Go is not installed, so Go files were only checked"),
        "{}",
        report.stderr
    );
    assert!(
        !report.stderr.contains("only ran the checks"),
        "{}",
        report.stderr
    );
}

fn left_out_files() -> Vec<(&'static str, String)> {
    let assign = "func f(x int) {\n\tx = x\n}\n";
    vec![
        ("go.mod", "module example.com/app\n\ngo 1.21\n".to_owned()),
        (
            "a.go",
            "package app\n\nfunc append(a []int) int { return len(a) }\n\nvar run func()\n"
                .to_owned(),
        ),
        ("ab/a.go", "package ab\n".to_owned()),
        (
            "ab/é_plan9.go",
            format!("\u{feff}package ab\r\n\r\n// é\r\n{assign}").replace("}\n", "}"),
        ),
        (
            "a_plan9.go",
            "package app\n\nfunc F() int {\n\tif run == nil {\n\t}\n\treturn append([]int{})\n}\n"
                .to_owned(),
        ),
        (
            "a_plan9_test.go",
            "package app\n\nfunc ExampleGone() {\n}\n".to_owned(),
        ),
        (
            "gen.go",
            format!(
                "//go:build ignore\n\npackage main\n\n// +build late\n\n{assign}\nfunc main() {{}}\n"
            ),
        ),
        (
            "gen2.go",
            format!("//go:build ignore\n\npackage main\n\n{assign}\nfunc main() {{}}\n"),
        ),
        ("broken_plan9.go", "package app\n\nfunc {\n".to_owned()),
        ("testdata/a.go", "func {\n".to_owned()),
    ]
}

const LEFT_OUT: [&str; 5] = [
    "ab/é_plan9.go:5 govet/assign",
    "broken_plan9.go:3 govet/compile",
    "gen.go:5 govet/buildtag",
    "gen.go:8 govet/assign",
    "gen2.go:6 govet/assign",
];

#[test]
fn files_that_are_not_built_here_are_checked_without_types() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let project = go_project(&left_out_files());
    let env: [(&str, &Path); 1] = [("RASP_GO", &go)];
    let report = project.lint(&env);
    assert_eq!(report.rules, LEFT_OUT, "{:?}", report.failed);
    assert_eq!(report.findings, LEFT_OUT.len());
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert!(!report.stderr.contains("left out"), "{}", report.stderr);
    assert_eq!(report.code, Some(1), "{}", report.stderr);
    let report = project.lint_paths(&["gen2.go"], &env);
    assert_eq!(report.rules, ["gen2.go:6 govet/assign"]);
    let report = project.lint_paths(&["a_plan9.go", "a_plan9_test.go"], &env);
    assert!(report.rules.is_empty(), "{:?}", report.rules);
    assert_eq!(report.code, Some(0), "{}", report.stderr);
}

#[test]
fn files_that_are_not_built_here_are_checked_without_a_go_toolchain() {
    let project = go_project(&left_out_files());
    let bare = empty();
    let report = project.lint(&[("PATH", bare.path())]);
    assert_eq!(report.rules, LEFT_OUT, "{:?}", report.failed);
    assert_eq!(report.findings, LEFT_OUT.len());
}

#[test]
fn an_empty_file_that_is_not_built_here_is_an_error() {
    let mut files = left_out_files()[..2].to_vec();
    files.push(("empty_plan9.go", String::new()));
    let project = go_project(&files);
    let bare = empty();
    let report = project.lint(&[("PATH", bare.path())]);
    assert_eq!(report.rules, ["empty_plan9.go:1 govet/compile"]);
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let then = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    for name in ["go.mod", "a.go", "empty_plan9.go"] {
        let file = std::fs::File::options()
            .write(true)
            .open(project.root().join(name))
            .unwrap();
        file.set_modified(then).unwrap();
    }
    let report = project.lint(&[("RASP_GO", &go)]);
    assert_eq!(report.rules, ["empty_plan9.go:1 govet/compile"]);
    assert_eq!(report.findings, 1);
    assert_eq!(report.code, Some(1), "{}", report.stderr);
}

#[test]
fn a_file_that_is_not_built_here_and_cannot_be_read_is_named() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let project = go_project(&left_out_files()[..2]);
    let text = b"package app\n\n// \xff\n";
    std::fs::write(project.root().join("l_plan9.go"), text).unwrap();
    let env: [(&str, &Path); 1] = [("RASP_GO", &go)];
    let report = project.lint(&env);
    assert_eq!(report.failed.len(), 1, "{:?}", report.failed);
    assert!(
        report.failed[0].contains("l_plan9.go") && report.failed[0].contains("not valid UTF-8"),
        "{:?}",
        report.failed
    );
    assert_eq!(report.code, Some(1), "{}", report.stderr);
    let report = project.lint_paths(&["l_plan9.go"], &env);
    assert_eq!(report.code, Some(2), "{}", report.stderr);
}

#[test]
fn a_named_go_file_that_go_leaves_out_is_told() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let mut files = left_out_files();
    files.push(("ab/_t.go", "func {\n".to_owned()));
    let project = go_project(&files);
    let env: [(&str, &Path); 1] = [("RASP_GO", &go)];
    for (targets, told) in [
        (&["testdata/a.go"][..], "testdata"),
        (&["testdata"], "testdata"),
        (&["a.go", "ab/_t.go"], "ab/_t.go"),
    ] {
        let report = project.lint_paths(targets, &env);
        assert!(report.rules.is_empty(), "{:?}", report.rules);
        assert!(
            report.stderr.contains(&format!(
                "warning: 1 Go file is left out by Go because of a name such as testdata, vendor or _x.go or an ignore line in go.mod, so go vet did not run: {told}\n"
            )),
            "{targets:?} {}",
            report.stderr
        );
        assert_eq!(report.code, Some(0), "{targets:?}");
    }
    let report = project.lint_paths(&["ab"], &env);
    assert!(!report.stderr.contains("left out"), "{}", report.stderr);
}

#[test]
fn everything_below_a_named_folder_that_go_leaves_out_is_told() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let project = Project::new(&[
        (
            "go.mod",
            "module example.com/app\n\ngo 1.25\n\nignore(\n\t./skip // why\n\tany\n)\n",
        ),
        ("a.go", "package app\n"),
        ("testdata/_y/z.go", "func {\n"),
        ("testdata/x/testdata/q.go", "func {\n"),
        ("testdata/q.go", "func {\n"),
        ("skip/a_plan9.go", "func {\n"),
        ("b/any/a_plan9.go", "func {\n"),
        (
            "b/skip/a_plan9.go",
            "package skip\n\nfunc f(x int) {\n\tx = x\n}\n",
        ),
    ]);
    let env: [(&str, &Path); 1] = [("RASP_GO", &go)];
    let report = project.lint(&env);
    assert_eq!(
        report.rules,
        ["b/skip/a_plan9.go:4 govet/assign"],
        "{:?}",
        report.failed
    );
    assert!(!report.stderr.contains("left out"), "{}", report.stderr);
    for (target, told) in [
        ("testdata", "3 Go files are left out"),
        ("skip", "1 Go file is left out"),
        ("b/any/a_plan9.go", "1 Go file is left out"),
    ] {
        let report = project.lint_paths(&[target], &env);
        assert!(report.rules.is_empty(), "{:?}", report.rules);
        assert!(report.stderr.contains(told), "{target} {}", report.stderr);
    }
}

#[test]
fn a_comment_that_was_fixed_or_deleted_is_not_told_again() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let late = "package app\n\n//go:build plan9\n";
    let project = Project::new(&[
        ("go.mod", "module example.com/app\n\ngo 1.21\n"),
        ("a.go", "package app\n"),
        ("b_plan9.go", late),
        ("c_plan9.go", late),
    ]);
    let env: [(&str, &Path); 1] = [("RASP_GO", &go)];
    let report = project.lint(&env);
    assert_eq!(
        report.rules,
        ["b_plan9.go:3 govet/buildtag", "c_plan9.go:3 govet/buildtag"]
    );
    assert_eq!(report.findings, 2);
    std::fs::write(
        project.root().join("b_plan9.go"),
        "//go:build plan9\n\npackage app\n",
    )
    .unwrap();
    std::fs::remove_file(project.root().join("c_plan9.go")).unwrap();
    let report = project.lint(&env);
    assert!(report.rules.is_empty(), "{:?}", report.rules);
    assert_eq!(report.code, Some(0), "{:?}", report.failed);
}

#[test]
fn a_disabled_file_in_a_module_with_nothing_to_build_is_not_checked() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let project = Project::new(&[
        ("go.mod", "module example.com/app\n\ngo 1.21\n"),
        ("_t.go", "package app\n\nfunc {\n"),
        (
            "gen.go",
            "//go:build ignore\n\npackage main\n\nfunc main() {}\n",
        ),
    ]);
    let report = project.lint(&[("RASP_GO", &go)]);
    assert!(report.rules.is_empty(), "{:?}", report.rules);
    assert_eq!(report.code, Some(0), "{:?}", report.failed);
}

#[test]
fn go_itself_tells_which_files_are_not_built_here() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let body = "func f(x int) {\n\tx = x\n}\n";
    let project = go_project(&[
        ("go.mod", "module example.com/app\n\ngo 1.21\n".to_owned()),
        ("a.go", "package app\n".to_owned()),
        (
            "bom.go",
            format!("\u{feff}//go:build plan9\n\npackage app\n\n{body}"),
        ),
        (
            "c.go",
            format!("package app\n\nimport (\n\t\"C\"\n)\n\n{body}"),
        ),
        (
            "exp.go",
            format!("//go:build goexperiment.jsonv2\n\npackage app\n\n{body}"),
        ),
        (
            "level.go",
            format!("//go:build !amd64.v1 && amd64\n\npackage app\n\n{body}"),
        ),
        ("doc.go", format!("/* a */ package documentation\n\n{body}")),
    ]);
    let report = project.lint(&[
        ("RASP_GO", &go),
        ("GOARCH", Path::new("amd64")),
        ("CGO_ENABLED", Path::new("0")),
        ("GOEXPERIMENT", Path::new("nojsonv2")),
    ]);
    assert_eq!(
        report.rules,
        [
            "bom.go:6 govet/assign",
            "c.go:8 govet/assign",
            "doc.go:4 govet/assign",
            "exp.go:6 govet/assign",
            "level.go:6 govet/assign",
        ],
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
    assert_eq!(
        report.unchecked(),
        ["b", "c", "native"],
        "{:?}",
        report.failed
    );
    for failure in &report.failed {
        assert!(
            failure.contains("build command for `native v0.1.0"),
            "{failure}"
        );
    }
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
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.code, Some(1));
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
    assert_eq!(report.unchecked(), [""], "{:?}", report.failed);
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
        assert_eq!(report.unchecked(), [""], "{:?}", report.failed);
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
    assert_eq!(
        report.unchecked(),
        ["native", "tool"],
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
    let wanted = "clippy did not check it: src/lost.rs";
    assert!(report.stderr.contains(wanted), "{}", report.stderr);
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
    assert_eq!(report.unchecked(), ["a"], "{:?}", report.failed);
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
        [
            "t/a.go:6 govet/assign",
            "t/a.go:7 govet/compile",
            "t/b.go:6 govet/assign"
        ]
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
    for (path, crates) in [("fine/shared/s.rs", "user"), ("early/src/b.rs", "early")] {
        let report = project.lint_paths(&[path], &[]);
        assert_eq!(report.unchecked(), [crates], "{path}: {:?}", report.failed);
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
        assert_eq!(report.unchecked(), ["a"], "{path}: {:?}", report.failed);
        assert_eq!(report.code, Some(2), "{path}");
    }
    let report = project.lint(&[]);
    assert_eq!(report.unchecked(), ["a", "b"], "{:?}", report.failed);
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
    assert_eq!(report.unchecked(), [""], "{:?}", report.failed);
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
        assert_eq!(report.code, Some(2), "{}", report.stderr);
        let failure = "rasp: rubocop could not lint p/.rubocop.yml: ";
        assert!(report.stderr.contains(failure), "{}", report.stderr);
        assert!(report.stderr.contains("timed out"), "{}", report.stderr);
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

#[test]
fn verbose_output_still_names_what_was_not_checked() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let cache = empty();
    let project = go_project(&go_files());
    let env: [(&str, &Path); 2] = [("RASP_GO", &go), ("GOMODCACHE", cache.path())];
    let output = Project::command(&project.root(), &["--verbose", "."], &env);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("only checked without types: needs it/..., tested (tests)"),
        "{stderr}"
    );
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn a_build_tag_error_in_assembly_that_is_not_utf_8_is_told() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let project = Project::new(&[
        ("go.mod", "module example.com/app\n\ngo 1.21\n"),
        ("a.go", "package app\n"),
    ]);
    let text = b"//go:build amd64 || arm64\n// +build mips\n\n// \xff\n";
    std::fs::write(project.root().join("f.s"), text).unwrap();
    let report = project.lint(&[("RASP_GO", &go)]);
    assert_eq!(
        report.rules,
        ["f.s:2 govet/buildtag"],
        "{:?}",
        report.failed
    );
    assert_eq!(report.code, Some(1), "{}", report.stderr);
}

#[test]
fn a_folder_that_go_refuses_is_not_taken_for_another_of_that_name() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let project = Project::new(&[
        ("go.mod", "module example.com/app // the app\n\ngo 1.21\n"),
        ("a.go", "package app\n"),
        ("part~1/a.go", "package part\n"),
        ("app/part~1/a.go", "package part\n"),
    ]);
    let report = project.lint(&[("RASP_GO", &go)]);
    let [failure] = report.failed.as_slice() else {
        panic!("{:?}", report.failed);
    };
    assert!(
        failure.contains("only checked without types: app/part~1, part~1"),
        "{failure}"
    );
    assert_eq!(report.code, Some(1));
}

fn half_built() -> Vec<(&'static str, String)> {
    let empty = String::new;
    vec![
        ("script.rs", "fn main() {}\n".to_owned()),
        ("app/Cargo.toml", package("app", "")),
        ("app/build.rs", "fn main() {}\n".to_owned()),
        (
            "app/src/lib.rs",
            "mod a_mod;\n#[cfg(target_os = \"none\")]\nmod none;\ninclude!(\"in cluded.rs\");\n"
                .to_owned(),
        ),
        ("app/src/a_mod.rs", empty()),
        ("app/src/none.rs", empty()),
        ("app/src/in cluded.rs", empty()),
        ("app/src/bin/tool.rs", "fn main() {}\n".to_owned()),
        ("app/tests/ui/a.rs", empty()),
        ("app/tests/ui/b.rs", empty()),
    ]
}

const LOOSE: &str = "1 Rust file is outside every crate, so clippy did not check it: script.rs";
const UNREAD: &str = "3 Rust files are in no target that cargo could build here, so clippy did not check them: app/src/none.rs, app/tests/...";

#[test]
fn rust_files_that_no_target_reads_are_told() {
    let mut files = half_built();
    for finding in [false, true] {
        if finding {
            files[7].1.push_str(EQUAL);
        }
        let project = go_project(&files);
        for _ in 0..2 {
            let report = project.lint(&[]);
            assert!(report.failed.is_empty(), "{:?}", report.failed);
            assert_eq!(report.findings, usize::from(finding), "{:?}", report.rules);
            for wanted in [LOOSE, UNREAD] {
                assert!(report.stderr.contains(wanted), "{}", report.stderr);
            }
            assert_eq!(report.code, Some(i32::from(finding)), "{}", report.stderr);
        }
    }
    let whole = [
        ("Cargo.toml", package("app", "")),
        ("src/lib.rs", "mod a;\n#[cfg(test)]\nmod b;\n".to_owned()),
        ("src/a.rs", String::new()),
        ("src/b.rs", String::new()),
    ];
    let report = go_project(&whole).lint(&[]);
    assert_eq!(report.stderr, "");
    assert_eq!(report.code, Some(0));
}

#[test]
fn a_rust_file_that_another_crate_reads_is_not_called_unchecked() {
    let returns = "pub fn f() -> u8 {\n    return 1;\n}\n".to_owned();
    let lib = "#[path = \"../../common/util.rs\"]\npub mod util;\n#[path = \"../../b/shared.rs\"]\npub mod shared;\n";
    let project = go_project(&[
        ("a/Cargo.toml", package("a", "")),
        ("a/src/lib.rs", lib.to_owned()),
        ("b/Cargo.toml", package("b", "")),
        ("b/src/lib.rs", String::new()),
        ("b/shared.rs", returns.clone()),
        ("common/util.rs", returns),
    ]);
    let report = project.lint(&[]);
    assert_eq!(report.findings, 2, "{:?}", report.rules);
    assert_eq!(report.stderr, "");
    assert_eq!(report.code, Some(0));
}

#[test]
fn a_rust_file_that_no_target_reads_is_told_beside_a_crate_that_does_not_build() {
    let workspace = "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\"]\n";
    let project = go_project(&[
        ("Cargo.toml", workspace.to_owned()),
        ("a/Cargo.toml", package("a", "")),
        (
            "a/src/lib.rs",
            "#[cfg(target_os = \"none\")]\nmod none;\n".to_owned(),
        ),
        ("a/src/none.rs", String::new()),
        ("b/Cargo.toml", package("b", "")),
        (
            "b/build.rs",
            "fn main() {\n    std::process::exit(3);\n}\n".to_owned(),
        ),
        ("b/src/lib.rs", String::new()),
    ]);
    for (paths, code) in [(&["."][..], 1), (&["a/src/none.rs"], 0)] {
        let report = project.lint_paths(paths, &[]);
        let wanted =
            "in no target that cargo could build here, so clippy did not check it: a/src/none.rs";
        assert!(report.stderr.contains(wanted), "{}", report.stderr);
        assert_eq!(report.code, Some(code));
    }
}

#[test]
fn a_file_of_a_crate_that_was_only_a_dependency_is_told() {
    let needs = "[dependencies]\nb = { path = \"../b\", features = [\"extra\"] }\n";
    let project = go_project(&[
        ("a/Cargo.toml", package("a", needs)),
        ("a/src/lib.rs", "pub use b::g;\n".to_owned()),
        ("b/Cargo.toml", package("b", "[features]\nextra = []\n")),
        (
            "b/src/lib.rs",
            "#[cfg(feature = \"extra\")]\npub mod x;\npub fn g() {}\n".to_owned(),
        ),
        ("b/src/x.rs", String::new()),
    ]);
    let report = project.lint(&[]);
    let wanted = "so clippy did not check it: b/src/x.rs";
    assert!(report.stderr.contains(wanted), "{}", report.stderr);
}

#[test]
fn a_few_named_rust_files_are_not_told_as_their_whole_folder() {
    let project = go_project(&half_built());
    let report = project.lint_paths(&["app/src/none.rs", "app/tests/ui/a.rs"], &[]);
    let wanted = "clippy did not check them: app/src/none.rs, app/tests/ui/a.rs";
    assert!(report.stderr.contains(wanted), "{}", report.stderr);
    let report = project.lint_paths(&["app/tests"], &[]);
    let wanted = "clippy did not check them: app/tests/...";
    assert!(report.stderr.contains(wanted), "{}", report.stderr);
}

#[test]
fn an_error_that_two_crates_share_is_reported_for_both() {
    let project = Project::new(&[
        (
            ".cargo/config.toml",
            "[build]\ntarget = \"riscv64gc-unknown-hermit\"\n",
        ),
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\"]\n",
        ),
        ("a/Cargo.toml", &package("a", "")),
        ("a/src/lib.rs", "pub fn f() {}\n"),
        ("b/Cargo.toml", &package("b", "")),
        ("b/src/lib.rs", "pub fn f() {}\n"),
    ]);
    for path in ["a", "b"] {
        let report = project.lint_paths(&[path], &[]);
        assert_eq!(report.rules, [format!("{path}/src/lib.rs:1 rustc/E0463")]);
        assert_eq!(report.code, Some(1));
    }
}

#[test]
fn a_relative_build_folder_is_found_from_a_member() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\"]\n",
        ),
        ("a/Cargo.toml", &package("a", "")),
        (
            "a/src/lib.rs",
            &format!(
                "macro_rules! m {{\n    ($n:ident) => {{\n        mod $n;\n    }};\n}}\nm!(hidden);\n\n{EQUAL}"
            ),
        ),
        ("a/src/hidden.rs", ""),
    ]);
    std::fs::create_dir_all(project.root().join("target")).unwrap();
    for (variable, folder) in [
        ("CARGO_TARGET_DIR", "one"),
        ("CARGO_BUILD_TARGET_DIR", "two"),
        ("CARGO_BUILD_BUILD_DIR", "three"),
    ] {
        let report = project.lint(&[(variable, Path::new(folder))]);
        assert_eq!(report.findings, 1, "{variable}: {:?}", report.rules);
        let is_named = report.stderr.contains("hidden.rs");
        assert!(!is_named, "{variable}: {}", report.stderr);
    }
}

#[test]
fn a_rust_file_beside_a_workspace_without_members_is_outside_every_crate() {
    let project = Project::new(&[
        ("Cargo.toml", "[workspace]\nmembers = []\n"),
        ("script.rs", "fn main() {}\n"),
    ]);
    let report = project.lint(&[]);
    let wanted = "outside every crate, so clippy did not check it: script.rs";
    assert!(report.stderr.contains(wanted), "{}", report.stderr);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.code, Some(0));
}

#[test]
fn loose_rust_files_beside_a_vendored_one_are_named_one_by_one() {
    let project = Project::new(&[
        ("more/a.rs", ""),
        ("more/b.rs", ""),
        ("more/vendor/c.rs", ""),
        ("whole/a.rs", ""),
        ("whole/b.rs", ""),
    ]);
    let report = project.lint(&[]);
    let wanted = "clippy did not check them: more/a.rs, more/b.rs, whole/...";
    assert!(report.stderr.contains(wanted), "{}", report.stderr);
}

#[test]
fn the_cause_that_cargo_gives_below_its_error_is_told() {
    let nightly = format!(
        "cargo-features = [\"no-such-feature\"]\n{}",
        package("a", "")
    );
    let project = go_project(&[("a/Cargo.toml", nightly), ("a/src/lib.rs", String::new())]);
    let report = project.lint(&[]);
    let [failure] = report.failed.as_slice() else {
        panic!("{:?}", report.failed);
    };
    assert!(failure.contains("failed to parse manifest at"), "{failure}");
    assert!(
        failure.contains("`: unknown Cargo.toml feature `no-such-feature`"),
        "{failure}"
    );
    assert_eq!(report.code, Some(1));
}

#[cfg(unix)]
#[test]
fn go_vet_and_tidy_take_turns_when_vet_may_write_go_sum() {
    use std::os::unix::fs::PermissionsExt as _;

    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let project = Project::new(&[
        ("go.mod", "module example.com/app\n\ngo 1.21\n"),
        ("a.go", "package app\n"),
    ]);
    let tools = empty();
    let (fake, log) = (tools.path().join("go"), tools.path().join("log"));
    let script = format!(
        "#!/bin/sh\ncase \"$1 $2\" in\n  vet*) echo vet >> '{log}'; sleep 1; '{go}' \"$@\"; code=$?; echo vetted >> '{log}'; exit $code ;;\n  'mod tidy') echo tidy >> '{log}' ;;\nesac\nexec '{go}' \"$@\"\n",
        log = log.display(),
        go = go.display(),
    );
    std::fs::write(&fake, script).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let flags = Path::new("-mod=mod");
    let report = project.lint(&[("RASP_GO", &fake), ("GOFLAGS", flags)]);
    assert_eq!(
        report.code,
        Some(0),
        "{:?} {}",
        report.failed,
        report.stderr
    );
    let told = std::fs::read_to_string(&log).unwrap();
    assert_eq!(told, "vet\nvetted\ntidy\n");
}

#[cfg(unix)]
#[test]
fn a_rust_fix_that_cannot_be_written_is_told_beside_a_crate_that_does_not_build() {
    use std::os::unix::fs::PermissionsExt as _;

    let clamped = "pub fn f(v: &str) -> String {\n    return v.to_owned();\n}\n";
    let project = Project::new(&[
        (
            "a/Cargo.toml",
            &package("a", "[dependencies]\nno-such-crate-here = \"1\"\n"),
        ),
        ("a/src/lib.rs", ""),
        ("b/Cargo.toml", &package("b", "")),
        ("b/src/lib.rs", clamped),
        ("b/src/other.rs", ""),
    ]);
    let src = project.root().join("b/src");
    let allow = |mode| {
        for path in [src.join("lib.rs"), src.clone()] {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
        }
    };
    allow(0o555);
    let is_root = std::fs::write(src.join("other.rs.new"), "").is_ok();
    let report = project.lint_paths(&["--fix", "."], &[]);
    allow(0o755);
    if is_root {
        return;
    }
    assert!(
        report
            .failed
            .iter()
            .any(|failure| failure.contains("cannot write") && failure.contains("lib.rs")),
        "{:?}",
        report.failed
    );
    assert_eq!(report.code, Some(2), "{}", report.stderr);
    assert_eq!(
        std::fs::read_to_string(src.join("lib.rs")).unwrap(),
        clamped
    );
}

#[test]
fn a_rust_fix_stays_only_where_clippy_can_confirm_it() {
    let tested = "use std::collections::HashMap;\n\n#[must_use]\npub fn f() -> u8 {\n    return 1;\n}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n\n    #[test]\n    fn t() {\n        assert!(HashMap::<u8, u8>::new().is_empty());\n    }\n}\n";
    let alone = "#[must_use]\npub fn f() -> u8 {\n    return 1;\n}\n";
    for (build, code) in [
        ("fn main() {\n    panic!(\"no\")\n}\n", ""),
        ("fn main() {}\n", "pub fn f() -> u8 {\n    \"no\"\n}\n"),
    ] {
        let project = Project::new(&[
            (
                "Cargo.toml",
                "[workspace]\nresolver = \"3\"\nmembers = [\"alone\", \"bad\", \"tested\"]\n",
            ),
            ("alone/Cargo.toml", &package("alone", "")),
            ("alone/src/lib.rs", alone),
            ("bad/Cargo.toml", &package("bad", "")),
            ("bad/build.rs", build),
            ("bad/src/lib.rs", code),
            (
                "tested/Cargo.toml",
                &package(
                    "tested",
                    "[dev-dependencies]\nbad = { path = \"../bad\" }\n",
                ),
            ),
            ("tested/src/lib.rs", tested),
        ]);
        let report = project.lint_paths(&["--fix", "."], &[]);
        let read = |rel| std::fs::read_to_string(project.root().join(rel)).unwrap();
        assert_eq!(read("tested/src/lib.rs"), tested, "{}", report.stderr);
        assert_eq!(
            read("alone/src/lib.rs"),
            alone.replace("return 1;", "1"),
            "{}",
            report.stderr
        );
    }
}

#[test]
fn a_denied_rust_lint_that_keeps_the_tests_from_being_built_is_fixed() {
    let code = "#![deny(clippy::all)]\n\n#[must_use]\npub fn f() -> u8 {\n    return 1;\n}\n";
    let bad = package("bad", "[dependencies]\nno-such-crate-here = \"1\"\n");
    for others in [
        &[][..],
        &[("bad/Cargo.toml", &*bad), ("bad/src/lib.rs", "")],
    ] {
        let one = package("one", "");
        let mut files = vec![
            ("one/Cargo.toml", &*one),
            ("one/src/lib.rs", code),
            (
                "one/tests/t.rs",
                "#[test]\nfn t() {\n    assert_eq!(one::f(), 1);\n}\n",
            ),
        ];
        files.extend(others);
        let project = Project::new(&files);
        let report = project.lint_paths(&["--fix", "."], &[]);
        let fixed = std::fs::read_to_string(project.root().join("one/src/lib.rs")).unwrap();
        assert_eq!(fixed, code.replace("return 1;", "1"), "{}", report.stderr);
        assert_eq!(report.code, Some(i32::from(!others.is_empty())));
    }
}

#[test]
fn a_rust_fix_is_taken_back_when_an_unchecked_crate_compiles_the_file_too() {
    let code = "use std::collections::HashMap;\n\n#[cfg(feature = \"x\")]\n#[must_use]\npub fn f() -> HashMap<u8, u8> {\n    HashMap::new()\n}\n";
    let user = "[lib]\npath = \"../a/src/lib.rs\"\n\n[features]\ndefault = [\"x\"]\nx = []\n\n[dependencies]\nbad = { path = \"../bad\" }\n";
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"3\"\nmembers = [\"a\", \"b\", \"bad\"]\n",
        ),
        ("a/Cargo.toml", &package("a", "[features]\nx = []\n")),
        ("a/src/lib.rs", code),
        ("b/Cargo.toml", &package("b", user)),
        ("bad/Cargo.toml", &package("bad", "")),
        ("bad/build.rs", "fn main() {\n    panic!(\"no\")\n}\n"),
        ("bad/src/lib.rs", ""),
    ]);
    let report = project.lint_paths(&["--fix", "."], &[]);
    let kept = std::fs::read_to_string(project.root().join("a/src/lib.rs")).unwrap();
    assert_eq!(kept, code, "{}", report.stderr);
}

#[test]
fn a_rust_fix_is_taken_back_when_an_unchecked_crate_around_it_compiles_the_file_too() {
    let code = "use std::collections::HashMap;\n\n#[cfg(feature = \"x\")]\n#[must_use]\npub fn f() -> HashMap<u8, u8> {\n    HashMap::new()\n}\n";
    let around = "[lib]\npath = \"a/src/lib.rs\"\n\n[features]\ndefault = [\"x\"]\nx = []\n\n[dependencies]\nbad = { path = \"bad\" }\n\n[workspace]\nresolver = \"3\"\nmembers = [\"a\", \"bad\"]\n";
    let project = Project::new(&[
        ("Cargo.toml", &package("b", around)),
        ("a/Cargo.toml", &package("a", "[features]\nx = []\n")),
        ("a/src/lib.rs", code),
        ("bad/Cargo.toml", &package("bad", "")),
        ("bad/build.rs", "fn main() {\n    panic!(\"no\")\n}\n"),
        ("bad/src/lib.rs", ""),
    ]);
    let report = project.lint_paths(&["--fix", "."], &[]);
    let kept = std::fs::read_to_string(project.root().join("a/src/lib.rs")).unwrap();
    assert_eq!(kept, code, "{}", report.stderr);
}

#[test]
fn denied_rust_lints_that_take_several_passes_are_fixed() {
    let code = "#![deny(clippy::all)]\n\n#[must_use]\npub fn f(x: bool) -> bool {\n    return x == true;\n}\n";
    let stuck = "\n#[must_use]\npub fn g(a: u8, b: u8, c: u8, d: u8, e: u8, f: u8, g: u8, h: u8) -> u8 {\n    a ^ b ^ c ^ d ^ e ^ f ^ g ^ h\n}\n";
    for (rest, exit) in [("", 0), (stuck, 1)] {
        let before = format!("{code}{rest}");
        let project = Project::new(&[
            ("Cargo.toml", &package("one", "")),
            ("src/lib.rs", &before),
            (
                "tests/t.rs",
                "#[test]\nfn t() {\n    assert!(one::f(true));\n}\n",
            ),
        ]);
        let report = project.lint_paths(&["--fix", "."], &[]);
        let left = std::fs::read_to_string(project.root().join("src/lib.rs")).unwrap();
        let wanted = before.replace("return x == true;", "x");
        assert_eq!(left, wanted, "{}", report.stderr);
        assert_eq!(report.code, Some(exit), "{}", report.stderr);
    }
}

#[test]
fn a_test_module_with_a_denied_lint_is_not_called_unchecked() {
    let project = Project::new(&[
        ("Cargo.toml", &package("app", "")),
        (
            "src/lib.rs",
            "#[cfg(test)]\nmod checks;\n#[cfg(test)]\nmod more;\n#[cfg(windows)]\nmod win;\n",
        ),
        (
            "src/checks.rs",
            &format!("{EQUAL}#[test]\nfn t() {{\n    assert!(f(1));\n}}\n"),
        ),
        ("src/more.rs", ""),
        ("src/win.rs", ""),
    ]);
    let report = project.lint(&[]);
    assert_eq!(report.rules, ["src/checks.rs:2 clippy/eq_op"]);
    assert!(
        report
            .stderr
            .contains("so clippy did not check it: src/win.rs"),
        "{}",
        report.stderr
    );
}

#[test]
fn a_program_that_never_started_is_told_beside_an_error_that_did_not_stop_it() {
    let checks = "#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {\n        let _: u8 = \"\";\n    }\n}\n";
    let project = Project::new(&[
        ("Cargo.toml", &package("app", "")),
        ("src/lib.rs", &format!("{EQUAL}{checks}")),
        ("src/main.rs", "fn main() {}\n"),
    ]);
    let report = project.lint(&[]);
    assert_eq!(
        report.rules,
        ["src/lib.rs:2 clippy/eq_op", "src/lib.rs:8 rustc/E0308"]
    );
    assert!(
        report.failed[0].starts_with("clippy could not lint Cargo.toml: "),
        "{:?}",
        report.failed
    );
}

#[test]
fn a_rust_fix_is_taken_back_when_only_another_crate_was_checked_with_the_file() {
    let code = "#[must_use]\npub fn z(v: &crate::V) -> bool {\n    v.len() == 0\n}\n";
    let owner = "macro_rules! mods {\n    ($($m:ident)*) => { $(pub mod $m;)* }\n}\nmods! { x }\npub struct V;\nimpl V {\n    pub fn len(&self) -> usize {\n        0\n    }\n}\n";
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\", \"c\"]\n",
        ),
        ("a/Cargo.toml", &package("a", "")),
        (
            "a/src/lib.rs",
            "#[path = \"../../b/src/x.rs\"]\npub mod x;\npub type V = Vec<u8>;\n",
        ),
        (
            "b/Cargo.toml",
            &package("b", "[dependencies]\nc = { path = \"../c\" }\n"),
        ),
        ("b/src/lib.rs", owner),
        ("b/src/x.rs", code),
        ("c/Cargo.toml", &package("c", "")),
        ("c/src/lib.rs", GONE),
    ]);
    let report = project.lint_paths(&["--fix", "."], &[]);
    let kept = std::fs::read_to_string(project.root().join("b/src/x.rs")).unwrap();
    assert_eq!(kept, code, "{}", report.stderr);
}

#[test]
fn a_program_that_never_started_is_told_whatever_the_test_build_says() {
    let twice = "#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {\n        assert_eq!(gone(1), gone(2));\n    }\n}\n";
    let once = "#[cfg(test)]\nmod tests {\n    fn t() {\n        let _: u8 = \"\";\n    }\n}\n";
    for (settings, checks) in [("", twice), ("[lib]\ntest = false\n", once)] {
        let project = Project::new(&[
            ("Cargo.toml", &package("app", settings)),
            ("src/lib.rs", &format!("{EQUAL}{checks}")),
            ("src/main.rs", "fn main() {}\n"),
        ]);
        let report = project.lint(&[]);
        assert!(
            report
                .failed
                .iter()
                .any(|line| line.starts_with("clippy could not lint Cargo.toml: ")),
            "{settings}{checks}{:?}",
            report.failed
        );
    }
}

#[test]
fn an_error_only_outside_the_test_build_explains_why_a_program_never_started() {
    let project = Project::new(&[
        ("Cargo.toml", &package("app", "")),
        (
            "src/lib.rs",
            "#[cfg(not(test))]\npub fn broken() -> u8 {\n    \"\"\n}\n",
        ),
        ("src/main.rs", "fn main() {}\n"),
    ]);
    let report = project.lint(&[]);
    assert_eq!(report.rules, ["src/lib.rs:3 rustc/E0308"]);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
}

fn says_the_package_was_not_linted(project: &Project, paths: &[&str], manifest: &str) -> bool {
    let report = project.lint_paths(paths, &[]);
    let wanted = format!("clippy could not lint {manifest}: ");
    report.failed.iter().any(|line| line.starts_with(&wanted))
}

#[test]
fn an_error_of_another_build_of_the_library_does_not_hide_an_unchecked_program() {
    let library = "#[cfg(not(test))]\n#[must_use]\npub fn f(a: u32) -> bool {\n    a == a\n}\n#[cfg(feature = \"x\")]\npub fn broken() -> u8 {\n    \"\"\n}\n";
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\"]\n",
        ),
        ("a/Cargo.toml", &package("a", "[features]\nx = []\n")),
        ("a/src/lib.rs", library),
        ("a/src/main.rs", "fn main() {}\n"),
        (
            "b/Cargo.toml",
            &package(
                "b",
                "[build-dependencies]\na = { path = \"../a\", features = [\"x\"] }\n",
            ),
        ),
        ("b/build.rs", "fn main() {}\n"),
        ("b/src/lib.rs", ""),
    ]);
    assert!(says_the_package_was_not_linted(
        &project,
        &["a"],
        "a/Cargo.toml"
    ));
}

#[test]
fn an_error_with_other_help_in_the_test_build_explains_why_a_program_never_started() {
    let project = Project::new(&[
        ("Cargo.toml", &package("app", "")),
        (
            "src/lib.rs",
            "#[cfg(test)]\nfn opened() {}\npub fn go() {\n    openet()\n}\n",
        ),
        ("src/main.rs", "fn main() {}\n"),
    ]);
    let report = project.lint(&[]);
    assert_eq!(report.rules, ["src/lib.rs:4 rustc/E0425"]);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
}

#[test]
fn a_test_module_that_waited_for_another_crate_is_told_with_the_error_of_that_crate() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"d\"]\n",
        ),
        (
            "a/Cargo.toml",
            &package("a", "[dev-dependencies]\nd = { path = \"../d\" }\n"),
        ),
        (
            "a/src/lib.rs",
            "pub fn bad() -> u8 {\n    \"\"\n}\n#[cfg(test)]\nmod tests;\n",
        ),
        ("a/src/tests.rs", EQUAL),
        ("d/Cargo.toml", &package("d", "")),
        ("d/src/lib.rs", GONE),
    ]);
    let report = project.lint_paths(&["a"], &[]);
    assert!(
        report
            .failed
            .iter()
            .any(|line| line.starts_with("clippy could not lint a/Cargo.toml: d/src/lib.rs:")),
        "{:?}",
        report.failed
    );
    let whole = project.lint(&[]);
    assert!(whole.failed.is_empty(), "{:?}", whole.failed);
}

#[cfg(unix)]
#[test]
fn a_test_build_that_was_killed_does_not_hide_an_unchecked_program() {
    use std::os::unix::fs::PermissionsExt;
    let project = Project::new(&[
        ("Cargo.toml", &package("app", "")),
        (
            "src/lib.rs",
            &format!(
                "{EQUAL}#[cfg(test)]\nmod tests {{\n    fn t() {{\n        let _: u8 = \"\";\n    }}\n}}\n"
            ),
        ),
        ("src/main.rs", "fn main() {}\n"),
        (
            "wrap.sh",
            "#!/bin/sh\n\"$@\"\ncode=$?\ncase \" $* \" in *\" --test \"*) [ $code = 0 ] || kill -9 $$ ;; esac\nexit $code\n",
        ),
    ]);
    let wrapper = project.root().join("wrap.sh");
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    let report = project.lint_paths(&["src"], &[("RUSTC_WRAPPER", &wrapper)]);
    assert!(
        report
            .failed
            .iter()
            .any(|line| line.starts_with("clippy could not lint Cargo.toml: ")),
        "{:?}",
        report.failed
    );
}

#[test]
fn an_error_that_the_test_build_prints_twice_does_not_hide_an_unchecked_program() {
    let checks = "#[cfg(test)]\nmod tests {\n    macro_rules! inner {\n        () => {\n            let _: u8 = \"\";\n        };\n    }\n    macro_rules! many {\n        ($($n:ident)*) => { $( #[test] fn $n() { inner!(); } )* }\n    }\n    many! { a b }\n}\n";
    let project = Project::new(&[
        ("Cargo.toml", &package("app", "")),
        ("src/lib.rs", &format!("{EQUAL}{checks}")),
        ("src/main.rs", "fn main() {}\n"),
    ]);
    assert!(says_the_package_was_not_linted(
        &project,
        &["."],
        "Cargo.toml"
    ));
}

#[test]
fn a_rust_fix_is_taken_back_when_only_the_build_script_was_checked_with_the_file() {
    let code = "#[must_use]\npub fn z(v: &crate::V) -> bool {\n    v.len() == 0\n}\n";
    let owner = "macro_rules! mods {\n    ($($m:ident)*) => { $(pub mod $m;)* }\n}\nmods! { x }\npub struct V;\nimpl V {\n    pub fn len(&self) -> usize {\n        0\n    }\n}\n";
    let script = "#[path = \"src/x.rs\"]\nmod x;\ntype V = Vec<u8>;\n\nfn main() {\n    assert!(x::z(&V::new()));\n}\n";
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"b\", \"c\"]\n",
        ),
        (
            "b/Cargo.toml",
            &package("b", "[dependencies]\nc = { path = \"../c\" }\n"),
        ),
        ("b/build.rs", script),
        ("b/src/lib.rs", owner),
        ("b/src/x.rs", code),
        ("c/Cargo.toml", &package("c", "")),
        ("c/src/lib.rs", GONE),
    ]);
    let report = project.lint_paths(&["--fix", "."], &[]);
    let kept = std::fs::read_to_string(project.root().join("b/src/x.rs")).unwrap();
    assert_eq!(kept, code, "{}", report.stderr);
}

const BROKEN: &str = "pub fn f() -> u8 {\n    \"\"\n}\n";

fn repair_and_lint(project: &Project, broken: &str, paths: &[&str]) -> Vec<String> {
    std::fs::write(project.root().join(broken), "pub fn f() {}\n").unwrap();
    project.lint_paths(paths, &[]).rules
}

#[test]
fn the_tests_of_a_library_that_only_a_benchmark_run_builds_are_not_called_clean() {
    let library = "pub fn one() -> u8 {\n    1\n}\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {\n        let _: u8 = \"\";\n    }\n}\n";
    for (bench, is_built) in [("", true), ("bench = false\n", false)] {
        let settings =
            format!("[lib]\ntest = false\n{bench}[dev-dependencies]\nd = {{ path = \"../d\" }}\n");
        let project = Project::new(&[
            (
                "Cargo.toml",
                "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"d\"]\n",
            ),
            ("a/Cargo.toml", &package("a", &settings)),
            ("a/src/lib.rs", library),
            ("d/Cargo.toml", &package("d", "")),
            ("d/src/lib.rs", BROKEN),
        ]);
        assert_eq!(
            says_the_package_was_not_linted(&project, &["a"], "a/Cargo.toml"),
            is_built
        );
        let found = repair_and_lint(&project, "d/src/lib.rs", &["a"]);
        assert_eq!(!found.is_empty(), is_built, "{found:?}");
    }
}

#[test]
fn a_library_that_never_built_with_other_features_is_not_called_clean() {
    let project = |asks: &str| {
        Project::new(&[
            (
                "Cargo.toml",
                "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"l\", \"broken\"]\n",
            ),
            (
                "a/Cargo.toml",
                &package(
                    "a",
                    &format!("[build-dependencies]\nl = {{ path = \"../l\"{asks} }}\n"),
                ),
            ),
            ("a/build.rs", "fn main() {\n    l::one();\n}\n"),
            ("a/src/lib.rs", ""),
            (
                "l/Cargo.toml",
                &package(
                    "l",
                    "[features]\nx = [\"dep:broken\"]\n[dependencies]\nbroken = { path = \"../broken\", optional = true }\n",
                ),
            ),
            (
                "l/src/lib.rs",
                "use std::collections::HashMap;\n\n#[cfg(feature = \"x\")]\npub fn m() -> HashMap<u8, u8> {\n    HashMap::new()\n}\npub fn one() {}\n",
            ),
            ("broken/Cargo.toml", &package("broken", "")),
            ("broken/src/lib.rs", BROKEN),
        ])
    };
    let asked = project(", features = [\"x\"]");
    assert!(says_the_package_was_not_linted(
        &asked,
        &["l"],
        "l/Cargo.toml"
    ));
    let library = asked.root().join("l/src/lib.rs");
    let before = std::fs::read_to_string(&library).unwrap();
    drop(asked.lint_paths(&["--fix", "."], &[]));
    assert_eq!(std::fs::read_to_string(&library).unwrap(), before);
    assert!(!says_the_package_was_not_linted(
        &project(""),
        &["l"],
        "l/Cargo.toml"
    ));
}

#[test]
fn a_program_that_needs_a_feature_of_a_build_dependency_is_expected_with_the_first_resolver() {
    for (resolver, is_built) in [("1", true), ("2", false)] {
        let project = Project::new(&[
            (
                "Cargo.toml",
                &format!("[workspace]\nresolver = \"{resolver}\"\nmembers = [\"a\", \"l\"]\n"),
            ),
            (
                "a/Cargo.toml",
                &package(
                    "a",
                    "[build-dependencies]\nl = { path = \"../l\", features = [\"x\"] }\n",
                ),
            ),
            ("a/build.rs", "fn main() {}\n"),
            ("a/src/lib.rs", ""),
            (
                "l/Cargo.toml",
                &package(
                    "l",
                    "[features]\nx = []\n[[bin]]\nname = \"tool\"\npath = \"tool/main.rs\"\nrequired-features = [\"x\"]\n",
                ),
            ),
            ("l/src/lib.rs", EQUAL),
            ("l/tool/main.rs", "fn main() {}\n"),
        ]);
        assert_eq!(
            says_the_package_was_not_linted(&project, &["l"], "l/Cargo.toml"),
            is_built
        );
    }
}
