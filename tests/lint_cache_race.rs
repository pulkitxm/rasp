#![cfg(unix)]

use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::{Command, Output};

#[path = "support/held.rs"]
mod held;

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
        .env("RASP_LYCHEE", root.join("lychee"))
        .env("EDITS", edits)
        .env("ODD", std::ffi::OsStr::from_bytes(b"\xff"))
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    report["diagnostics"].as_array().unwrap().len()
}

#[test]
fn a_file_or_config_edited_while_scripts_are_linted_is_linted_again() {
    let script = "#!/bin/sh\nx=$(a)\necho \"$x\"\n";
    let braces = "enable=require-variable-braces\n";
    for (edited, before, during) in [
        ("a.sh", script, "#!/bin/sh\necho $1\n"),
        (".shellcheckrc", "shell=sh\n", braces),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("project")).unwrap();
        std::fs::write(root.join("project/a.sh"), script).unwrap();
        std::fs::write(root.join("project/.shellcheckrc"), "shell=sh\n").unwrap();
        let path = root.join("project").join(edited);
        for (now, back, found) in [(during, before, 1), (before, during, 0)] {
            std::fs::write(&path, back).unwrap();
            let output = held::held(&mut lint(root), "linting scripts", || {
                std::fs::write(&path, now).unwrap();
            });
            assert_eq!(count(&output), found, "{edited}: {output:?}");
            std::fs::write(&path, back).unwrap();
            for _ in 0..2 {
                let output = lint(root).output().unwrap();
                assert_eq!(count(&output), 1 - found, "{edited}: {output:?}");
            }
        }
    }
}

fn lint(root: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(["lint", "--output-format", "json", "."])
        .current_dir(root.join("project"))
        .env("RASP_CACHE_DIR", root.join("cache"))
        .env_remove("RASP_NO_CACHE")
        .env_remove("GITHUB_ACTIONS");
    command
}

fn count(output: &Output) -> usize {
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    report["diagnostics"].as_array().unwrap().len()
}
