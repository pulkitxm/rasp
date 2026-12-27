#![cfg(unix)]

use std::collections::BTreeMap;
use std::os::unix::process::ExitStatusExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "support/signals.rs"]
mod signals;

const NAMES: [(&str, i32); 4] = [("HUP", 1), ("INT", 2), ("QUIT", 3), ("TERM", 15)];
const STARTED_DEAF: &str = "RASP_TEST_STARTED_DEAF";

fn end_of_a_child(signal: &str) -> Option<i32> {
    Command::new("sh")
        .args(["-c", &format!("kill -{signal} $$; exit 0")])
        .status()
        .unwrap()
        .signal()
}

#[test]
fn a_test_can_send_signals_that_its_shell_ignores() {
    if std::env::var_os(STARTED_DEAF).is_some() {
        for (name, _) in NAMES {
            assert_eq!(end_of_a_child(name), None, "{name} is not ignored");
        }
        signals::are_heard();
        for (name, number) in NAMES {
            assert_eq!(end_of_a_child(name), Some(number), "{name}");
        }
        return;
    }
    let output = Command::new("sh")
        .args(["-c", "trap '' HUP INT QUIT TERM; exec \"$0\" \"$@\""])
        .arg(std::env::current_exe().unwrap())
        .args(["--exact", "a_test_can_send_signals_that_its_shell_ignores"])
        .env(STARTED_DEAF, "1")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{said}");
    assert!(said.contains("1 passed"), "{said}");
}

fn read_all(folder: &Path, texts: &mut BTreeMap<PathBuf, String>, program: Option<&Path>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            read_all(&path, texts, Some(program.unwrap_or(&path)));
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            let text = std::fs::read_to_string(&path).unwrap();
            let program = program.unwrap_or(&path).to_owned();
            texts.entry(program).or_default().push_str(&text);
        }
    }
}

#[test]
fn every_test_program_that_sends_a_signal_can_do_so_in_the_background() {
    let sends = regex::Regex::new(
        r#"-(?:HUP|INT|QUIT|TERM)\b|\bSIG(?:HUP|INT|QUIT|TERM)\b|"(?:HUP|INT|QUIT)"|\bkill (?:-\{signal\} )?\$PPID"#,
    )
    .unwrap();
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut texts = BTreeMap::new();
    read_all(&folder, &mut texts, None);
    let support = folder.join("support");
    let senders: Vec<_> = texts
        .iter()
        .filter(|(program, text)| **program != support && sends.is_match(text))
        .collect();
    assert!(senders.len() > 9, "{}", senders.len());
    let deaf: Vec<_> = senders
        .iter()
        .filter(|(_, text)| !text.contains("signals::are_heard();"))
        .map(|(program, _)| program)
        .collect();
    assert!(deaf.is_empty(), "call signals::are_heard() in {deaf:#?}");
}
