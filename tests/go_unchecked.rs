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
    skipped: Vec<String>,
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
            .env("GODEBUG", "goindex=0")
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
        let mut skipped: Vec<String> = report["skipped"]
            .as_array()
            .unwrap()
            .iter()
            .map(|file| format!("{}: {}", text(&file["path"]), text(&file["reason"])))
            .collect();
        skipped.sort();
        Report {
            findings,
            skipped,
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

const HOWEVER_OLD_THE_FILES_ARE: &str = "goindex=0";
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
    assert_eq!(
        report.skipped,
        [
            "needs it/a.go: left out of the Go build here",
            "needs it/below/a.go: left out of the Go build here",
            "tested/a_test.go: in a package that go could not load",
        ]
    );
    let is_refused = |failure: &String| failure.contains("malformed import path");
    assert_eq!(report.failed.len(), 2, "{:?}", report.failed);
    assert!(report.failed.iter().all(is_refused), "{:?}", report.failed);
    assert_eq!(report.code, Some(2));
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
    assert_eq!(report.skipped.len(), 6, "{:?}", report.skipped);
    assert!(
        report.failed[0].contains("1.999")
            && report.failed[0].contains("go vet did not lint 6 files"),
        "{:?}",
        report.failed
    );
    files.truncate(2);
    let report = go_project(&files).lint(&[("RASP_GO", &go), ("GOMODCACHE", cache.path())]);
    assert!(report.rules.is_empty(), "{:?}", report.rules);
    assert_eq!(report.code, Some(2), "{}", report.stderr);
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
        report.stderr.contains("no-such-compiler"),
        "{}",
        report.stderr
    );
    assert_eq!(
        report.skipped,
        [
            "native/a.go: waiting for a C library or compiler",
            "needs it/a.go: left out of the Go build here",
            "needs it/below/a.go: left out of the Go build here",
            "tested/a_test.go: in a package that go could not load",
        ]
    );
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
    assert_eq!(
        report.skipped,
        [
            "needs it/a.go: left out of the Go build here",
            "needs it/below/a.go: left out of the Go build here",
            "tested/a_test.go: in a package that go could not load",
            "zz/a.go: waiting for a C library or compiler",
        ]
    );
}

