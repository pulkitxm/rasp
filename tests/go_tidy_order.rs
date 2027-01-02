#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::Command;

const FIRST: &str =
    "go: example.com/a imports\\n\\texample.com/a/one: module lookup disabled by GOPROXY=off";
const SECOND: &str = "go: example.com/b@v1.0.0: module lookup disabled by GOPROXY=off";
const THIRD: &str = "go: example.com/c@v1.0.0: module lookup disabled by GOPROXY=off";

fn lint_with(fake_go: &str) -> String {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let write = |path: &Path, text: &str| {
        std::fs::write(path, text).unwrap_or_else(|error| panic!("{error}"));
    };
    std::fs::create_dir_all(dir.path().join(".git")).unwrap_or_else(|error| panic!("{error}"));
    write(
        &dir.path().join("go.mod"),
        "module example.com/app\n\ngo 1.22\n",
    );
    write(&dir.path().join("main.go"), "package main\n");
    let go = dir.path().join("fake-go");
    write(&go, &format!("#!/bin/sh\n{fake_go}"));
    std::fs::set_permissions(&go, std::fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|error| panic!("{error}"));
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "."])
        .current_dir(dir.path())
        .env("RASP_GO", &go)
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    String::from_utf8_lossy(&[output.stdout, output.stderr].concat()).into_owned()
}

fn told(lines: [&str; 3]) -> String {
    let lines = lines.join("\\n");
    let all = lint_with(&format!(
        "case $1 in mod) ;; vet) echo '{{}}'; exit 0 ;; *) exit 0 ;; esac\nprintf '{lines}\\n' >&2\nexit 1\n"
    ));
    all.lines()
        .find(|line| line.contains("is tidy: "))
        .map_or_else(|| panic!("no reason was told: {all}"), ToOwned::to_owned)
}

#[test]
fn a_go_mod_tidy_that_fails_tells_the_same_reason_in_any_order() {
    let told_first = told([FIRST, SECOND, THIRD]);
    assert!(
        told_first.contains("modules that are not downloaded"),
        "{told_first}"
    );
    assert_eq!(told([THIRD, SECOND, FIRST]), told_first);
    assert_eq!(told([SECOND, FIRST, THIRD]), told_first);
}

fn vetted(lines: &[&str]) -> Vec<String> {
    let lines = lines
        .iter()
        .map(|name| {
            format!("# example.com/{name}\\n/deps/{name}/a.go:3:9: undefined: {name}Offset\\n")
        })
        .collect::<Vec<_>>()
        .concat();
    let all = lint_with(&format!(
        "case $1 in vet) printf '{lines}' >&2; exit 1 ;; *) exit 0 ;; esac\n"
    ));
    all.lines()
        .filter(|line| line.contains("Offset"))
        .map(ToOwned::to_owned)
        .collect()
}

#[test]
fn errors_of_a_dependency_are_told_once_and_in_the_same_order() {
    let first = vetted(&["one", "two", "ten"]);
    assert_eq!(first.len(), 3, "{first:?}");
    assert_eq!(vetted(&["ten", "two", "one"]), first);
    assert_eq!(vetted(&["two", "one", "ten", "two", "one"]), first);
}
