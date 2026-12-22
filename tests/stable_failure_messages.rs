#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::Command;

const SHUFFLING_TOOL: &str = "#!/bin/sh\necho \"Warning: ignoring {$$}\" >&2\necho 'error: the config is broken' >&2\necho ' --> tool.yaml:3:1' >&2\necho \"  | run $$\" >&2\nexit 1\n";

fn failure(root: &Path, tool: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json"])
        .args(args)
        .arg(".")
        .current_dir(root)
        .env("RASP_HADOLINT", tool)
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    let report: serde_json::Value =
        serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("{error}"));
    report["failed"][0]["message"]
        .as_str()
        .unwrap_or_else(|| panic!("{report}"))
        .to_owned()
}

#[test]
fn a_failure_message_is_the_same_on_every_run_and_verbose_adds_the_rest() {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let root = dir.path().join("project");
    std::fs::create_dir_all(root.join(".git")).unwrap_or_else(|error| panic!("{error}"));
    std::fs::write(root.join("Dockerfile"), "FROM alpine\n")
        .unwrap_or_else(|error| panic!("{error}"));
    let tool = dir.path().join("hadolint");
    std::fs::write(&tool, SHUFFLING_TOOL).unwrap_or_else(|error| panic!("{error}"));
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|error| panic!("{error}"));
    for _ in 0..2 {
        assert_eq!(
            failure(&root, &tool, &[]),
            "hadolint failed: error: the config is broken at tool.yaml:3:1"
        );
    }
    let verbose = failure(&root, &tool, &["--verbose"]);
    assert!(verbose.contains("Warning: ignoring {"), "{verbose}");
    assert!(verbose.contains("  | run "), "{verbose}");
}
