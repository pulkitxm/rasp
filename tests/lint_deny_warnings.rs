#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

fn git(root: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .current_dir(root)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

fn project() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    git(&root, &["init", "-q"]);
    (dir, root)
}

fn lint(root: &Path, args: &[&str]) -> (String, Option<i32>) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .arg("lint")
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS");
    let output = command.output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (text, output.status.code())
}

#[test]
fn a_warning_from_a_linter_fails_only_with_deny_warnings() {
    let (_dir, root) = project();
    std::fs::write(
        root.join("Dockerfile"),
        "FROM alpine:3.20\nLABEL Name=app\n",
    )
    .unwrap();

    let (text, code) = lint(&root, &["Dockerfile"]);
    assert!(text.contains("hadolint/DL3048"), "{text}");
    assert!(text.contains("0 errors and 1 warning"), "{text}");
    assert_eq!(code, Some(0), "a warning alone passes\n{text}");

    let (text, code) = lint(&root, &["--deny-warnings", "Dockerfile"]);
    assert!(text.contains("hadolint/DL3048"), "{text}");
    assert_eq!(code, Some(1), "--deny-warnings fails on it\n{text}");

    let (text, code) = lint(&root, &["--deny-warnings", "--exit-zero", "Dockerfile"]);
    assert_eq!(code, Some(0), "--exit-zero still wins\n{text}");
}

#[test]
fn deny_warnings_still_runs_ruff_beside_oxlint() {
    let (_dir, root) = project();
    std::fs::write(root.join("app.py"), "import os\n").unwrap();
    std::fs::write(root.join("index.js"), "const unused = 1;\n").unwrap();

    let (text, code) = lint(&root, &["--deny-warnings", "."]);
    assert!(text.contains("F401"), "ruff ran: {text}");
    assert!(text.contains("no-unused-vars"), "oxlint ran: {text}");
    assert_eq!(code, Some(1), "{text}");
}

#[test]
fn deny_warnings_alone_fails_on_an_oxlint_warning_in_a_python_project() {
    let (_dir, root) = project();
    std::fs::write(root.join("app.py"), "print(1)\n").unwrap();
    std::fs::write(root.join("index.js"), "const unused = 1;\n").unwrap();

    let (text, code) = lint(&root, &["."]);
    assert_eq!(code, Some(0), "a warning alone passes\n{text}");

    let (text, code) = lint(&root, &["--deny-warnings", "."]);
    assert!(text.contains("no-unused-vars"), "{text}");
    assert_eq!(code, Some(1), "{text}");
}

#[test]
fn deny_warnings_keeps_ruff_for_staged_files() {
    let (_dir, root) = project();
    std::fs::write(root.join("README.md"), "# demo\n").unwrap();
    git(&root, &["add", "README.md"]);
    git(&root, &["commit", "-q", "-m", "init"]);
    std::fs::write(root.join("app.py"), "import os\n").unwrap();
    git(&root, &["add", "app.py"]);

    let (text, code) = lint(&root, &["--staged", "--deny-warnings"]);
    assert!(text.contains("F401"), "ruff ran on the staged file: {text}");
    assert_eq!(code, Some(1), "{text}");
}

fn style_shellcheck(root: &Path) -> PathBuf {
    let path = root.join("shellcheck-style");
    std::fs::write(
        &path,
        "#!/bin/sh\necho '{\"comments\":[{\"file\":\"run.sh\",\"line\":2,\"endLine\":2,\"column\":6,\"endColumn\":10,\"level\":\"style\",\"code\":2086,\"message\":\"Double quote to prevent globbing and word splitting.\",\"fix\":null}]}'\nexit 1\n",
    )
    .unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn lint_with_shellcheck(root: &Path, args: &[&str], shellcheck: &Path) -> (String, Option<i32>) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("lint")
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env("RASP_SHELLCHECK", shellcheck)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (text, output.status.code())
}

#[test]
fn one_run_over_several_linters_prints_one_report_and_one_summary() {
    let (_dir, root) = project();
    std::fs::write(root.join("run.sh"), "#!/bin/sh\necho $1\n").unwrap();
    std::fs::write(root.join("app.py"), "import json\n").unwrap();
    let shellcheck = style_shellcheck(&root);

    for args in [
        &["--deny-warnings"][..],
        &["--deny-warnings", "."],
        &["--deny-warnings", "run.sh", "app.py"],
    ] {
        let (text, code) = lint_with_shellcheck(&root, args, &shellcheck);
        assert!(text.contains("shellcheck/SC2086"), "{args:?}\n{text}");
        assert!(text.contains("ruff/F401"), "{args:?}\n{text}");
        assert!(
            !text.contains("Found 1 error"),
            "no raw ruff report: {args:?}\n{text}"
        );
        assert_eq!(
            text.matches("1 error and 1 warning").count(),
            1,
            "one summary counting both linters: {args:?}\n{text}"
        );
        assert_eq!(
            text.lines()
                .filter(|line| line.starts_with("Linted "))
                .count(),
            1,
            "one timing line, the footer: {args:?}\n{text}"
        );
        assert!(
            !text.contains("Checked "),
            "no second timing line: {args:?}\n{text}"
        );
        assert!(
            !text.contains("All checks passed"),
            "no raw ruff summary: {args:?}\n{text}"
        );
        assert_eq!(code, Some(1), "{args:?}\n{text}");
    }
}

