#![cfg(unix)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use rasp_write::Start as _;

const TARGET: &str = "RASP_WRITE_TARGET";
const SIZE: &str = "RASP_WRITE_SIZE";
const BLOCK: usize = 512;

#[test]
#[ignore = "the tests below start it with a limit"]
fn write_the_target() {
    let path = PathBuf::from(std::env::var_os(TARGET).unwrap());
    let size = std::env::var(SIZE).unwrap().parse().unwrap();
    let read = fs::read(&path).ok();
    let written = match read {
        Some(read) => rasp_write::update(&path, read, new_text(size)),
        None => rasp_write::replace(&path, new_text(size)),
    };
    std::process::exit(match written {
        Ok(()) => 0,
        Err(_) => 3,
    });
}

fn new_text(size: usize) -> String {
    "new\n".repeat(size.div_ceil(4))
}

fn replace_below(setup: &str, path: &Path, size: usize) -> bool {
    let code = Command::new("sh")
        .args(["-c", &format!("{setup} exec \"$0\" \"$@\"")])
        .arg(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "write_the_target", "--nocapture"])
        .env(TARGET, path)
        .env(SIZE, size.to_string())
        .capture()
        .unwrap()
        .status
        .code();
    assert!(matches!(code, Some(0 | 3)), "{code:?}");
    code == Some(0)
}

fn names(directory: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn a_write_that_fails_at_any_block_leaves_the_old_text() {
    let old = "old text\n".repeat(200);
    let blocks = 12;
    let mut outcomes = Vec::new();
    for limit in 0..=blocks {
        for (before, is_linked) in [(Some(&old), false), (Some(&old), true), (None, false)] {
            let directory = tempfile::tempdir().unwrap();
            let elsewhere = tempfile::tempdir_in(directory.path().parent().unwrap()).unwrap();
            let path = directory.path().join("a.txt");
            let link = elsewhere.path().join("link.txt");
            if let Some(before) = before {
                fs::write(&path, before).unwrap();
            }
            if is_linked {
                fs::hard_link(&path, &link).unwrap();
            }
            let trap = if is_linked { "" } else { "trap '' XFSZ;" };
            let setup = format!("{trap} ulimit -f {limit};");
            let replaced = replace_below(&setup, &path, blocks * BLOCK);
            let expected = if replaced {
                Some(new_text(blocks * BLOCK))
            } else {
                before.cloned()
            };
            assert!(
                fs::read_to_string(&path).ok() == expected,
                "replaced: {replaced}, with a limit of {limit} blocks"
            );
            if is_linked {
                assert!(
                    fs::read_to_string(&link).ok() == expected,
                    "the link differs"
                );
            }
            let left: &[&str] = if expected.is_some() { &["a.txt"] } else { &[] };
            assert_eq!(names(directory.path()), left);
            outcomes.push(replaced);
        }
    }
    assert!(outcomes.contains(&true) && outcomes.contains(&false));
}

#[cfg(target_os = "linux")]
#[test]
fn a_kill_at_any_moment_leaves_the_old_or_the_new_text() {
    use std::time::Duration;

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("a.txt");
    let old = "old text\n".repeat(100_000);
    let size = 4_000_000;
    let new = new_text(size);
    for delay in 0..40 {
        fs::write(&path, &old).unwrap();
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "write_the_target"])
            .env(TARGET, &path)
            .env(SIZE, size.to_string())
            .stdout(std::process::Stdio::null())
            .start()
            .unwrap();
        std::thread::sleep(Duration::from_micros(delay * 250));
        child.kill().unwrap();
        child.wait().unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text == old || text == new, "{} bytes", text.len());
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_kill_in_the_middle_of_a_write_keeps_the_old_text_of_a_file_with_links() {
    use std::process::{Child, Stdio};
    use std::time::Instant;

    const STEPS: u32 = 60;

    let old = "old text\n".repeat(100_000);
    for (size, always_caught) in [(8_000_000, true), (4_000, false)] {
        let new = new_text(size);
        let start = || -> (tempfile::TempDir, Child) {
            let directory = tempfile::tempdir().unwrap();
            let path = directory.path().join("a.txt");
            fs::write(&path, &old).unwrap();
            fs::hard_link(&path, directory.path().join("b.txt")).unwrap();
            let child = Command::new(std::env::current_exe().unwrap())
                .args(["--ignored", "--exact", "write_the_target"])
                .env(TARGET, &path)
                .env(SIZE, size.to_string())
                .stdout(Stdio::null())
                .start()
                .unwrap();
            (directory, child)
        };
        let started = Instant::now();
        let (_directory, mut child) = start();
        assert!(child.wait().unwrap().success());
        let whole = started.elapsed();
        let mut half_written = 0;
        for step in (0..STEPS).cycle().take(10 * STEPS as usize) {
            let (directory, mut child) = start();
            std::thread::sleep(whole * step / STEPS);
            child.kill().unwrap();
            child.wait().unwrap();
            let text = fs::read_to_string(directory.path().join("a.txt")).unwrap();
            assert!(fs::read_to_string(directory.path().join("b.txt")).unwrap() == text);
            if text != old && text != new {
                half_written += 1;
                assert!(
                    names(directory.path())
                        .iter()
                        .filter(|name| name.starts_with(".rasp-"))
                        .any(|name| {
                            fs::read_to_string(directory.path().join(name)).unwrap() == old
                        }),
                    "{} bytes and no copy of the old text",
                    text.len()
                );
            }
            if (half_written > 0 || !always_caught) && step + 1 == STEPS {
                break;
            }
        }
        assert!(
            half_written > 0 || !always_caught,
            "no kill landed in the middle of a write"
        );
    }
}
