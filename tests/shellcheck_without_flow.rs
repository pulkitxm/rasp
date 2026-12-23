#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

fn comment(line: usize, code: usize) -> String {
    format!(
        r#"{{"file":"deep flow.sh","line":{line},"endLine":{line},"column":1,"endColumn":2,"level":"warning","code":{code},"message":"found","fix":null}}"#
    )
}

fn fake_shellcheck(dir: &Path) -> PathBuf {
    let path = dir.join("shellcheck");
    let script = format!(
        "#!/bin/sh\ncase \"$*\" in\n*--extended-analysis=false*) echo '{{\"comments\":[{},{}]}}'; exit 1 ;;\n*deep*) sleep 30 ;;\nesac\necho '{{\"comments\":[]}}'\n",
        comment(2, 2046),
        comment(3, 2086)
    );
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[test]
fn a_script_whose_data_flow_is_too_large_is_linted_without_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (rel, text) in [
        ("rasp.toml", "[limits]\ntimeout = 1\n"),
        ("deep flow.sh", "#!/bin/sh\necho $(id)\necho $1\n"),
        ("small.sh", "#!/bin/sh\necho 1\n"),
    ] {
        std::fs::write(root.join(rel), text).unwrap();
    }
    let tools = tempfile::tempdir().unwrap();
    let shellcheck = fake_shellcheck(tools.path());
    for run in 1..=2 {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--output-format", "json", "."])
            .current_dir(root)
            .env("RASP_SHELLCHECK", &shellcheck)
            .env("RASP_CACHE_DIR", tools.path().join("cache"))
            .env_remove("RASP_NO_CACHE")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let rules: Vec<&str> = report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["rule"].as_str().unwrap())
            .collect();
        assert_eq!(rules, ["shellcheck/SC2046"], "run {run}: {report}");
        assert_eq!(report["summary"]["complete"], false, "run {run}: {report}");
        let failed: Vec<&str> = report["failed"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["message"].as_str().unwrap())
            .collect();
        assert_eq!(
            failed,
            [
                "shellcheck could not lint deep flow.sh: shellcheck timed out after 1s while it followed the data flow, so only the rules that work without it ran; SC2086, SC2317, SC2318, SC2319 and SC2329 were left out"
            ],
            "run {run}"
        );
    }
}
