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
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        _ = command
            .args(["lint", "--output-format", "json", "."])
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
        rules.sort();
        rules.dedup();
        Report {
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
        failure.ends_with("; only checked without types: needs it/..., tested (tests)"),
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
            && report.failed[0].ends_with("; only checked without types: ./..."),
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
                "rubocop could not lint .rubocop.yml: rubocop-graphql did not load, so neither its cops nor Lint/CopDirectiveSyntax, Lint/RedundantCopDisableDirective, Lint/RedundantCopEnableDirective ran; run `gem install rubocop-graphql`"
            ]
        );
        assert_eq!(report.code, Some(1));
    }
    let report = ruby(&config).unwrap();
    assert!(
        report.failed[0].ends_with("ran; list rubocop-graphql under `plugins` in .rubocop.yml"),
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
                "rubocop could not lint .rubocop.yml: rubocop-no-such-style did not load, so only the syntax of Ruby files was checked; run `gem install rubocop-no-such-style`"
            ]
        );
    }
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
            "rubocop-graphql did not load, so neither its cops nor Lint/CopDirectiveSyntax, Lint/RedundantCopDisableDirective, Lint/RedundantCopEnableDirective ran; run `gem install rubocop-graphql`",
        ),
        (
            "plugins: rubocop-no-such-style\n",
            "rubocop-no-such-style did not load, so only the syntax of Ruby files was checked; run `gem install rubocop-no-such-style`",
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
