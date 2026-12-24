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

const LYCHEE: &str = r#"#!/bin/sh
for arg; do case "$arg" in --output=*) out=${arg#--output=} ;; esac; done
page() {
  if [ ! -e "$PWD/x.md" ]; then
    text="File not found. Check if file exists and path is correct"
  elif ! grep -q '# There' "$PWD/x.md"; then
    text="Cannot find fragment"
  fi
}
page
entry="{\"url\":\"file://$PWD/x.md#there\",\"status\":{\"text\":\"${text:-OK}\"}}"
if [ -n "$text" ]; then
  printf '{"success_map":{},"error_map":{"a.md":[%s]},"timeout_map":{}}' "$entry" > "$out"
else
  printf '{"success_map":{"a.md":[%s]},"error_map":{},"timeout_map":{}}' "$entry" > "$out"
fi
case "$EDITS" in
  remove) rm x.md ;;
  "") ;;
  *) printf '%s\n' "$EDITS" > x.md ;;
esac
"#;

#[test]
fn a_link_target_that_changed_while_lychee_ran_is_looked_at_again() {
    for (before, edits, after) in [
        (None, "# There", 0),
        (Some("# There\n"), "remove", 1),
        (Some("# Other\n"), "# There", 0),
        (Some("# There\n"), "# Other", 1),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("project")).unwrap();
        std::fs::write(root.join("project/a.md"), "[x](x.md#there)\n").unwrap();
        if let Some(text) = before {
            std::fs::write(root.join("project/x.md"), text).unwrap();
        }
        std::fs::write(root.join("lychee"), LYCHEE).unwrap();
        let runs = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(root.join("lychee"), runs).unwrap();
        assert_eq!(findings(root, edits), 1 - after, "{before:?} {edits}");
        assert_eq!(findings(root, ""), after, "{before:?} {edits}");
        assert_eq!(findings(root, ""), after, "{before:?} {edits}");
    }
}

fn findings(root: &Path, edits: &str) -> usize {
    let project = root.join("project");
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--format", "json"])
        .current_dir(&project)
        .env_remove("GITHUB_ACTIONS")
        .env_remove("RASP_NO_CACHE")
        .env("RASP_CACHE_DIR", root.join("cache"))
        .env("RASP_HADOLINT", root.join("hadolint"))
        .env("RASP_LYCHEE", root.join("lychee"))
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
        std::fs::create_dir_all(root.join("project")).unwrap();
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
