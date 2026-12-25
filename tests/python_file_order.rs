use std::fmt::Write as _;
use std::path::Path;
use std::process::{Command, Output};
use std::time::Duration;

const FILES: usize = 40;
const SETTLED: Duration = Duration::from_millis(2300);

fn rasp(root: &Path, cache: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_CACHE_DIR", cache)
        .env("RAYON_NUM_THREADS", "4")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn numbers(text: &[u8], before: &str) -> Vec<usize> {
    let mut found: Vec<usize> = String::from_utf8_lossy(text)
        .lines()
        .filter_map(|line| {
            let (_, rest) = line.split_once(before)?;
            rest.get(..2)?.parse().ok()
        })
        .collect();
    found.dedup();
    found
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for at in 0..FILES {
        let mut text = "import os  # noqa: wrong words\n".to_owned();
        for line in 0..at * 7919 % FILES * 20 {
            writeln!(text, "value_{line}  = {line}").unwrap();
        }
        std::fs::write(dir.path().join(format!("file_{at:02}.py")), text).unwrap();
    }
    dir
}

#[test]
fn warnings_and_findings_follow_the_order_of_the_files() {
    let dir = project();
    let cache = tempfile::tempdir().unwrap();
    let every: Vec<usize> = (0..FILES).collect();
    std::thread::sleep(SETTLED);
    for run in ["first", "repeated"] {
        let output = rasp(
            dir.path(),
            cache.path(),
            &["lint", "--output-format", "concise"],
        );
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            numbers(&output.stderr, "directive on file_"),
            every,
            "{run}: {errors}"
        );
        assert_eq!(numbers(&output.stdout, "file_"), every, "{run}: {errors}");
        assert_eq!(output.status.code(), Some(1), "{run}: {errors}");
    }
}

#[test]
fn files_to_format_follow_the_order_of_the_files() {
    let dir = project();
    let cache = tempfile::tempdir().unwrap();
    let every: Vec<usize> = (0..FILES).filter(|at| at * 7919 % FILES > 0).collect();
    let output = rasp(dir.path(), cache.path(), &["fmt", "--check"]);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(numbers(&output.stdout, "file_"), every, "{errors}");
    assert_eq!(output.status.code(), Some(1), "{errors}");
}
