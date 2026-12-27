#![cfg(unix)]

use std::path::Path;
use std::process::{Command, Stdio};

fn files(root: &Path, config: &Path, args: &[&str]) -> Vec<String> {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("files")
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("XDG_CONFIG_HOME", config)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let mut found: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::to_owned)
        .collect();
    found.sort();
    found
}

#[test]
fn global_ignore_files_apply_unless_turned_off() {
    let config = tempfile::tempdir().unwrap();
    let repo = tempfile::tempdir().unwrap();
    for name in ["a.txt", "b.log", "c.tmp"] {
        std::fs::write(repo.path().join(name), "").unwrap();
    }
    std::fs::create_dir_all(config.path().join("rasp")).unwrap();
    std::fs::create_dir_all(config.path().join("fd")).unwrap();
    std::fs::write(config.path().join("rasp/ignore"), "*.log\n").unwrap();
    std::fs::write(config.path().join("fd/ignore"), "*.tmp\n").unwrap();
    assert_eq!(files(repo.path(), config.path(), &[]), ["a.txt"]);
    let all = ["a.txt", "b.log", "c.tmp"];
    assert_eq!(
        files(repo.path(), config.path(), &["--no-global-ignore-file"]),
        all
    );
    assert_eq!(files(repo.path(), config.path(), &["--no-ignore"]), all);
}

#[test]
fn a_followed_link_to_a_parent_of_the_start_folder_lists_what_is_behind_it() {
    let config = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let start = dir.path().join("start");
    std::fs::create_dir_all(start.join("deep")).unwrap();
    std::fs::create_dir_all(dir.path().join("beside")).unwrap();
    std::fs::write(dir.path().join("beside/found.txt"), "").unwrap();
    std::fs::write(start.join("own.txt"), "").unwrap();
    std::os::unix::fs::symlink("..", start.join("up")).unwrap();
    std::os::unix::fs::symlink("..", start.join("deep/loop")).unwrap();
    assert_eq!(
        files(&start, config.path(), &["-L", "-t", "f"]),
        ["own.txt", "up/beside/found.txt", "up/start/own.txt",]
    );
}

#[test]
fn a_refused_batch_command_shows_how_rasp_files_is_used() {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["files", "-X", "echo", "{}", "{}"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "error: Only one placeholder allowed for batch commands\n\n\
         Usage: rasp files [OPTIONS] [pattern] [path]...\n\n\
         For more information, try '--help'.\n"
    );
}

#[test]
fn the_short_help_names_the_ignore_files_that_are_read() {
    let config = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let kinds = [".fdignore", ".gitignore", ".raspignore"];
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for name in kinds {
        std::fs::write(dir.path().join(name), format!("by{name}\n")).unwrap();
        std::fs::write(dir.path().join(format!("by{name}")), "").unwrap();
    }
    assert_eq!(files(dir.path(), config.path(), &[]), Vec::<String>::new());
    let help = files(dir.path(), config.path(), &["-h"]).join("\n");
    assert!(
        help.contains("Do not respect .(git|fd|rasp)ignore files"),
        "{help}"
    );
}

#[test]
fn the_help_names_the_ignore_files_that_are_read() {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["files", "-h"])
        .output()
        .unwrap();
    let help = String::from_utf8_lossy(&output.stdout);
    assert!(
        help.contains("Do not respect .(git|fd|rasp)ignore files"),
        "{help}"
    );
}