#[test]
fn a_go_file_beside_a_c_file_that_does_not_compile_is_named() {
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
    assert_eq!(
        report.skipped,
        [
            "pkg/header/a.go: in a package that does not compile",
            "pkg/native/a.go: waiting for a C library or compiler",
        ]
    );
    assert!(
        report.failed.iter().any(|failure| failure
            .replace(": ./", ": ")
            .contains("pkg/header: inc/x.h:2:2: error: ")),
        "{:?}",
        report.failed
    );
    let misplaced = |rule: &String| {
        ["bridge.c:", "app/", "inc/"]
            .iter()
            .any(|start| rule.starts_with(start))
    };
    assert!(!report.rules.iter().any(misplaced), "{:?}", report.rules);
    assert_eq!(report.code, Some(2));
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
    assert!(report.failed[0].contains("gone"), "{:?}", report.failed);
    assert_eq!(
        report.skipped,
        ["a/a.go: in a package that go could not load"]
    );
    assert_eq!(report.code, Some(2));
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
    assert_eq!(vetted.collect::<Vec<_>>(), ["p/a.go:4 govet/assign"]);
    assert_eq!(
        report.skipped,
        ["c/a.go: waiting for a C library or compiler"]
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

const LOOSE: [&str; 10] = [
    "broken/_c.go",
    "broken/a.go",
    "broken/b.go",
    "empty/a.go",
    "scripts one/a.go",
    "scripts one/b.go",
    "testdata/a.go",
    "whole/a.go",
    "whole/b.go",
    "whole/b_test.go",
];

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
    assert_eq!(
        report.skipped,
        LOOSE.map(|file| {
            let why = if file.starts_with("testdata") {
                "in a folder that go vet leaves out"
            } else {
                "outside a Go module, so checked without types"
            };
            format!("{file}: {why}")
        })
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
        ("gen/_c.go", assign),
        ("gen/.d.go", assign),
        (".ci/a.go", assign),
        ("_t/a.go", assign),
    ]);
    let env: [(&str, &Path); 1] = [("RASP_GO", &go)];
    let report = project.lint_paths(&["gen", ".ci/a.go", "_t/a.go"], &env);
    assert_eq!(report.rules, ["gen/a.go:7 govet/assign"]);
    assert_eq!(
        report.skipped,
        [
            ".ci/a.go: in a folder that go vet leaves out",
            "_t/a.go: in a folder that go vet leaves out",
            "gen/.d.go: outside a Go module, so checked without types",
            "gen/_c.go: outside a Go module, so checked without types",
            "gen/a.go: outside a Go module, so checked without types",
            "gen/b.go: outside a Go module, so checked without types",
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
    assert_eq!(report.code, Some(0), "{}", report.stderr);
    let report = project.lint_paths(&["whole/a.go"], &env);
    assert_eq!(report.rules, ["whole/a.go:4 govet/assign"]);
}

#[test]
fn go_files_outside_every_module_are_checked_without_a_go_toolchain() {
    let project = go_project(&loose_files());
    let bare = empty();
    let report = project.lint(&[("PATH", bare.path())]);
    assert_eq!(report.rules.len(), 7, "{:?}", report.rules);
    assert!(
        report.failed[0].contains("Go is not installed")
            && report.failed[0].contains("only ran the checks that need no types on 2 files"),
        "{:?}",
        report.failed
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
    let env: [(&str, &Path); 2] = [
        ("RASP_GO", &go),
        ("GODEBUG", Path::new(HOWEVER_OLD_THE_FILES_ARE)),
    ];
    let report = project.lint(&env);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(
        report.skipped,
        ["l_plan9.go: left out of the Go build here"]
    );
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
    let below = "testdata/a.go: in a folder that go vet leaves out";
    for (targets, told) in [
        (&["testdata/a.go"][..], below),
        (&["testdata"], below),
        (
            &["a.go", "ab/_t.go"],
            "ab/_t.go: left out of the Go build here",
        ),
    ] {
        let report = project.lint_paths(targets, &env);
        assert!(report.rules.is_empty(), "{:?}", report.rules);
        assert_eq!(report.skipped, [told], "{targets:?}");
        assert_eq!(report.code, Some(0), "{targets:?}");
    }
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
        ("skip/whole/a.go", "func {\n"),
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
    for (target, told) in [("testdata", 3), ("skip", 2), ("b/any/a_plan9.go", 1)] {
        let report = project.lint_paths(&[target], &env);
        assert!(report.rules.is_empty(), "{:?}", report.rules);
        assert_eq!(report.skipped.len(), told, "{target} {:?}", report.skipped);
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
    assert_eq!(
        report.skipped,
        [
            "p/q.go: in a package that does not compile",
            "r/r.go: not reached, because a package it imports does not compile",
            "t/t.go: not reached, because a package it imports does not compile",
            "t/t_test.go: not reached, because a package it imports does not compile",
            "u/u.go: in a package that does not compile",
            "u/x_test.go: not reached, because a package it imports does not compile",
        ]
    );
    assert_eq!(report.code, Some(1));
}

#[test]
fn a_type_error_beside_cgo_is_told_once() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let report = Project::new(&[
        ("go.mod", "module example.com/m\n\ngo 1.21\n"),
        (
            "a/a.go",
            "package a\n\n// static int one(void) { return 1; }\nimport \"C\"\n\nvar A string = C.one()\n\nvar B int = \"\"\n",
        ),
        (
            "b/b.go",
            "package b\n\n// #include \"gone.h\"\nimport \"C\"\n\nvar A int = \"\"\n",
        ),
    ])
    .lint(&[("RASP_GO", &go), ("CGO_ENABLED", Path::new("1"))]);
    assert_eq!(
        report.rules,
        ["a/a.go:6 govet/compile", "a/a.go:8 govet/compile"]
    );
    assert_eq!(report.findings, 2, "none is told twice");
    assert_eq!(
        report.skipped,
        ["b/b.go: waiting for a C library or compiler"]
    );
}

#[cfg(unix)]
#[test]
fn the_compiler_is_asked_offline_and_only_about_broken_packages() {
    use std::os::unix::fs::PermissionsExt as _;

    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let tools = empty();
    let (log, asked) = (tools.path().join("log"), tools.path().join("go"));
    let script = format!(
        "#!/bin/sh\ncase \"$*\" in *-export*) echo \"$GOPROXY $GONOPROXY $GOTOOLCHAIN $*\" >> '{}';; esac\nexec '{}' \"$@\"\n",
        log.display(),
        go.display(),
    );
    std::fs::write(&asked, script).unwrap();
    std::fs::set_permissions(&asked, std::fs::Permissions::from_mode(0o755)).unwrap();
    let env: [(&str, &Path); 2] = [("RASP_GO", &asked), ("GOTOOLCHAIN", Path::new("auto"))];
    let project = Project::new(&[
        ("go.mod", "module example.com/m\n\ngo 1.21\n"),
        ("a/a.go", "package a\n\nfunc A(x int) {\n\tx = x\n}\n"),
        ("b/b.go", "package b\n"),
        (
            "e/e.go",
            "package e\n\nimport _ \"embed\"\n\n//go:embed gone.txt\nvar E string\n",
        ),
    ]);
    let report = project.lint(&env);
    assert_eq!(report.rules, ["a/a.go:4 govet/assign"]);
    assert!(!log.exists(), "no package is broken");
    std::fs::write(project.root().join("b/b.go"), "package b\n\nvar B = gone\n").unwrap();
    let report = project.lint(&env);
    assert_eq!(
        report.rules,
        ["a/a.go:4 govet/assign", "b/b.go:3 govet/compile"]
    );
    assert_eq!(report.findings, 2);
    let asked = std::fs::read_to_string(&log).unwrap();
    let (before, rest) = asked.split_once("-overlay ").unwrap();
    let (overlay, after) = rest.split_once(' ').unwrap();
    assert!(overlay.ends_with("overlay.json"), "{asked}");
    assert_eq!(
        format!("{before}{after}"),
        "off none local list -e -export -test -gcflags=-e -json=Error example.com/m/b\n"
    );
}

#[test]
fn a_package_whose_embedded_files_are_missing_is_vetted_all_the_same() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let embeds = |rest: &str| {
        format!("package e\n\nimport _ \"embed\"\n\n//go:embed gone/*.txt\nvar E string\n{rest}")
    };
    let project = go_project(&[
        ("go.mod", "module example.com/m\n\ngo 1.21\n".to_owned()),
        ("e/e.go", embeds("\nvar F int = \"\"\n\nvar E int\n")),
        (
            "u/u.go",
            "package u\n\nimport \"example.com/m/t\"\n\nvar U int = t.T\n".to_owned(),
        ),
        (
            "t/t.go",
            "package t\n\nimport _ \"embed\"\n\n//go:embed gone.txt\nvar T string\n\nfunc F(x int) {\n\tx = x\n}\n"
                .to_owned(),
        ),
        ("x/x.go", "package x\n\nvar X int\n".to_owned()),
        (
            "x/x_test.go",
            "package x\n\nimport _ \"embed\"\n\n//go:embed gone.txt\nvar E string\n\nvar Y string = X\n"
                .to_owned(),
        ),
    ]);
    let env: [(&str, &Path); 1] = [("RASP_GO", &go)];
    let report = project.lint(&env);
    assert_eq!(
        report.rules,
        [
            "e/e.go:10 govet/compile",
            "e/e.go:8 govet/compile",
            "t/t.go:9 govet/assign",
            "u/u.go:5 govet/compile",
            "x/x_test.go:8 govet/compile",
        ],
        "{}",
        report.stderr
    );
    assert_eq!(report.findings, 5);
    assert_eq!(report.code, Some(1));
    assert_eq!(
        report.skipped,
        [
            "t/t.go: waiting for the files that go:embed names",
            "x/x.go: in a package that does not compile"
        ]
    );
    assert!(
        report.stderr.contains("build the embedded files first"),
        "{}",
        report.stderr
    );
    let output = Project::command(&project.root(), &["--output-format", "concise"], &env);
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("E redeclared in this block"), "{text}");
    assert!(!text.contains(".tmp"), "{text}");
    for (name, text) in [
        ("e/e.go", embeds("")),
        ("u/u.go", "package u\n".to_owned()),
        ("x/x_test.go", "package x\n".to_owned()),
        (
            "t/t.go",
            "package t\n\nimport _ \"embed\"\n\n//go:embed gone.txt\nvar T string\n".to_owned(),
        ),
    ] {
        std::fs::write(project.root().join(name), text).unwrap();
    }
    let report = project.lint(&env);
    assert!(report.rules.is_empty(), "{:?}", report.rules);
    assert_eq!(
        report.skipped,
        [
            "e/e.go: waiting for the files that go:embed names",
            "t/t.go: waiting for the files that go:embed names"
        ]
    );
    assert!(report.stderr.contains("build the embedded files first"));
    assert_eq!(report.code, Some(0), "{:?}", report.failed);
}

#[test]
fn every_type_error_is_told_and_not_only_the_first_of_each_package() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let many = |package: &str| {
        let wrong = (1..=12).map(|at| format!("var V{at} int = \"\"\n"));
        format!("package {package}\n{}", wrong.collect::<String>())
    };
    let report = go_project(&[
        ("go.mod", "module example.com/m\n\ngo 1.21\n".to_owned()),
        ("imported/a.go", many("imported")),
        (
            "importer/a.go",
            "package importer\n\nimport \"example.com/m/imported\"\n\nvar A = imported.V1\n"
                .to_owned(),
        ),
        ("lone/a.go", many("lone")),
        (
            "other/a.go",
            "package other\n\nfunc A[P any]() {}\n\nfunc B() int {\n\tA()\n}\n\nvar C = gone\n"
                .to_owned(),
        ),
        ("tested/a.go", "package tested\n\nvar A int\n".to_owned()),
        (
            "tested/a_test.go",
            "package tested\n\nvar B string = A\n\nfunc c() { unused := 1 }\n".to_owned(),
        ),
        (
            "tested/b_test.go",
            "package tested_test\n\nvar D = gone\n\nvar E = lost\n".to_owned(),
        ),
    ])
    .lint(&[("RASP_GO", &go)]);
    let mut expected: Vec<String> = ["imported", "lone"]
        .iter()
        .flat_map(|package| (2..=13).map(move |line| format!("{package}/a.go:{line}")))
        .chain(
            [
                "other/a.go:6",
                "other/a.go:7",
                "other/a.go:9",
                "tested/a_test.go:3",
                "tested/a_test.go:5",
                "tested/b_test.go:3",
                "tested/b_test.go:5",
            ]
            .map(str::to_owned),
        )
        .map(|place| format!("{place} govet/compile"))
        .collect();
    expected.sort();
    assert_eq!(report.rules, expected);
    assert_eq!(report.findings, expected.len(), "none is told twice");
    assert_eq!(report.code, Some(1));
}