#[test]
fn an_explicit_path_in_a_project_with_several_linters_keeps_rasp_output() {
    let (_dir, root) = project();
    std::fs::write(root.join("run.sh"), "#!/bin/sh\necho $1\n").unwrap();
    std::fs::write(root.join("app.py"), "import json\n").unwrap();
    let shellcheck = style_shellcheck(&root);

    let (text, code) = lint_with_shellcheck(&root, &["app.py"], &shellcheck);
    assert!(text.contains("ruff/F401"), "{text}");
    assert!(!text.contains("Found 1 error"), "{text}");
    assert!(text.contains("1 error"), "{text}");
    assert_eq!(code, Some(1), "{text}");
}

const DENIED: &str = "[lint]\ndeny_warnings = true\n";

#[test]
fn rasp_toml_can_deny_the_warnings_of_every_linter() {
    for (file, text, rule) in [
        ("Dockerfile", "FROM alpine:3.20\nLABEL Name=app\n", "DL3048"),
        ("index.js", "const unused = 1;\n", "no-unused-vars"),
    ] {
        let (_dir, root) = project();
        std::fs::write(root.join(file), text).unwrap();
        let (text, code) = lint(&root, &[]);
        assert!(text.contains(rule), "{text}");
        assert_eq!(code, Some(0), "a warning alone passes\n{text}");

        std::fs::write(root.join("rasp.toml"), DENIED).unwrap();
        for args in [&[][..], &["."], &[file], &["--deny-warnings"]] {
            let (text, code) = lint(&root, args);
            assert!(text.contains(rule), "{args:?}\n{text}");
            assert_eq!(code, Some(1), "{args:?}\n{text}");
        }
        let (text, code) = lint(&root, &["--exit-zero"]);
        assert_eq!(code, Some(0), "--exit-zero still wins\n{text}");
    }
}

#[test]
fn a_denied_warning_of_every_linter_is_a_failure_in_junit() {
    let dockerfile = ("Dockerfile", "FROM alpine:3.20\nLABEL Name=app\n");
    let script = ("index.js", "const unused = 1;\n");
    let junit = ["--output-format", "junit"];
    for files in [&[dockerfile][..], &[script], &[dockerfile, script]] {
        let (_dir, root) = project();
        for (file, text) in files {
            std::fs::write(root.join(file), text).unwrap();
        }
        let count = files.len();
        let (text, code) = lint(&root, &junit);
        assert_eq!(code, Some(0), "{files:?}\n{text}");
        assert!(text.contains("failures=\"0\""), "{files:?}\n{text}");
        let fails = |args: &[&str], said: &dyn Fn(String) -> String| {
            let (text, code) = lint(&root, &[args, &junit].concat());
            let text = said(text);
            assert_eq!(code, Some(1), "{files:?} {args:?}\n{text}");
            let failures = format!("failures=\"{count}\" errors=\"0\"");
            assert!(text.contains(&failures), "{files:?} {args:?}\n{text}");
            let marked = text.matches("<failure message=\"1 warning in ").count();
            assert_eq!(marked, count, "{files:?} {args:?}\n{text}");
        };
        let report = |_| std::fs::read_to_string(root.join("report.xml")).unwrap();
        fails(&["--deny-warnings"], &|text| text);
        fails(&["--deny-warnings", "-o", "report.xml"], &report);
        std::fs::write(root.join("rasp.toml"), DENIED).unwrap();
        fails(&[], &|text| text);
        fails(&["-o", "report.xml"], &report);
    }
}

#[test]
fn a_package_that_denies_warnings_does_so_from_every_folder() {
    let (_dir, root) = project();
    std::fs::create_dir_all(root.join("web")).unwrap();
    std::fs::write(root.join("rasp.toml"), "").unwrap();
    std::fs::write(root.join("web/rasp.toml"), DENIED).unwrap();
    std::fs::write(root.join("index.js"), "const one = 1;\nconst two = 2;\n").unwrap();
    let (text, code) = lint(&root, &[]);
    assert_eq!(code, Some(0), "only the package denies them\n{text}");

    std::fs::write(root.join("web/index.js"), "const unused = 1;\n").unwrap();
    for args in [&[][..], &["web"], &["-o", "report.json"]] {
        let (text, code) = lint(&root, args);
        assert_eq!(code, Some(1), "{args:?}\n{text}");
    }
    let (text, code) = lint(&root.join("web"), &[]);
    assert_eq!(code, Some(1), "{text}");
    let (text, code) = lint(&root, &["--exit-zero"]);
    assert_eq!(code, Some(0), "{text}");
}

