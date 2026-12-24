use std::path::Path;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicBool, Ordering};

const RUNS: usize = 12;
const CLEANERS: usize = 2;
const DEBUG_BUILD: &str = "warning: Detected debug build without --no-cache.";

fn rasp(project: &Path, cache: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(project)
        .env("RASP_CACHE_DIR", cache)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

#[test]
fn python_is_checked_while_the_cache_is_cleaned() {
    let project = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    std::fs::write(project.path().join("rasp.toml"), "").unwrap();
    let done = AtomicBool::new(false);
    let failed = std::thread::scope(|scope| {
        let cleaners: Vec<_> = (0..CLEANERS)
            .map(|_| {
                scope.spawn(|| {
                    while !done.load(Ordering::Relaxed) {
                        let output = rasp(project.path(), cache.path(), &["cache", "clean"]);
                        if !output.status.success() {
                            return Some(output);
                        }
                    }
                    None
                })
            })
            .collect();
        let mut failed: Vec<_> = (0..RUNS)
            .filter_map(|run| {
                std::fs::write(
                    project.path().join("bad.py"),
                    format!("import os\n\nVALUE = {run}\n"),
                )
                .unwrap();
                let output = rasp(project.path(), cache.path(), &["lint", "bad.py"]);
                let said = String::from_utf8_lossy(&output.stdout);
                let complained = String::from_utf8_lossy(&output.stderr)
                    .lines()
                    .any(|line| line != DEBUG_BUILD);
                let right = output.status.code() == Some(1) && said.contains("F401") && !complained;
                (!right).then_some(output)
            })
            .collect();
        done.store(true, Ordering::Relaxed);
        failed.extend(
            cleaners
                .into_iter()
                .filter_map(|cleaner| cleaner.join().unwrap()),
        );
        failed
    });
    assert!(failed.is_empty(), "{failed:#?}");
}