#[test]
fn a_test_file_that_does_not_parse_leaves_the_rest_of_its_package_vetted() {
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
            ("s/s.go", format!("package s\n\n{PRINTF}")),
            ("s/s_test.go", "package s\n\nfunc T( {\n".to_owned()),
        ])
        .lint(&[("RASP_GO", &go)]);
        for rule in ["s/s.go:6 govet/printf", "s/s_test.go:3 govet/compile"] {
            assert!(
                report.rules.contains(&rule.to_owned()),
                "{:?}",
                report.rules
            );
        }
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
    assert_eq!(
        report.skipped,
        [
            "needs it/a.go: left out of the Go build here",
            "needs it/below/a.go: left out of the Go build here",
            "part~1/a.go: left out of the Go build here",
            "syntax/b.go: in a package that does not compile",
            "tested/a_test.go: in a package that go could not load",
            "two/a.go: in a package that go could not load",
            "two/b.go: in a package that go could not load",
        ]
    );
    assert_eq!(report.failed.len(), 4, "{:?}", report.failed);
    for rule in ["whole/a.go:6 govet/printf", "syntax/a.go:3 govet/compile"] {
        assert!(
            report.rules.contains(&rule.to_owned()),
            "{:?}",
            report.rules
        );
    }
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
    let is_refused = |failure: &String| failure.contains("malformed import path");
    assert_eq!(report.failed.len(), 2, "{:?}", report.failed);
    assert!(report.failed.iter().all(is_refused), "{:?}", report.failed);
    assert_eq!(
        report.skipped,
        [
            "app/part~1/a.go: left out of the Go build here",
            "part~1/a.go: left out of the Go build here",
        ]
    );
    assert_eq!(report.code, Some(2));
}