#[test]
fn a_package_denies_the_warnings_of_each_linter_alone_and_in_quiet() {
    for (file, text) in [
        ("web/Dockerfile", "FROM alpine:3.20\nLABEL Name=app\n"),
        ("web/index.js", "const unused = 1;\n"),
    ] {
        let (_dir, root) = project();
        std::fs::create_dir_all(root.join("web")).unwrap();
        std::fs::write(root.join("rasp.toml"), "").unwrap();
        std::fs::write(root.join(file), text).unwrap();
        for args in [&[][..], &["--quiet"]] {
            let (text, code) = lint(&root, args);
            assert_eq!(code, Some(0), "{file} {args:?}\n{text}");
        }
        std::fs::write(root.join("web/rasp.toml"), DENIED).unwrap();
        for args in [&[][..], &["--quiet"]] {
            let (text, code) = lint(&root, args);
            assert_eq!(code, Some(1), "{file} {args:?}\n{text}");
        }
    }
}

#[test]
fn a_package_denies_its_warnings_in_every_output_format() {
    let (_dir, root) = project();
    for (file, text) in [
        ("rasp.toml", ""),
        ("web/rasp.toml", DENIED),
        ("web/index.js", "const unused = 1;\n"),
        ("other/index.js", "const unused = 1;\n"),
    ] {
        std::fs::create_dir_all(root.join(file).parent().unwrap()).unwrap();
        std::fs::write(root.join(file), text).unwrap();
    }
    for format in [
        "agent",
        "checkstyle",
        "default",
        "github",
        "gitlab",
        "json",
        "junit",
        "sarif",
        "stylish",
        "unix",
    ] {
        for (args, expected) in [
            (&["--format", format][..], 1),
            (&["--format", format, "web"], 1),
            (&["--format", format, "other"], 0),
            (&["--format", format, "--exit-zero"], 0),
        ] {
            let (text, code) = lint(&root, args);
            assert_eq!(code, Some(expected), "{args:?}\n{text}");
        }
    }
    let (text, _) = lint(&root, &["--format", "stylish"]);
    assert_eq!(text.matches("other/index.js").count(), 1, "{text}");
}

#[test]
fn the_lint_step_of_a_pipeline_follows_the_rasp_toml_of_a_package() {
    for (file, text) in [
        ("web/Dockerfile", "FROM alpine:3.20\nLABEL Name=app\n"),
        ("web/index.js", "const unused = 1;\n"),
    ] {
        let (_dir, root) = project();
        std::fs::create_dir_all(root.join("web")).unwrap();
        let pipeline = "[pipelines.ci]\ntasks = [\"lint\"]\n\n[tasks.lint]\nstep = \"lint\"\n";
        std::fs::write(root.join("rasp.toml"), pipeline).unwrap();
        std::fs::write(root.join("web/rasp.toml"), DENIED).unwrap();
        std::fs::write(root.join(file), text).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["ci", "--no-cache"])
            .current_dir(&root)
            .env("NO_COLOR", "1")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&[output.stdout, output.stderr].concat()).into_owned();
        assert_eq!(output.status.code(), Some(1), "{file}\n{text}");
    }
}

#[test]
fn the_table_of_one_linter_denies_only_its_own_warnings() {
    let (_dir, root) = project();
    std::fs::write(
        root.join("rasp.toml"),
        "[lint.javascript]\ndeny_warnings = true\n",
    )
    .unwrap();
    std::fs::write(
        root.join("Dockerfile"),
        "FROM alpine:3.20\nLABEL Name=app\n",
    )
    .unwrap();
    let (text, code) = lint(&root, &[]);
    assert!(text.contains("DL3048"), "{text}");
    assert_eq!(code, Some(0), "{text}");
    std::fs::write(root.join("index.js"), "const unused = 1;\n").unwrap();
    let (text, code) = lint(&root, &[]);
    assert!(text.contains("no-unused-vars"), "{text}");
    assert_eq!(code, Some(1), "{text}");
}

#[test]
fn the_lint_step_of_a_pipeline_follows_rasp_toml() {
    let (_dir, root) = project();
    let pipeline = "[pipelines.ci]\ntasks = [\"lint\"]\n\n[tasks.lint]\nstep = \"lint\"\n";
    std::fs::write(root.join("index.js"), "const unused = 1;\n").unwrap();
    let ci = |config: &str| {
        std::fs::write(root.join("rasp.toml"), config).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["ci", "--no-cache"])
            .current_dir(&root)
            .env("NO_COLOR", "1")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let text = [output.stdout, output.stderr].concat();
        (
            String::from_utf8_lossy(&text).into_owned(),
            output.status.code(),
        )
    };
    let (text, code) = ci(pipeline);
    assert_eq!(code, Some(0), "{text}");
    let (text, code) = ci(&format!("{DENIED}\n{pipeline}"));
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("no-unused-vars"), "{text}");
}
