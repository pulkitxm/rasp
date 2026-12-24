#![cfg(unix)]

use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::Command;

const HADOLINT: &str = r#"#!/bin/sh
if [ -n "$EDITS" ]; then
  text=$(cat "$EDITS")
  echo "ignored: [DL0001]" > "$EDITS"
fi
separator=
printf '['
for file; do
  case "$file" in
    */Dockerfile|Dockerfile)
      if ! grep -q DL0001 "$file" .hadolint.yaml; then
        printf '%s{"code":"DL0001","column":1,"file":"%s","level":"error","line":1,"message":"seen"}' "$separator" "$file"
        separator=,
      fi
      ;;
  esac
done
printf ']'
if [ -n "$EDITS" ]; then
  printf '%s\n' "$text" > "$EDITS"
fi
"#;

fn findings(root: &Path, edits: &str) -> usize {
    let project = root.join("project");
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--format", "json"])
        .current_dir(&project)
        .env_remove("GITHUB_ACTIONS")
        .env_remove("RASP_NO_CACHE")
        .env("RASP_CACHE_DIR", root.join("cache"))
        .env("RASP_HADOLINT", root.join("hadolint"))
        .env("EDITS", edits)
        .env("ODD", std::ffi::OsStr::from_bytes(b"\xff"))
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    report["diagnostics"].as_array().unwrap().len()
}

#[test]
fn a_file_or_config_edited_while_a_linter_runs_is_linted_again() {
    for edited in ["Dockerfile", ".hadolint.yaml"] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir(root.join("project")).unwrap();
        std::fs::write(root.join("project/Dockerfile"), "FROM a\n").unwrap();
        std::fs::write(root.join("project/.hadolint.yaml"), "ignored: []\n").unwrap();
        std::fs::write(root.join("hadolint"), HADOLINT).unwrap();
        let runs = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(root.join("hadolint"), runs).unwrap();
        assert_eq!(findings(root, edited), 0, "{edited}");
        assert_eq!(findings(root, ""), 1, "{edited}");
        assert_eq!(findings(root, ""), 1, "{edited}");
    }
}
