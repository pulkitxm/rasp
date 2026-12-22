use std::fmt::Write as _;
use std::process::Command;
use std::time::{Duration, Instant};

#[test]
fn a_very_long_script_does_not_stop_actionlint() {
    let project = tempfile::tempdir().unwrap();
    let workflows = project.path().join(".github/workflows");
    std::fs::create_dir_all(&workflows).unwrap();
    let mut long = String::from(
        "on: push\njobs:\n  a:\n    runs-on: ubuntu-oldest\n    steps:\n      - run: |\n",
    );
    for _ in 0..1100 {
        writeln!(long, "          echo {}", "a".repeat(60)).unwrap();
    }
    std::fs::write(workflows.join("long.yml"), long).unwrap();
    std::fs::write(
        workflows.join("short.yml"),
        "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo $A\n",
    )
    .unwrap();
    std::fs::write(project.path().join("rasp.toml"), "[limits]\ntimeout = 60\n").unwrap();
    let started = Instant::now();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json"])
        .current_dir(project.path())
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    assert!(started.elapsed() < Duration::from_secs(55));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let found: Vec<(&str, &str)> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|found| {
            (
                found["path"].as_str().unwrap(),
                found["rule"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            (".github/workflows/long.yml", "actionlint/runner-label"),
            (".github/workflows/short.yml", "actionlint/shellcheck"),
        ],
        "{report}"
    );
    let failed = report["failed"].as_array().unwrap();
    assert_eq!(failed.len(), 1, "{report}");
    let message = failed[0]["message"].as_str().unwrap();
    assert!(
        message.starts_with("actionlint could not lint .github/workflows/long.yml: ")
            && message.contains("too long for ShellCheck"),
        "{report}"
    );
}
