#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "support/time_limit.rs"]
mod time_limit;

const SMALL: &str = r#"{"comments":[{"file":"small.sh","line":2,"endLine":2,"column":6,"endColumn":8,"level":"info","code":2086,"message":"Double quote to prevent globbing and word splitting.","fix":null}]}"#;

fn fake_shellcheck(dir: &Path, log: &Path) -> PathBuf {
    let path = dir.join("shellcheck");
    let script = format!(
        "#!/bin/sh\necho \"$*\" >> '{}'\ncase \"$*\" in *big.sh*) sleep 600 ;; esac\ncase \"$*\" in *small.sh*) echo '{SMALL}' ;; *) echo '{{\"comments\":[]}}' ;; esac\nexit 1\n",
        log.display()
    );
    std::fs::write(&path, script).unwrap_or_else(|error| panic!("{error}"));
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|error| panic!("{error}"));
    path
}

fn lint(root: &Path, shellcheck: &Path, cache: &Path) -> serde_json::Value {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json", "."])
        .current_dir(root)
        .env("RASP_SHELLCHECK", shellcheck)
        .env("RASP_CACHE_DIR", cache)
        .env_remove("RASP_NO_CACHE")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "rasp lint printed invalid JSON ({error}): {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    })
}

struct Run {
    value: serde_json::Value,
    alone: usize,
}

fn lint_twice(limit: u64) -> [Run; 2] {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (rel, text) in [
        ("rasp.toml", format!("[limits]\ntimeout = {limit}\n")),
        ("big.sh", "#!/bin/sh\necho big\n".to_owned()),
        ("small.sh", "#!/bin/sh\necho $1\n".to_owned()),
    ] {
        std::fs::write(root.join(rel), text).unwrap();
    }
    let tools = tempfile::tempdir().unwrap();
    let log = tools.path().join("runs.log");
    let shellcheck = fake_shellcheck(tools.path(), &log);
    std::array::from_fn(|_| {
        let value = lint(root, &shellcheck, &tools.path().join("cache"));
        let alone = std::fs::read_to_string(&log)
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == "--format=json1 -- big.sh")
            .count();
        Run { value, alone }
    })
}

fn failed(run: &Run) -> Vec<&str> {
    run.value["failed"].as_array().map_or_default(|failed| {
        failed
            .iter()
            .map(|f| f["message"].as_str().unwrap_or_default())
            .collect()
    })
}

#[test]
fn a_stopped_batch_keeps_its_other_files_and_names_the_one_at_fault() {
    let (limit, runs) = time_limit::enough(6, lint_twice, |runs, _| {
        let [first, second] = runs;
        runs.iter()
            .any(|run| failed(run).iter().any(|said| said.contains("small.sh:")))
            || first.alone == 0
            || second.alone <= first.alone
    });
    for (at, run) in (1..).zip(runs) {
        let value = &run.value;
        let found: Vec<(&str, &str)> =
            value["diagnostics"]
                .as_array()
                .map_or_default(|diagnostics| {
                    diagnostics
                        .iter()
                        .map(|d| {
                            (
                                d["path"].as_str().unwrap_or_default(),
                                d["rule"].as_str().unwrap_or_default(),
                            )
                        })
                        .collect()
                });
        assert_eq!(
            found,
            [("small.sh", "shellcheck/SC2086")],
            "run {at}: {value}"
        );
        assert_eq!(value["summary"]["complete"], false, "run {at}: {value}");
        assert_eq!(
            failed(&run),
            [format!(
                "shellcheck could not lint big.sh: shellcheck timed out after {limit}s"
            )],
            "run {at}: {value}"
        );
        assert_eq!(run.alone, at, "big.sh was not rerun alone on run {at}");
    }
}
