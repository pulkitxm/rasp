#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

const UNKNOWN_LABEL: &str =
    "on: push\njobs:\n  a:\n    runs-on: no-such-label\n    steps:\n      - run: make\n";

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for (rel, text) in [&[(".git/HEAD", "ref: refs/heads/main\n")], files].concat() {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    (dir, root)
}

fn shellcheck(root: &Path, body: &str) -> PathBuf {
    let dir = root.join(".git/tools");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("shellcheck");
    std::fs::write(&path, format!("#!/bin/sh\n{body}")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn lint(root: &Path, env: &[(&str, &str)]) -> (String, String) {
    let quiet = shellcheck(root, "echo '[]'\n");
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(["lint", "."])
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_SHELLCHECK", quiet)
        .env_remove("GITHUB_ACTIONS")
        .envs(env.iter().copied());
    let Output { stdout, stderr, .. } = command.output().unwrap();
    (
        String::from_utf8_lossy(&stdout).into_owned(),
        String::from_utf8_lossy(&stderr).into_owned(),
    )
}

#[test]
fn a_file_that_cannot_be_read_does_not_hide_the_others() {
    let (_dir, root) = project(&[
        (".github/workflows/bad.yml", "on: push\n"),
        (".github/workflows/good.yml", UNKNOWN_LABEL),
        ("a/Dockerfile", "FROM alpine\n"),
        ("b/Dockerfile", "FROM debian\n"),
    ]);
    for file in [".github/workflows/bad.yml", "a/Dockerfile"] {
        std::fs::set_permissions(root.join(file), std::fs::Permissions::from_mode(0o000)).unwrap();
    }
    if std::fs::read(root.join("a/Dockerfile")).is_ok() {
        for file in [".github/workflows/bad.yml", "a/Dockerfile"] {
            std::fs::remove_file(root.join(file)).unwrap();
            std::os::unix::fs::symlink("/proc/self/mem", root.join(file)).unwrap();
        }
    }
    let (stdout, stderr) = lint(&root, &[]);
    assert!(stdout.contains("no-such-label"), "{stdout}{stderr}");
    assert!(stdout.contains("DL3006"), "{stdout}{stderr}");
}

#[test]
fn a_broken_actionlint_config_is_named_with_its_workflow() {
    let (_dir, root) = project(&[
        (".github/actionlint.yaml", "paths: [\n"),
        (".github/workflows/a.yml", UNKNOWN_LABEL),
    ]);
    let (stdout, stderr) = lint(&root, &[]);
    assert!(
        stderr.contains(
            "actionlint could not lint .github/workflows/a.yml: could not parse config file"
        ),
        "{stdout}{stderr}"
    );
}

#[test]
fn a_workflow_that_expands_without_end_is_reported_next_to_the_others() {
    use std::fmt::Write as _;
    let mut bomb = String::from("a0: &a0 [x, x]\n");
    for level in 1..60 {
        writeln!(bomb, "a{level}: &a{level} [*a{0}, *a{0}]", level - 1).unwrap();
    }
    bomb.push_str("on: push\njobs:\n  a:\n    strategy: {matrix: {v: [*a59]}}\n    runs-on: ubuntu-latest\n    steps: [{run: make}]\n");
    let (_dir, root) = project(&[
        (".github/workflows/bomb.yml", &bomb),
        (".github/workflows/good.yml", UNKNOWN_LABEL),
    ]);
    let (stdout, stderr) = lint(&root, &[]);
    assert!(stdout.contains("no-such-label"), "{stdout}{stderr}");
    assert!(
        stdout.contains("too large to check completely"),
        "{stdout}{stderr}"
    );
}

#[test]
fn variables_of_replaced_tools_are_named_once() {
    let (_dir, root) = project(&[
        (".github/workflows/a.yml", UNKNOWN_LABEL),
        (".github/workflows/b.yml", UNKNOWN_LABEL),
        ("Dockerfile", "FROM alpine:3.20\n"),
    ]);
    let env = [("RASP_ACTIONLINT", "/bin/al"), ("RASP_HADOLINT", "/bin/hl")];
    let (_, stderr) = lint(&root, &env);
    for name in ["RASP_ACTIONLINT", "RASP_HADOLINT"] {
        assert_eq!(
            stderr.matches(&format!("{name} has no effect")).count(),
            1,
            "{stderr}"
        );
    }
    let (_, stderr) = lint(&root, &[]);
    assert!(!stderr.contains("has no effect"), "{stderr}");
}

#[test]
fn a_script_that_hangs_shellcheck_is_named_and_costs_a_few_limits() {
    use std::fmt::Write as _;
    let mut workflow =
        String::from("on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n");
    for step in 0..60 {
        let command = if step == 40 { "HANG" } else { "make" };
        writeln!(workflow, "      - run: {command} {step}").unwrap();
    }
    let (_dir, root) = project(&[
        ("rasp.toml", "[limits]\ntimeout = 1\n"),
        (".github/workflows/a.yml", &workflow),
    ]);
    let hangs = shellcheck(
        &root,
        "for file in \"$@\"; do\n  case \"$file\" in /*) grep -q HANG \"$file\" && sleep 100 ;; esac\ndone\necho '[]'\n",
    );
    let started = Instant::now();
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    let output = command
        .args(["lint", "."])
        .current_dir(&root)
        .env("RASP_SHELLCHECK", hangs)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let taken = started.elapsed();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(taken < Duration::from_secs(20), "took {taken:?}");
    assert!(
        stderr.contains("shellcheck could not lint .github/workflows/a.yml: shellcheck timed out after 1s on the script at line 46"),
        "{stderr}"
    );
}

#[cfg(feature = "python")]
#[test]
fn python_steps_are_checked_by_the_builtin_rules() {
    let step = |shell: &str, body: &str| {
        format!("      - shell: {shell}\n        run: |\n          {body}\n")
    };
    let workflow = [
        "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n",
        &step("python", "import os"),
        &step("python {0}", "print(hello)"),
        &step("python", "print("),
        &step("python", "print(${{ github.run_id }})"),
        &step(
            "python",
            "import json; print(json.loads('${{ toJSON(github) }}'))",
        ),
        &step("bash", "import os"),
    ]
    .concat();
    let (_dir, root) = project(&[(".github/workflows/a.yml", &workflow)]);
    let (stdout, stderr) = lint(&root, &[]);
    let found: Vec<&str> = ["F401:1:8", "F821:1:7", "invalid-syntax:"]
        .into_iter()
        .filter(|code| stdout.contains(code))
        .collect();
    assert_eq!(found.len(), 3, "{stdout}{stderr}");
    assert_eq!(
        stdout.matches("this Python script has a problem").count(),
        3,
        "{stdout}{stderr}"
    );
}

#[test]
fn a_nested_project_with_a_changed_config_is_checked_again() {
    let nested = "sub/.github/workflows/a.yml";
    let (_dir, root) = project(&[(nested, UNKNOWN_LABEL), ("sub/.git/HEAD", "")]);
    let cache = root.join(".git/cache");
    let env = [("RASP_CACHE_DIR", cache.to_str().unwrap())];
    let (stdout, stderr) = lint(&root, &env);
    assert!(stdout.contains("no-such-label"), "{stdout}{stderr}");
    std::fs::write(
        root.join("sub/.github/actionlint.yaml"),
        "self-hosted-runner: {labels: [no-such-label]}\n",
    )
    .unwrap();
    let (stdout, stderr) = lint(&root, &env);
    assert!(!stdout.contains("no-such-label"), "{stdout}{stderr}");
}

#[test]
fn a_local_action_without_its_script_is_checked_again() {
    let workflow =
        "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: ./act\n";
    let action = "name: a\ndescription: b\nruns:\n  using: node20\n  main: dist/index.js\n";
    let (_dir, root) = project(&[
        (".github/workflows/a.yml", workflow),
        ("act/action.yml", action),
        ("act/dist/index.js", "\n"),
    ]);
    let cache = root.join(".git/cache");
    let env = [("RASP_CACHE_DIR", cache.to_str().unwrap())];
    let (stdout, stderr) = lint(&root, &env);
    assert!(!stdout.contains("does not exist"), "{stdout}{stderr}");
    std::fs::remove_file(root.join("act/dist/index.js")).unwrap();
    let (stdout, stderr) = lint(&root, &env);
    assert!(
        stdout.contains("file \"dist/index.js\" does not exist"),
        "{stdout}{stderr}"
    );
}

#[test]
fn a_script_with_a_changed_sourced_file_is_checked_again() {
    let (_dir, root) = project(&[
        (
            ".github/workflows/a.yml",
            "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: . lib/a.sh\n",
        ),
        ("lib/a.sh", ". lib/b.sh\n"),
        ("lib/b.sh", "good\n"),
    ]);
    let checker = shellcheck(
        &root,
        r#"for file; do :; done
if grep -q bad lib/b.sh; then
  echo "[{\"file\":\"$file\",\"line\":1,\"column\":1,\"level\":\"error\",\"code\":1000,\"message\":\"bad\"}]"
else
  echo "[]"
fi
"#,
    );
    let checker = {
        let own = root.join(".git/tools/follows");
        std::fs::rename(checker, &own).unwrap();
        own
    };
    let cache = root.join(".git/cache");
    let env = [
        ("RASP_CACHE_DIR", cache.to_str().unwrap()),
        ("RASP_SHELLCHECK", checker.to_str().unwrap()),
    ];
    let (stdout, stderr) = lint(&root, &env);
    assert!(!stdout.contains("SC1000"), "{stdout}{stderr}");
    std::fs::write(root.join("lib/b.sh"), "bad\n").unwrap();
    let (stdout, stderr) = lint(&root, &env);
    assert!(stdout.contains("SC1000"), "{stdout}{stderr}");
}

#[test]
fn a_changed_reusable_workflow_is_seen_by_its_callers() {
    let caller =
        "on: push\njobs:\n  a:\n    uses: ./.github/workflows/b.yml\n    with:\n      name: x\n";
    let called = "on:\n  workflow_call:\n    inputs:\n      name: {type: string}\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: make\n";
    let (_dir, root) = project(&[
        (".github/workflows/a.yml", caller),
        (".github/workflows/b.yml", called),
    ]);
    let cache = root.join(".git/cache");
    let env = [("RASP_CACHE_DIR", cache.to_str().unwrap())];
    let (stdout, stderr) = lint(&root, &env);
    assert!(!stdout.contains("not defined"), "{stdout}{stderr}");
    std::fs::write(
        root.join(".github/workflows/b.yml"),
        called.replace("name:", "other:"),
    )
    .unwrap();
    let (stdout, stderr) = lint(&root, &env);
    assert!(
        stdout.contains("a.yml") && stdout.contains("not defined"),
        "{stdout}{stderr}"
    );
}
