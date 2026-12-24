#![cfg(windows)]

use std::path::Path;
use std::process::Command;
use std::time::{Duration, SystemTime};

fn icacls(file: &Path, args: &[&str]) {
    let output = Command::new("icacls")
        .arg(file)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
}

fn aged(file: &Path) {
    std::fs::File::options()
        .write(true)
        .open(file)
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_hours(1))
        .unwrap();
}

#[test]
fn a_file_that_an_acl_closed_is_not_reported_clean_from_the_cache() {
    let dir = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    let files = ["a.js", "b.py", "c.md"];
    for (name, text) in files.iter().zip(["const a = 1;\n", "a = 1\n", "# A\n"]) {
        std::fs::write(dir.path().join(name), text).unwrap();
        aged(&dir.path().join(name));
    }
    let rasp = |command: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(command)
            .current_dir(dir.path())
            .env("RASP_CACHE_DIR", cache.path())
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap()
    };
    let commands: [&[&str]; 4] = [&["fmt", "--check"], &["lint"], &["check"], &["spell"]];
    std::thread::sleep(Duration::from_secs(3));
    for command in commands {
        for _ in 0..2 {
            assert_eq!(rasp(command).status.code(), Some(0), "{command:?}");
        }
    }
    for name in files {
        icacls(&dir.path().join(name), &["/deny", "*S-1-1-0:(RD)"]);
    }
    let closed: Vec<_> = commands.iter().map(|command| rasp(command)).collect();
    for name in files {
        icacls(&dir.path().join(name), &["/remove:d", "*S-1-1-0"]);
    }
    for (command, output) in commands.iter().zip(closed) {
        let said = String::from_utf8_lossy(&output.stderr).into_owned()
            + &String::from_utf8_lossy(&output.stdout);
        assert_eq!(output.status.code(), Some(2), "{command:?}: {said}");
        for name in files {
            assert!(said.contains(name), "{command:?}: {said}");
        }
    }
}
