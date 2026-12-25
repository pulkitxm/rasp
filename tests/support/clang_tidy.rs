use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

pub(crate) fn project(files: &[(&str, &[u8])]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("a project");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (rel, bytes) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    (dir, root)
}

pub(crate) struct Linted {
    pub(crate) code: Option<i32>,
    pub(crate) found: Vec<(String, String, u64)>,
    pub(crate) failed: Vec<String>,
    skipped: Vec<String>,
}

impl Linted {
    pub(crate) fn lines(&self, rule: &str, path: &str) -> Vec<u64> {
        self.found
            .iter()
            .filter(|(found, at, _)| found == rule && at == path)
            .map(|(_, _, line)| *line)
            .collect()
    }

    pub(crate) fn unread(&self) -> Vec<&str> {
        self.failed
            .iter()
            .chain(&self.skipped)
            .map(String::as_str)
            .collect()
    }

    pub(crate) fn errors(&self) -> Vec<&(String, String, u64)> {
        self.found
            .iter()
            .filter(|(rule, _, _)| rule == "clang-tidy/clang-diagnostic-error")
            .collect()
    }
}

pub(crate) fn lint(root: &Path, args: &[&str], cache: Option<&Path>) -> Linted {
    lint_with(root, args, cache, &[])
}

pub(crate) fn lint_with(
    root: &Path,
    args: &[&str],
    cache: Option<&Path>,
    env: &[(&str, &OsStr)],
) -> Linted {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(["lint", "--output-format", "json"])
        .args(args)
        .current_dir(root)
        .envs(env.iter().copied())
        .env_remove("GITHUB_ACTIONS");
    _ = match cache {
        Some(cache) => command
            .env("RASP_CACHE_DIR", cache)
            .env_remove("RASP_NO_CACHE"),
        None => command.env("RASP_NO_CACHE", "1"),
    };
    let output = command.output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|_| {
        panic!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    });
    Linted {
        code: output.status.code(),
        found: report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| {
                (
                    item["rule"].as_str().unwrap().to_owned(),
                    item["path"].as_str().unwrap().to_owned(),
                    item["line"].as_u64().unwrap(),
                )
            })
            .collect(),
        failed: report["failed"].as_array().map_or_default(|failed| {
            failed
                .iter()
                .map(|item| item["message"].as_str().unwrap().to_owned())
                .collect()
        }),
        skipped: report["skipped"].as_array().map_or_default(|skipped| {
            skipped
                .iter()
                .map(|item| {
                    format!(
                        "{}: {}",
                        item["path"].as_str().unwrap(),
                        item["reason"].as_str().unwrap()
                    )
                })
                .collect()
        }),
    }
}
