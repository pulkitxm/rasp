#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

const SHUFFLING_TOOL: &str = "#!/bin/sh\necho \"Warning: ignoring {$$}\" >&2\necho 'error: the config is broken' >&2\necho ' --> tool.yaml:3:1' >&2\necho \"  | run $$\" >&2\nexit 2\n";

struct Project {
    _dir: tempfile::TempDir,
    root: PathBuf,
    tool: PathBuf,
}

impl Project {
    fn new(tool: &str) -> Self {
        let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
        let root = dir.path().join("project");
        std::fs::create_dir_all(root.join(".git")).unwrap_or_else(|error| panic!("{error}"));
        std::fs::write(root.join("deploy.php"), "<?php\n")
            .unwrap_or_else(|error| panic!("{error}"));
        let path = dir.path().join("mago");
        std::fs::write(&path, tool).unwrap_or_else(|error| panic!("{error}"));
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .unwrap_or_else(|error| panic!("{error}"));
        Self {
            _dir: dir,
            root,
            tool: path,
        }
    }

    fn lint(&self, args: &[&str]) -> Value {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--output-format", "json"])
            .args(args)
            .arg(".")
            .current_dir(&self.root)
            .env("RASP_MAGO", &self.tool)
            .env("RASP_NO_CACHE", "1")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap_or_else(|error| panic!("{error}"));
        serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("{error}"))
    }
}

fn failures(report: &Value) -> Vec<&str> {
    report["failed"]
        .as_array()
        .unwrap_or_else(|| panic!("{report}"))
        .iter()
        .map(|failure| failure["message"].as_str().unwrap_or_default())
        .collect()
}

#[test]
fn a_failure_message_is_the_same_on_every_run_and_verbose_adds_the_rest() {
    let project = Project::new(SHUFFLING_TOOL);
    for _ in 0..2 {
        assert_eq!(
            failures(&project.lint(&[])),
            [
                "mago could not lint deploy.php: mago lint failed: error: the config is broken at tool.yaml:3:1"
            ]
        );
    }
    let report = project.lint(&["--verbose"]);
    let verbose = failures(&report).concat();
    assert!(verbose.contains("Warning: ignoring {"), "{verbose}");
    assert!(verbose.contains("  | run "), "{verbose}");
}
