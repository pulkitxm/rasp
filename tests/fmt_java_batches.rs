#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::process::Command;

const FORMATTER: &str = r#"#!/bin/sh
printf '%s\n' "$#" >> "$LOG"
for file in "$@"; do
  case "$file" in
    -*) ;;
    *Broken*) echo "$file:1:1: error: class, interface, enum, or record expected" >&2; failed=1 ;;
    *) sed 's/a;/a ;/' "$file" > "$file.new" && mv "$file.new" "$file" ;;
  esac
done
exit ${failed:-0}
"#;

#[test]
fn many_files_are_split_over_the_cores_and_a_broken_one_is_named_alone() {
    let project = tempfile::tempdir().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let formatter = tools.path().join("formatter");
    std::fs::write(&formatter, FORMATTER).unwrap();
    std::fs::set_permissions(&formatter, std::fs::Permissions::from_mode(0o755)).unwrap();
    let folder = project.path().join("with space");
    std::fs::create_dir_all(&folder).unwrap();
    let names: Vec<String> = (0..200)
        .map(|at| format!("C{at}.java"))
        .chain(["Broken.java".to_owned()])
        .collect();
    for name in &names {
        std::fs::write(folder.join(name), "class a;\n").unwrap();
    }
    let log = tools.path().join("runs");
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "."])
        .current_dir(project.path())
        .env("RASP_GOOGLE_JAVA_FORMAT", &formatter)
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .env("LOG", &log)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr) + String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(2), "{said}");
    assert!(said.contains("Broken.java"), "{said}");
    for name in &names {
        let want = if name == "Broken.java" {
            "class a;\n"
        } else {
            "class a ;\n"
        };
        assert_eq!(
            std::fs::read_to_string(folder.join(name)).unwrap(),
            want,
            "{name}"
        );
    }
    let runs: Vec<usize> = std::fs::read_to_string(log)
        .unwrap()
        .lines()
        .map(|line| line.parse().unwrap())
        .collect();
    assert!((4..=9).contains(&runs.len()), "{runs:?}");
    assert!(runs.iter().all(|files| *files <= 66), "{runs:?}");
}

#[test]
fn a_broken_file_is_named_whatever_its_name_holds() {
    let project = tempfile::tempdir().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let formatter = tools.path().join("formatter");
    let script = r#"#!/bin/sh
failed=0
for file in "$@"; do
  case "$file" in
    -) echo "<stdin>:1:1: error: class expected" >&2; failed=1 ;;
    -*) ;;
    *) echo "$file:1:1: error: class expected" >&2; failed=1 ;;
  esac
done
exit $failed
"#;
    std::fs::write(&formatter, script).unwrap();
    std::fs::set_permissions(&formatter, std::fs::Permissions::from_mode(0o755)).unwrap();
    for names in [
        ["a.java", "b:3.java"],
        ["a.java", "a.java:3.java"],
        ["a.java", "b\nc.java"],
    ] {
        let folder = project.path().join(names[1]);
        std::fs::create_dir_all(&folder).unwrap();
        for name in names {
            std::fs::write(folder.join(name), "class A {").unwrap();
        }
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", "--check", "."])
            .current_dir(&folder)
            .env("RASP_GOOGLE_JAVA_FORMAT", &formatter)
            .env("RASP_NO_CACHE", "1")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let said =
            String::from_utf8_lossy(&output.stderr) + String::from_utf8_lossy(&output.stdout);
        assert_eq!(output.status.code(), Some(2), "{said}");
        assert!(said.contains("2 files could not be formatted"), "{said}");
    }
}