#[test]
fn a_finding_in_a_folder_that_rasp_leaves_out_is_told_only_when_asked_for() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let source = format!("package dep\n\n{PRINTF}");
    let project = Project::new(&[
        ("go.mod", "module example.com/app\n\ngo 1.21\n"),
        ("a/a.go", &source),
        ("third_party/dep/dep.go", &source),
        (
            "third_party/bad/bad.go",
            "package bad\n\nvar B int = \"\"\n",
        ),
    ]);
    let env: [(&str, &Path); 1] = [("RASP_GO", &go)];
    let bad = "third_party/bad/bad.go:3 govet/compile";
    let report = project.lint(&env);
    assert_eq!(report.rules, ["a/a.go:6 govet/printf", bad]);
    let report = project.lint_paths(&["third_party/dep"], &env);
    let dep = "third_party/dep/dep.go:6 govet/printf";
    assert_eq!(report.rules, ["a/a.go:6 govet/printf", bad, dep]);
}

#[cfg(unix)]
#[test]
fn a_go_named_from_the_current_folder_runs_in_every_module() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let project = Project::new(&[
        ("below/go.mod", "module example.com/below\n\ngo 1.21\n"),
        ("below/a.go", &format!("package below\n\n{PRINTF}")),
    ]);
    std::fs::create_dir_all(project.root().join("tools")).unwrap();
    let script = format!("#!/bin/sh\nexec '{}' \"$@\"\n", go.display());
    let own = project.root().join("tools/go");
    std::fs::write(&own, script).unwrap();
    let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(&own, mode).unwrap();
    let report = project.lint(&[("RASP_GO", Path::new("tools/go"))]);
    assert_eq!(
        report.rules,
        ["below/a.go:6 govet/printf"],
        "{:?}",
        report.failed
    );
    assert_eq!(report.code, Some(1), "{}", report.stderr);
}

