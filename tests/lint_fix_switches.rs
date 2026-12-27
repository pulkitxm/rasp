use std::process::Command;

const QUERY: &str = "select a,b\nfrom t\n";

fn changes(args: &[&str]) -> bool {
    let project = tempfile::tempdir().unwrap();
    let file = project.path().join("query.sql");
    std::fs::write(&file, QUERY).unwrap();
    std::fs::write(project.path().join("rasp.toml"), "").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("lint")
        .args(args)
        .env("RASP_OFFLINE", "1")
        .current_dir(project.path())
        .output()
        .unwrap();
    let shown = String::from_utf8_lossy(&output.stderr).into_owned();
    if args.contains(&"--diff") {
        assert!(shown.contains("there is no diff of query.sql"), "{shown}");
        assert_eq!(output.status.code(), Some(2), "{shown}");
    } else {
        assert!(output.status.code().is_some_and(|code| code < 2), "{shown}");
    }
    std::fs::read_to_string(&file).unwrap() != QUERY
}

#[test]
fn the_last_of_fix_and_no_fix_counts() {
    assert!(changes(&["--fix"]));
    assert!(changes(&["--no-fix", "--fix"]));
    assert!(!changes(&["--fix", "--no-fix"]));
    assert!(!changes(&["--no-fix"]));
    assert!(!changes(&["--fix", "--diff"]));
}

#[test]
fn a_rule_that_is_off_keeps_the_fix_of_shellcheck() {
    let project = tempfile::tempdir().unwrap();
    let file = project.path().join("now.sh");
    std::fs::write(&file, "#!/bin/sh\necho \"`date`\"\n").unwrap();
    let config = "[rules]\n\"shellcheck/SC2006\" = \"off\"\n";
    std::fs::write(project.path().join("rasp.toml"), config).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--fix"])
        .current_dir(project.path())
        .output()
        .unwrap();
    let shown = String::from_utf8_lossy(&output.stderr);
    let text = std::fs::read_to_string(&file).unwrap();
    assert_eq!(text, "#!/bin/sh\necho \"$(date)\"\n", "{shown}");
}
