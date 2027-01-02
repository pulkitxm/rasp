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

const UNUSED: &str = "import os\n";

fn that_ruff_fixes(config: &str) -> tempfile::TempDir {
    let project = tempfile::tempdir().unwrap();
    for (name, text) in [
        ("p.py", UNUSED),
        ("ruff.toml", "fix = true\n"),
        ("rasp.toml", config),
    ] {
        std::fs::write(project.path().join(name), text).unwrap();
    }
    for args in [&["init", "-q"][..], &["add", "-A"]] {
        let mut git = Command::new("git");
        let done = git.args(args).current_dir(project.path()).status();
        assert!(done.unwrap().success(), "git {args:?}");
    }
    project
}

fn shown_and_kept(project: &std::path::Path, args: &[&str]) -> (String, Option<i32>, bool) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .env_remove("GITHUB_ACTIONS")
        .current_dir(project)
        .output()
        .unwrap();
    let shown = [output.stdout, output.stderr].map(|text| String::from_utf8(text).unwrap());
    let kept = std::fs::read_to_string(project.join("p.py")).unwrap() == UNUSED;
    (shown.concat(), output.status.code(), kept)
}

#[test]
fn a_staged_file_is_only_looked_at_when_the_arguments_say_so_too() {
    let project = that_ruff_fixes("");
    for flags in [
        &[][..],
        &["--no-fix"],
        &["--no-fix-only"],
        &["--no-fix", "--no-fix-only"],
        &["--no-fix", "--diff"],
    ] {
        let args = [&["lint", "--staged"], flags].concat();
        let (shown, code, kept) = shown_and_kept(project.path(), &args);
        let wanted = if flags.contains(&"--diff") {
            "-import os"
        } else {
            "F401"
        };
        assert!(shown.contains(wanted), "{args:?}: {shown}");
        assert_eq!(code, Some(1), "{args:?}: {shown}");
        assert!(kept, "{args:?}: {shown}");
    }
    let (shown, code, kept) = shown_and_kept(project.path(), &["lint", "--staged", "--fix"]);
    assert_eq!((code, kept), (Some(0), false), "{shown}");
}

const STOPS: &str = "debugger;\nexport const a = 1;\n";

fn repairs_the_script(config: &str, args: &[&str]) {
    let project = that_ruff_fixes(config);
    let script = project.path().join("a.js");
    std::fs::write(&script, STOPS).unwrap();
    let mut git = Command::new("git");
    let added = git.args(["add", "a.js"]).current_dir(project.path());
    assert!(added.status().unwrap().success());
    let (shown, _, kept) = shown_and_kept(project.path(), args);
    let script = std::fs::read_to_string(script).unwrap();
    assert!(!script.contains("debugger"), "{args:?}: {shown}");
    assert!(shown.contains("F401"), "{args:?}: {shown}");
    assert!(kept, "{args:?}: {shown}");
}

#[test]
fn suggestions_for_staged_scripts_are_still_written() {
    for flag in ["--fix-suggestions", "--fix-dangerously"] {
        repairs_the_script("", &["lint", "--staged", flag]);
    }
}

#[test]
fn a_lint_task_with_arguments_writes_only_when_they_ask_for_it() {
    for (given, writes) in [
        ("\"--deny-warnings\"", false),
        ("\"--no-fix\"", false),
        ("\"--no-fix-only\"", false),
        ("\"--staged\"", false),
        ("\"--staged\", \"--no-fix\"", false),
        ("\"--fix\"", true),
        ("\"--fix-only\"", true),
    ] {
        let task = format!("[tasks.python]\nstep = \"lint\"\nargs = [{given}]\n");
        let project = that_ruff_fixes(&task);
        let (shown, code, kept) = shown_and_kept(project.path(), &["run", "python"]);
        assert_eq!(kept, !writes, "{given}: {shown}");
        assert_eq!(code, Some(u8::from(!writes).into()), "{given}: {shown}");
        assert!(writes || shown.contains("F401"), "{given}: {shown}");
    }
}

#[test]
fn a_lint_task_still_writes_suggestions_for_scripts() {
    for flag in ["--fix-suggestions", "--fix-dangerously"] {
        let task = format!("[tasks.scripts]\nstep = \"lint\"\nargs = [\"{flag}\"]\n");
        repairs_the_script(&task, &["run", "scripts"]);
    }
}