#[test]
fn a_module_without_packages_is_still_checked_for_tidiness() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let cache = empty();
    let env: [(&str, &Path); 2] = [("RASP_GO", &go), ("GOMODCACHE", cache.path())];
    let tidy = "module example.com/tools\n\ngo 1.21\n";
    let project = Project::new(&[("tools/go.mod", tidy)]);
    let report = project.lint(&env);
    assert!(report.rules.is_empty(), "{:?}", report.rules);
    assert_eq!(report.code, Some(0), "{}", report.stderr);
    let stale = "example.com/gone v1.0.0 h1:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=\n";
    std::fs::write(project.root().join("tools/go.sum"), stale).unwrap();
    let report = project.lint(&env);
    assert_eq!(report.rules, ["tools/go.mod:1 gomod/tidy"]);
    assert_eq!(report.code, Some(1), "{}", report.stderr);
}

#[cfg(unix)]
#[test]
fn a_go_whose_list_knows_no_fields_still_tells_which_files_are_built() {
    use std::os::unix::fs::PermissionsExt as _;

    let Some(real) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let tools = empty();
    let go = tools.path().join("go");
    let script = format!(
        r#"#!/bin/sh
for arg; do case "$arg" in -json=*)
  echo "invalid boolean value \"${{arg#-json=}}\" for -json: parse error" >&2
  exit 2;;
esac; done
exec '{}' "$@"
"#,
        real.display()
    );
    std::fs::write(&go, script).unwrap();
    std::fs::set_permissions(&go, std::fs::Permissions::from_mode(0o755)).unwrap();
    let project = Project::new(&[
        ("go.mod", "module example.com/app\n\ngo 1.21\n"),
        ("a.go", "package app\n"),
        ("a_plan9.go", "package app\n\nfunc F(x int) {\n\tx = x\n}\n"),
        ("b/b.go", "package b\n\nvar B int = \"\"\n"),
        ("c/c.go", "package c\n\nimport _ \"example.com/app/b\"\n"),
    ]);
    let report = project.lint(&[("RASP_GO", &go)]);
    assert_eq!(
        report.rules,
        ["a_plan9.go:4 govet/assign", "b/b.go:3 govet/compile"],
        "{}",
        report.stderr
    );
    assert_eq!(
        report.skipped,
        [
            "a_plan9.go: left out of the Go build here",
            "c/c.go: not reached, because a package it imports does not compile"
        ],
        "{}",
        report.stderr
    );
}

#[cfg(unix)]
#[test]
fn a_newer_go_that_was_downloaded_before_is_used() {
    use std::os::unix::fs::PermissionsExt as _;

    let tools = empty();
    let go = tools.path().join("go");
    let script = r#"#!/bin/sh
if [ "$GOTOOLCHAIN" = local ]; then
  echo 'go: go.mod requires go >= 1.99.1 (running go 1.24.13; GOTOOLCHAIN=local)' >&2
  exit 1
fi
case "$1" in
version) echo "go version $FOUND linux/amd64" ;;
vet) printf '{"example.com/app": {"printf": [{"posn": "%s/a.go:3:2", "message": "a call"}]}}\n' "$PWD" ;;
list) printf '{"Dir": "%s", "GoFiles": ["a.go"]}\n' "$PWD" ;;
esac
"#;
    std::fs::write(&go, script).unwrap();
    std::fs::set_permissions(&go, std::fs::Permissions::from_mode(0o755)).unwrap();
    let project = Project::new(&[
        ("go.mod", "module example.com/app\n\ngo 1.99.1\n"),
        ("a.go", "package app\n\nfunc f() {}\n"),
    ]);
    let lint = |found: &str| project.lint(&[("RASP_GO", &go), ("FOUND", Path::new(found))]);
    let report = lint("go1.99.1");
    assert_eq!(report.rules, ["a.go:3 govet/printf"], "{}", report.stderr);
    assert_eq!(report.code, Some(1), "{}", report.stderr);
    let report = lint("go1.24.13");
    assert_eq!(report.code, Some(2), "{}", report.stderr);
    assert!(
        report.stderr.contains("needs a newer Go than the one here"),
        "{}",
        report.stderr
    );
}

