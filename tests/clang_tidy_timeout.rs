use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "support/time_limit.rs"]
mod time_limit;

#[cfg(unix)]
fn fake_tidy(dir: &Path, log: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let path = dir.join("clang-tidy");
    let script = format!(
        "#!/bin/sh\ncase \"$*\" in *slow.cpp*) echo slow >> '{}'; sleep 600 ;; esac\nexit 0\n",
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
        "@echo off\r\necho %* | findstr /C:\"slow.cpp\" >nul || exit /b 0\r\necho slow>> \"{}\"\r\nping -n 601 127.0.0.1 >nul\r\nexit /b 0\r\n",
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
    assert_eq!(output.status.code(), Some(2), "{output:?}");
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

struct Lab {
    dir: tempfile::TempDir,
    tools: tempfile::TempDir,
}

impl Lab {
    fn new(limit: u64) -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        for (rel, text) in [
            ("rasp.toml", format!("[limits]\ntimeout = {limit}\n")),
            ("slow.cpp", "int slow() { return 1; }\n".to_owned()),
            ("fast.cpp", "int fast() { return 2; }\n".to_owned()),
        ] {
            std::fs::write(dir.path().join(rel), text).unwrap();
        }
        let tools = tempfile::tempdir().unwrap();
        Self { dir, tools }
    }

    fn lint(&self) -> (serde_json::Value, usize) {
        let log = self.tools.path().join("runs.log");
        let tidy = fake_tidy(self.tools.path(), &log);
        let value = lint(self.dir.path(), &tidy, &self.tools.path().join("cache"));
        let slow_runs = std::fs::read_to_string(log).map_or(0, |log| log.lines().count());
        (value, slow_runs)
    }
}

#[test]
fn a_file_past_the_time_limit_is_reported_alone_and_linted_again() {
    let (limit, runs) = time_limit::enough(
        2,
        |limit| {
            let lab = Lab::new(limit);
            [lab.lint(), lab.lint()]
        },
        |[first, second], limit| {
            let ran_out = format!("fast.cpp: clang-tidy timed out after {limit}s");
            failed(&first.0).iter().any(|said| said.ends_with(&ran_out))
                || first.1 == 0
                || second.1 <= first.1
        },
    );
    for (run, (value, slow_runs)) in (1..).zip(runs) {
        assert_eq!(
            failed(&value),
            [format!(
                "clang-tidy could not lint slow.cpp: clang-tidy timed out after {limit}s"
            )],
            "run {run}: {value}"
        );
        assert_eq!(value["summary"]["complete"], false, "{value}");
        assert_eq!(slow_runs, run, "the timed-out file was cached on run {run}");
    }
}
