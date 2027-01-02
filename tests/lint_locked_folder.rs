#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::Command;

const LINTER: &str = r#"#!/bin/sh
found=""
for file in "$@"; do
  case "$file" in
    *.php)
      cat "$file" > /dev/null || exit 2
      found="$found,{\"level\":\"Error\",\"code\":\"x\",\"message\":\"bad\",\"annotations\":[{\"kind\":\"Primary\",\"span\":{\"file_id\":{\"path\":\"$file\"},\"start\":{\"line\":1,\"column\":1},\"end\":{\"line\":1,\"column\":2}}}]}"
      ;;
  esac
done
echo "{\"issues\":[${found#,}]}"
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
    let linter = dir.path().join("mago");
    std::fs::write(&linter, LINTER).unwrap();
    set_mode(&linter, 0o755);
    std::fs::write(root.join("open.php"), "<?php\n").unwrap();
    std::fs::write(shut.join("inner.php"), "<?php\n").unwrap();
    std::fs::write(shut.join("other.php"), "<?php\n").unwrap();
    let links = root.join("links");
    std::fs::create_dir_all(&links).unwrap();
    std::os::unix::fs::symlink("../open.php", links.join("open.php")).unwrap();
    set_mode(&links, 0o444);
    set_mode(&shut, 0o444);
    let is_locked = shut.join("inner.php").metadata().is_err();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "concise"])
        .current_dir(&root)
        .env("RASP_MAGO", &linter)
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
    assert!(said.contains("open.php:1:1"), "{said}");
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
        assert!(!said.contains("inner.php"), "{said}");
    } else {
        assert!(said.contains("inner.php:1:1"), "{said}");
    }
}

#[test]
fn a_folder_that_lists_but_does_not_open_is_never_reported_as_clean() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    let shut = root.join("shut");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(&shut).unwrap();
    let linter = dir.path().join("mago");
    std::fs::write(&linter, "#!/bin/sh\necho '{\"issues\":[]}'\n").unwrap();
    set_mode(&linter, 0o755);
    std::fs::write(root.join("open.php"), "<?php\n").unwrap();
    std::fs::write(shut.join("inner.php"), "<?php\n").unwrap();
    set_mode(&shut, 0o444);
    let is_locked = shut.join("inner.php").metadata().is_err();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--format", "json"])
        .current_dir(&root)
        .env("RASP_MAGO", &linter)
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