#[cfg(unix)]
#[test]
fn no_go_command_may_use_the_network() {
    use std::os::unix::fs::PermissionsExt as _;

    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let tools = empty();
    let (log, asked) = (tools.path().join("log"), tools.path().join("go"));
    let script = format!(
        "#!/bin/sh\necho \"$1 $GOPROXY $GONOPROXY $GONOSUMDB $GOTOOLCHAIN\" >> '{}'\nexec '{}' \"$@\"\n",
        log.display(),
        go.display(),
    );
    std::fs::write(&asked, script).unwrap();
    std::fs::set_permissions(&asked, std::fs::Permissions::from_mode(0o755)).unwrap();
    let project = Project::new(&[
        ("go.mod", "module example.com/app\n\ngo 1.999\n"),
        ("a.go", "package app\n"),
        ("old/go.mod", "module example.com/old\n\ngo 1.21\n"),
        ("old/a.go", "package old\n"),
        ("old/a_plan9.go", "package old\n"),
        ("loose/a.go", "package a\n"),
    ]);
    let report = project.lint(&[("RASP_GO", &asked), ("GOTOOLCHAIN", Path::new("auto"))]);
    assert_eq!(report.code, Some(2), "{:?}", report.failed);
    let log = std::fs::read_to_string(&log).unwrap();
    let calls: std::collections::BTreeSet<&str> = log.lines().collect();
    assert_eq!(
        calls,
        [
            "env off none * local",
            "list off none * local",
            "mod off none * local",
            "version off none * auto",
            "vet off none * local"
        ]
        .into()
    );
    assert_eq!(log.matches("env").count(), 1, "{log}");
}

#[test]
fn a_finding_in_the_source_of_generated_code_is_kept() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let code = "package app\n\nimport \"fmt\"\n\nfunc F() {\n//line gone.y:12\n\tfmt.Printf(\"%d\\n\", \"x\")\n}\n";
    let project = Project::new(&[
        ("go.mod", "module example.com/app\n\ngo 1.21\n"),
        ("a.go", code),
    ]);
    let report = project.lint(&[("RASP_GO", &go)]);
    assert_eq!(
        report.rules,
        ["gone.y:12 govet/printf"],
        "{:?}",
        report.failed
    );
    assert_eq!(report.code, Some(1), "{}", report.stderr);
}

#[test]
fn an_external_test_package_with_a_type_error_names_its_other_files() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let assign = "func x(x int, s []int) {\n\tx, s[0] = x, s[0]\n}\n";
    let project = go_project(&[
        ("go.mod", "module example.com/m\n\ngo 1.21\n".to_owned()),
        ("k/a.go", "package k\n\nfunc F() {}\n".to_owned()),
        (
            "k/a_test.go",
            "package k_test\n\nimport \"example.com/m/k\"\n\nvar _ = k.Gone\n".to_owned(),
        ),
        ("k/b_test.go", format!("package k_test\n\n{PRINTF}")),
        ("r/a.go", "package r\n".to_owned()),
        ("r/a_test.go", "package r\n\nvar _ = gone\n".to_owned()),
        ("r/b_test.go", format!("package r_test\n\n{assign}")),
        ("r/c_test.go", "package r_test\n".to_owned()),
    ]);
    let report = project.lint(&[("RASP_GO", &go)]);
    assert_eq!(
        report.rules,
        [
            "k/a_test.go:5 govet/compile",
            "r/a_test.go:3 govet/compile",
            "r/b_test.go:4 govet/assign",
        ]
    );
    assert_eq!(report.findings, 3);
    let why = "in a package that does not compile";
    assert_eq!(
        report.skipped,
        [format!("k/b_test.go: {why}"), format!("r/a.go: {why}")]
    );
}

#[test]
fn a_left_out_go_file_stays_named_when_its_comment_is_fixed() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let head = "//go:build ignore\n\npackage a\n";
    let project = Project::new(&[
        ("go.mod", "module example.com/app\n\ngo 1.21\n"),
        ("a.go", "package a\n"),
        ("b.go", &format!("{head}\n//go:build linux\n")),
        (
            "text.go",
            "//go:build ignore\n\npackage {{.Name}}\n\nfunc F() {}\n",
        ),
    ]);
    let env: [(&str, &Path); 2] = [
        ("RASP_GO", &go),
        ("GODEBUG", Path::new(HOWEVER_OLD_THE_FILES_ARE)),
    ];
    let named = ["b.go", "text.go"].map(|file| format!("{file}: left out of the Go build here"));
    let report = project.lint(&env);
    assert_eq!(report.rules, ["b.go:5 govet/buildtag"]);
    assert_eq!(report.skipped, named);
    std::fs::write(project.root().join("b.go"), head).unwrap();
    let report = project.lint(&env);
    assert!(report.rules.is_empty(), "{:?}", report.rules);
    assert_eq!(report.skipped, named);
    assert_eq!(report.code, Some(0), "{}", report.stderr);
}

