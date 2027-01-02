#![cfg(unix)]

use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::Command;

const SHELLCHECK: &str = r#"#!/bin/sh
if [ -n "$EDITS" ]; then
  text=$(cat "$EDITS")
  echo '# quiet' > "$EDITS"
fi
separator=
printf '{"comments":['
for file; do
  case "$file" in
    *.sh)
      if ! grep -q quiet "$file" .shellcheckrc; then
        printf '%s{"file":"%s","line":1,"endLine":1,"column":1,"endColumn":1,"level":"error","code":1000,"message":"seen","fix":null}' "$separator" "$file"
        separator=,
      fi
      ;;
  esac
done
printf ']}'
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
        .env("RASP_SHELLCHECK", root.join("shellcheck"))
        .env("EDITS", edits)
        .env("ODD", std::ffi::OsStr::from_bytes(b"\xff"))
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    report["diagnostics"].as_array().unwrap().len()
}

#[test]
fn a_file_or_config_edited_while_a_linter_runs_is_linted_again() {
    for edited in ["a.sh", ".shellcheckrc"] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("project")).unwrap();
        std::fs::write(root.join("project/a.sh"), "#!/bin/sh\n").unwrap();
        std::fs::write(root.join("project/.shellcheckrc"), "shell=sh\n").unwrap();
        std::fs::write(root.join("shellcheck"), SHELLCHECK).unwrap();
        let runs = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(root.join("shellcheck"), runs).unwrap();
        assert_eq!(findings(root, edited), 0, "{edited}");
        assert_eq!(findings(root, ""), 1, "{edited}");
        assert_eq!(findings(root, ""), 1, "{edited}");
    }
}
