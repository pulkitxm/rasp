#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::process::Command;

#[path = "support/time_limit.rs"]
mod time_limit;

const SHELLCHECK: &str = r#"#!/bin/sh
for script; do case "$script" in /*) ;; *) continue ;; esac
  case "$* $(cat "$script")" in
    *--extended-analysis=false*worst*) sleep 600 ;;
    *--extended-analysis=false*deep*)
      printf '[{"file":"%s","line":1,"column":1,"level":"info","code":2086,"message":"a guess"},' "$script"
      printf '{"file":"%s","line":1,"column":1,"level":"info","code":2046,"message":"kept"}]' "$script"
      exit 1 ;;
    *worst*|*deep*) sleep 600 ;;
  esac
done
echo '[]'
"#;

fn report(limit: u64) -> serde_json::Value {
    let project = tempfile::tempdir().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let shellcheck = tools.path().join("shellcheck");
    std::fs::write(&shellcheck, SHELLCHECK).unwrap();
    std::fs::set_permissions(&shellcheck, std::fs::Permissions::from_mode(0o755)).unwrap();
    let workflows = project.path().join(".github/workflows");
    std::fs::create_dir_all(&workflows).unwrap();
    for name in ["deep", "worst"] {
        let workflow = format!(
            "on: nothing\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo {name}\n"
        );
        std::fs::write(workflows.join(format!("{name}.yml")), workflow).unwrap();
    }
    let limits = format!("[limits]\ntimeout = {limit}\n");
    std::fs::write(project.path().join("rasp.toml"), limits).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json"])
        .current_dir(project.path())
        .env("RASP_SHELLCHECK", &shellcheck)
        .env("RASP_NO_CACHE", "1")
        .env_remove("SHELLCHECK_OPTS")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn a_workflow_whose_script_never_ends_is_linted_without_data_flow() {
    let (limit, report) = time_limit::enough(2, report, |report, _| {
        report["diagnostics"].as_array().unwrap().len() < 3
    });
    let found: Vec<(&str, &str)> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|found| {
            let text = |key: &str| found[key].as_str().unwrap();
            (
                text("path").rsplit_once('/').unwrap().1,
                text("rule").rsplit_once('/').unwrap().1,
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            ("deep.yml", "events"),
            ("deep.yml", "shellcheck"),
            ("worst.yml", "events"),
        ],
        "{report}"
    );
    let failed: Vec<&str> = report["failed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|failed| failed["message"].as_str().unwrap())
        .collect();
    assert_eq!(failed.len(), 2, "{report}");
    assert!(
        failed[0].contains(&format!("deep.yml: shellcheck timed out after {limit}s while it followed the data flow of the script at line 6, so only the rules that work without it ran on that script")),
        "{failed:?}"
    );
    assert!(
        failed[1].contains(&format!(
            "worst.yml: shellcheck timed out after {limit}s on the script at line 6"
        )),
        "{failed:?}"
    );
}