#[test]
fn a_folder_or_file_whose_modules_are_there_gets_all_of_go_vet() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let cache = empty();
    let mut files = go_files();
    files[2].0 = "needs/a.go";
    files[3].0 = "needs/below/a.go";
    let project = go_project(&files);
    let env: [(&str, &Path); 2] = [("RASP_GO", &go), ("GOMODCACHE", cache.path())];
    for path in ["whole", "whole/a.go"] {
        let report = project.lint_paths(&[path], &env);
        let found = "whole/a.go:6 govet/printf".to_owned();
        assert!(report.rules.contains(&found), "{path}: {:?}", report.rules);
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        assert!(report.skipped.is_empty(), "{:?}", report.skipped);
        assert_eq!(report.code, Some(1), "{}", report.stderr);
    }
    let report = project.lint_paths(&["needs"], &env);
    for found in [
        "needs/a.go:4 govet/compile",
        "needs/a.go:7 govet/assign",
        "needs/below/a.go:7 govet/assign",
    ] {
        let is_told = report.rules.iter().any(|rule| rule == found);
        assert!(is_told, "{found}: {:?}", report.rules);
    }
    let left = "needs/below/a.go: in a package that go could not load".to_owned();
    assert!(report.skipped.contains(&left), "{:?}", report.skipped);
    assert_eq!(report.code, Some(1));
}

#[test]
fn an_error_above_the_root_only_counts_for_what_needs_it() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let project = Project::new(&[
        ("go.mod", "module example.com/up\n\ngo 1.21\n"),
        ("sib/a.go", "package sib\n\nvar A = gone\n"),
        ("sub/a/a.go", &format!("package a\n\n{PRINTF}")),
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
    assert_eq!(report.rules, ["a/a.go:6 govet/printf"]);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    assert_eq!(report.code, Some(1), "{}", report.stderr);
    let importer = "package a\n\nimport _ \"example.com/up/sib\"\n";
    std::fs::write(sub.join("a/b.go"), importer).unwrap();
    let report = Project::lint_in(&sub, &["."], &env);
    assert!(
        report.failed[0].contains("undefined: gone"),
        "{:?}",
        report.failed
    );
    let why = "not reached, because a package it imports does not compile";
    assert_eq!(
        report.skipped,
        ["a/a.go", "a/b.go"].map(|file| format!("{file}: {why}"))
    );
    assert_eq!(report.code, Some(2));
    let report = Project::lint_in(&sub, &["../sib"], &env);
    assert_ne!(report.code, Some(0), "{}", report.stderr);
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
    let report = project.lint(&[("RASP_GO", &go), ("CGO_ENABLED", Path::new("1"))]);
    let why = "waiting for a C library or compiler";
    assert_eq!(
        report.skipped,
        ["b/a.go", "use/a.go"].map(|file| format!("{file}: {why}"))
    );
    let invented = |rule: &String| rule.starts_with("x.c:") || rule.starts_with("tools/");
    assert!(!report.rules.iter().any(invented), "{:?}", report.rules);
    let is_told = |line: &str| {
        line.contains("every package of go.mod: x.c:1:10: fatal error: ")
            && line.contains("no_such_file.h")
    };
    assert!(report.stderr.lines().any(is_told), "{}", report.stderr);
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
    assert_eq!(report.rules, ["cache/dep@v1.0.0/a.go:3 govet/compile"]);
    assert_eq!(
        report.skipped,
        ["use/a.go: not reached, because a package it imports does not compile"]
    );
    assert_eq!(report.code, Some(1));
}

#[test]
fn a_syntax_error_is_told_unless_the_file_can_never_be_built() {
    let broken = "package a\n\nfunc f() {\n\tx :=\n}\n";
    for (constraint, is_told) in [
        ("//go:build !ignore", true),
        ("//go:build linux || ignore", true),
        ("//go:build !(ignore && linux)", true),
        ("// +build !ignore", true),
        ("//go:build ignore", false),
        ("//go:build linux && (ignore && !cgo)", false),
        ("//go:build !(!ignore || linux)", false),
        ("// +build ignore,linux", false),
    ] {
        let project = Project::new(&[("a.go", &format!("{constraint}\n\n{broken}"))]);
        let report = project.lint(&[]);
        let wanted = usize::from(is_told);
        assert_eq!(report.findings, wanted, "{constraint}: {}", report.stderr);
        assert_eq!(report.code, Some(i32::from(is_told)), "{constraint}");
    }
}

#[test]
fn a_file_that_go_cannot_read_gets_the_same_error_with_and_without_go() {
    let go = official("RASP_PARITY_GO", "go");
    let cases: [(&[u8], &str); 6] = [
        (
            b"package main\n\nimport \"fmt\n\nfunc main() {}\n",
            "a.go:3:8: error [govet/compile] string literal not terminated",
        ),
        (
            b"func main() {}\n",
            "a.go:1:1: error [govet/compile] expected 'package', found 'func'",
        ),
        (
            b"",
            "a.go:1:1: error [govet/compile] expected 'package', found 'EOF'",
        ),
        (
            b"package main\n\n// \xff\nfunc main() {}\n",
            "a.go:3:4: error [govet/compile] illegal UTF-8 encoding",
        ),
        (
            b"package main\n\n// \xff\nfunc {\n",
            "a.go:3:4: error [govet/compile] illegal UTF-8 encoding",
        ),
        (
            b"package main\n\nfunc {\n}\n\n// \xff\n",
            "a.go:3:6: error [govet/compile] expected 'IDENT', found '{'",
        ),
    ];
    let bare = empty();
    for (text, message) in cases {
        let project = Project::new(&[("go.mod", "module example.com/app\n\ngo 1.21\n")]);
        std::fs::write(project.root().join("a.go"), text).unwrap();
        let without: (&str, &Path, i32) = ("PATH", bare.path(), 2);
        let with = go.as_ref().map(|go| ("RASP_GO", &**go, 1));
        for (name, value, code) in std::iter::once(without).chain(with) {
            let args = ["--output-format", "concise"];
            let output = Project::command(&project.root(), &args, &[(name, value)]);
            let text = String::from_utf8_lossy(&output.stdout);
            let line = text.lines().next().unwrap_or_default();
            let first = line.split(" (and ").next();
            assert_eq!(first, Some(message), "{name}: {text}");
            assert_eq!(text.matches("govet/compile").count(), 1, "{name}: {text}");
            assert_eq!(output.status.code(), Some(code), "{name}: {text}");
        }
    }
}

#[test]
fn a_file_outside_every_module_that_is_not_utf_8_is_an_error_unless_it_is_never_built() {
    let project = Project::new(&[("a/b.go", "package a\n")]);
    for (name, text) in [
        ("a/a.go", &b"package a\n\n// \xff\n"[..]),
        (
            "a/gen.go",
            b"//go:build ignore\n\npackage main\n\n// \xff\n",
        ),
    ] {
        std::fs::write(project.root().join(name), text).unwrap();
    }
    let report = project.lint(&[]);
    assert_eq!(report.rules, ["a/a.go:3 govet/compile"]);
    assert_eq!(report.code, Some(1), "{}", report.stderr);
    let report = project.lint_paths(&["a/b.go"], &[]);
    assert!(report.rules.is_empty(), "{:?}", report.rules);
    assert_eq!(report.code, Some(0), "{}", report.stderr);
}

#[test]
fn a_package_that_only_the_build_tags_make_whole_is_no_error() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let cache = empty();
    let project = Project::new(&[
        ("go.mod", "module example.com/cart\n\ngo 1.22\n"),
        (
            "gone/a.go",
            "package gone\n\nimport _ \"example.com/price\"\n",
        ),
        ("cart/a.go", "//go:build special\n\npackage special\n"),
        ("cart/b.go", "//go:build !special\n\npackage custom\n"),
        ("cart/c.go", "package special\n"),
    ]);
    let report = project.lint(&[
        ("RASP_GO", &go),
        ("GOMODCACHE", cache.path()),
        ("GOFLAGS", Path::new("-tags=special")),
    ]);
    assert_eq!(report.rules, ["gone/a.go:3 govet/compile"]);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.skipped, ["cart/b.go: left out of the Go build here"]);
}

