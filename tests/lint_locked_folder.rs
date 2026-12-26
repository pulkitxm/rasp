#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::Command;

const LINTER: &str = r#"#!/bin/sh
if [ "$1" = "--version" ]; then
  echo "version: 0.11.0"
  exit 0
fi
found=""
for file in "$@"; do
  case "$file" in
    *.sh)
      cat "$file" > /dev/null || exit 2
      found="$found,{\"file\":\"$file\",\"line\":1,\"endLine\":1,\"column\":1,\"endColumn\":2,\"level\":\"error\",\"code\":2148,\"message\":\"no shell\",\"fix\":null}"
      ;;
  esac
done
echo "{\"comments\":[${found#,}]}"
exit 1
"#;

fn set_mode(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn a_folder_that_lists_but_does_not_open_hides_no_other_finding() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    let shut = root.join("shut");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(&shut).unwrap();
    let linter = dir.path().join("shellcheck");
    std::fs::write(&linter, LINTER).unwrap();
    set_mode(&linter, 0o755);
    std::fs::write(root.join("open.sh"), "echo $x\n").unwrap();
    std::fs::write(shut.join("inner.sh"), "echo $x\n").unwrap();
    std::fs::write(shut.join("other.sh"), "echo $x\n").unwrap();
    let links = root.join("links");
    std::fs::create_dir_all(&links).unwrap();
    std::os::unix::fs::symlink("../open.sh", links.join("open.sh")).unwrap();
    set_mode(&links, 0o444);
    set_mode(&shut, 0o444);
    let is_locked = shut.join("inner.sh").metadata().is_err();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "concise"])
        .current_dir(&root)
        .env("RASP_SHELLCHECK", &linter)
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap();
    set_mode(&shut, 0o755);
    set_mode(&links, 0o755);
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(said.contains("open.sh:1:1"), "{said}");
    assert_eq!(
        output.status.code(),
        Some(if is_locked { 2 } else { 1 }),
        "{said}"
    );
    if is_locked {
        for folder in ["shut", "links"] {
            let skipped = format!("cannot read {folder}: ");
            assert_eq!(said.matches(&skipped).count(), 1, "{said}");
        }
        assert!(!said.contains("inner.sh"), "{said}");
    } else {
        assert!(said.contains("inner.sh:1:1"), "{said}");
    }
}

#[test]
fn a_folder_that_lists_but_does_not_open_is_never_reported_as_clean() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    let shut = root.join("shut");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(&shut).unwrap();
    let linter = dir.path().join("shellcheck");
    std::fs::write(&linter, "#!/bin/sh\necho '{\"comments\":[]}'\n").unwrap();
    set_mode(&linter, 0o755);
    std::fs::write(root.join("open.sh"), "echo\n").unwrap();
    std::fs::write(shut.join("inner.sh"), "echo\n").unwrap();
    set_mode(&shut, 0o444);
    let is_locked = shut.join("inner.sh").metadata().is_err();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--format", "json"])
        .current_dir(&root)
        .env("RASP_SHELLCHECK", &linter)
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap();
    set_mode(&shut, 0o755);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["summary"]["complete"], !is_locked, "{report}");
    assert_eq!(
        report["failed"].to_string().contains("cannot read shut: "),
        is_locked,
        "{report}"
    );
    assert_eq!(
        output.status.code(),
        Some(if is_locked { 2 } else { 0 }),
        "{report}"
    );
}
