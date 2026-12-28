#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::Command;

const FAKE_JAVA: &str = r#"#!/bin/sh
case "$JAVA_TOOL_OPTIONS $*" in
*G1GC*Serial*)
  echo 'Conflicting collector combinations in option list' >&2
  exit 1
  ;;
esac
case "$*" in *checkstyle*) echo "$*" >> "$JAVA_RUNS" ;; esac
echo 'Starting audit...'
echo 'Audit done.'
"#;

const OWN_CHECK: &str = r#"<module name="Checker">
  <module name="TreeWalker">
    <module name="org.example.OwnCheck"/>
  </module>
</module>
"#;

fn checkstyle_run(picked: &str) -> String {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let write = |path: &Path, text: &str| {
        std::fs::write(path, text).unwrap_or_else(|error| panic!("{error}"));
    };
    std::fs::create_dir_all(dir.path().join(".git")).unwrap_or_else(|error| panic!("{error}"));
    write(&dir.path().join("A.java"), "class A {}\n");
    write(&dir.path().join("checkstyle.xml"), OWN_CHECK);
    let java = tools.path().join("java");
    write(&java, FAKE_JAVA);
    std::fs::set_permissions(&java, std::fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|error| panic!("{error}"));
    let jar = tools.path().join("checkstyle.jar");
    write(&jar, "");
    let runs = tools.path().join("runs");
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "."])
        .current_dir(dir.path())
        .env("RASP_JAVA", &java)
        .env("RASP_CHECKSTYLE", &jar)
        .env("RASP_NO_CACHE", "1")
        .env("JAVA_RUNS", &runs)
        .env("JAVA_TOOL_OPTIONS", picked)
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    let run = std::fs::read_to_string(runs).unwrap_or_default();
    assert!(run.contains("A.java"), "{run}{output:?}");
    run
}

#[test]
fn java_tools_run_on_the_collector_that_needs_the_least_memory() {
    assert!(checkstyle_run("").contains("-XX:+UseSerialGC"));
}

#[test]
fn a_java_set_up_for_another_collector_keeps_it() {
    let run = checkstyle_run("-XX:+UseG1GC");
    let mut options = run.split_whitespace().filter(|word| word.starts_with("-X"));
    assert!(!options.any(|option| option.contains("GC")), "{run}");
}