#[test]
fn a_go_module_that_is_not_downloaded_only_skips_its_files_in_every_format() {
    let Some(go) = official("RASP_PARITY_GO", "go") else {
        return;
    };
    let cache = empty();
    let hash = "47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU=";
    let project = Project::new(&[
        (
            "go.mod",
            "module example.com/cart\n\ngo 1.22\n\nrequire example.com/price v1.0.0\n",
        ),
        (
            "go.sum",
            &format!(
                "example.com/price v1.0.0 h1:{hash}\nexample.com/price v1.0.0/go.mod h1:{hash}\n"
            ),
        ),
        (
            "main.go",
            "package main\n\nimport \"example.com/price\"\n\nfunc main() {\n\tprice.Show()\n}\n",
        ),
    ]);
    let env: [(&str, &Path); 2] = [("RASP_GO", &go), ("GOMODCACHE", cache.path())];
    let report = project.lint(&env);
    assert_eq!(report.skipped, ["main.go: waiting for `go mod download`"]);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    for (format, wanted) in [
        ("full", "Skipped 1 file: 1 waiting for `go mod download`"),
        (
            "concise",
            "1 file skipped (1 waiting for `go mod download`)",
        ),
        ("sarif", "\"executionSuccessful\": true"),
        ("github", "waiting for `go mod download`"),
    ] {
        for paths in [&[][..], &["main.go"]] {
            let args = [&["--output-format", format], paths].concat();
            let output = Project::command(&project.root(), &args, &env);
            let text = String::from_utf8_lossy(&output.stdout);
            let said = String::from_utf8_lossy(&output.stderr);
            assert!(text.contains(wanted), "{format}: {text}{said}");
            assert!(
                said.contains("run `go mod download` first or pass --online"),
                "{format}: {said}"
            );
            assert_eq!(output.status.code(), Some(0), "{format}: {text}{said}");
        }
    }
}
