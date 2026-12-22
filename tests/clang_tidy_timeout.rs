use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

#[cfg(unix)]
fn fake_tidy(dir: &Path, log: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let path = dir.join("clang-tidy");
    let script = format!(
        "#!/bin/sh\ncase \"$*\" in *slow.cpp*) echo slow >> '{}'; sleep 120 ;; esac\nexit 0\n",
        log.display()
    );
    std::fs::write(&path, script).unwrap_or_else(|error| panic!("{error}"));
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|error| panic!("{error}"));
    path
}

#[cfg(windows)]
fn fake_tidy(dir: &Path, log: &Path) -> PathBuf {
    let path = dir.join("clang-tidy.cmd");
    let script = format!(
        "@echo off\r\nsetlocal EnableDelayedExpansion\r\nset args=%*\r\nif \"!args:slow.cpp=!\"==\"!args!\" exit /b 0\r\necho slow>> \"{}\"\r\nping -n 121 127.0.0.1 >nul\r\nexit /b 0\r\n",
        log.display()
    );
    std::fs::write(&path, script).unwrap_or_else(|error| panic!("{error}"));
    path
}

fn lint(root: &Path, tidy: &Path, cache: &Path) -> serde_json::Value {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json", "."])
        .current_dir(root)
        .env("RASP_CLANG_TIDY", tidy)
        .env("RASP_CACHE_DIR", cache)
        .env_remove("RASP_NO_CACHE")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "rasp lint printed invalid JSON ({error}): {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    })
}

fn failed(value: &serde_json::Value) -> Vec<String> {
    value["failed"].as_array().map_or_default(|failed| {
        failed
            .iter()
            .map(|f| f["message"].as_str().unwrap_or_default().to_owned())
            .collect()
    })
}

fn report_only_the_slow_file_twice(limit: u64) -> Result<(), String> {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap_or_else(|error| panic!("{error}"));
    for (rel, text) in [
        ("rasp.toml", format!("[limits]\ntimeout = {limit}\n")),
        ("slow.cpp", "int slow() { return 1; }\n".to_owned()),
        ("fast.cpp", "int fast() { return 2; }\n".to_owned()),
    ] {
        std::fs::write(root.join(rel), text).unwrap_or_else(|error| panic!("{error}"));
    }
    let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let log = tools.path().join("runs.log");
    let tidy = fake_tidy(tools.path(), &log);
    let cache = tools.path().join("cache");
    for run in 1..=2 {
        let started = Instant::now();
        let value = lint(root, &tidy, &cache);
        let took = started.elapsed();
        let slow_runs = std::fs::read_to_string(&log)
            .unwrap_or_default()
            .lines()
            .count();
        for (holds, claim) in [
            (
                took < Duration::from_secs(100),
                "the slow file was not stopped",
            ),
            (
                failed(&value)
                    == [format!(
                        "clang-tidy could not lint slow.cpp: clang-tidy timed out after {limit}s"
                    )],
                "other files than slow.cpp were reported",
            ),
            (
                value["summary"]["complete"] == false,
                "the run counted as complete",
            ),
            (slow_runs == run, "the timed-out file was cached"),
        ] {
            if !holds {
                return Err(format!(
                    "limit {limit}s, run {run}, {took:?}: {claim}: {value}"
                ));
            }
        }
    }
    Ok(())
}

#[test]
fn a_file_past_the_time_limit_is_reported_alone_and_linted_again() {
    let mut problems = Vec::new();
    for limit in [2, 10, 40] {
        match report_only_the_slow_file_twice(limit) {
            Ok(()) => return,
            Err(problem) => problems.push(problem),
        }
    }
    panic!("{}", problems.join("\n"));
}
