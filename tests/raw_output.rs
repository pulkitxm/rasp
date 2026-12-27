#![cfg(unix)]

use std::path::Path;
use std::process::{Command, Output};

fn rasp(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env("RASP_NO_DAEMON", "1")
        .env_remove("GITHUB_ACTIONS")
        .current_dir(root)
        .output()
        .unwrap()
}

#[test]
fn names_and_lines_of_a_project_reach_the_terminal_without_control_characters() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(
        root.join("a\u{1b}[31m.txt"),
        "red \u{1b}[31m\u{9b}2J end  \n",
    )
    .unwrap();
    std::fs::write(root.join("b\u{1b}[31m.json"), "{\"a\":1}\n").unwrap();
    std::fs::write(root.join("c\u{1b}[31m.json"), "{\"a\":\n").unwrap();
    let java = format!(
        "class D {{ int x = - /* \u{1b}[31m{} */ 1; }}\n",
        "a".repeat(200)
    );
    std::fs::write(root.join("d.java"), java).unwrap();
    for (args, named) in [
        (&["check"][..], "a\\x1B[31m.txt"),
        (&["check", "--format", "compact"], "a\\x1B[31m.txt"),
        (&["fmt", "--check"], "b\\x1B[31m.json"),
        (&["fmt", "--check"], "c\\x1B[31m.json"),
        (&["fmt", "--check"], "expected `/* [31maaa"),
    ] {
        let output = rasp(root, args);
        let shown = [output.stdout, output.stderr].concat();
        let shown = String::from_utf8_lossy(&shown);
        assert!(shown.contains(named), "{args:?}: {shown}");
        assert!(!shown.contains(['\u{1b}', '\u{9b}']), "{args:?}: {shown:?}");
        assert!(!shown.contains(&"a".repeat(50)), "{args:?}: {shown}");
    }
}
