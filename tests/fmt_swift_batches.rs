#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::process::Command;

const SWIFT_FORMAT: &str = r#"#!/bin/sh
echo run >> "$LOG"
case "$*" in *--in-place*) ;; *) sed 's/  */ /g'; exit ;; esac
"#;

const IN_PLACE: &str = r#"for file in "$@"; do
  case "$file" in *.swift) sed 's/  */ /g' "$file" > "$file.new" && mv "$file.new" "$file" ;; esac
done"#;

fn runs(together: &str) -> usize {
    let project = tempfile::tempdir().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let swift_format = tools.path().join("swift-format");
    std::fs::write(&swift_format, format!("{SWIFT_FORMAT}{together}\n")).unwrap();
    std::fs::set_permissions(&swift_format, std::fs::Permissions::from_mode(0o755)).unwrap();
    let folder = project.path().join("My Sources");
    std::fs::create_dir_all(&folder).unwrap();
    let paths: Vec<_> = (0..100)
        .map(|at| folder.join(format!("{at}.swift")))
        .collect();
    for path in &paths {
        std::fs::write(path, "let  a = 1\n").unwrap();
    }
    let log = tools.path().join("runs");
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "."])
        .current_dir(project.path())
        .env("RASP_SWIFT_FORMAT", &swift_format)
        .env("RASP_NO_CACHE", "1")
        .env("LOG", &log)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    for path in &paths {
        assert_eq!(std::fs::read_to_string(path).unwrap(), "let a = 1\n");
    }
    std::fs::read_to_string(log).unwrap().lines().count()
}

#[test]
fn many_files_take_few_runs_and_a_run_that_did_nothing_is_not_trusted() {
    for (together, few) in [(IN_PLACE, true), ("exit 0", false), ("exit 1", false)] {
        let runs = runs(together);
        assert_eq!(runs <= 10, few, "{together}: {runs}");
        assert_eq!(runs >= 100, !few, "{together}: {runs}");
    }
}
