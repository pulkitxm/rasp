use std::path::Path;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicBool, Ordering};

const RUNS: usize = 12;
const CLEANERS: usize = 2;
const DEBUG_BUILD: &str = "warning: Detected debug build without --no-cache.";

struct Stop<'a>(&'a AtomicBool);

impl Drop for Stop<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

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
        let stop = Stop(&done);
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
        drop(stop);
        failed.extend(
            cleaners
                .into_iter()
                .filter_map(|cleaner| cleaner.join().unwrap()),
        );
        failed
    });
    assert!(failed.is_empty(), "{failed:#?}");
    assert!(!project.path().join(".ruff_cache").exists());
}

#[test]
fn a_cache_that_cannot_be_written_loses_no_finding() {
    let project = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    std::fs::write(project.path().join("rasp.toml"), "").unwrap();
    std::fs::write(project.path().join("bad.py"), "import os\n").unwrap();
    let first = rasp(project.path(), cache.path(), &["lint", "bad.py"]);
    assert_eq!(first.status.code(), Some(1), "{first:?}");
    let stored: Vec<_> = std::fs::read_dir(cache.path().join("ruff"))
        .unwrap()
        .flat_map(|folder| std::fs::read_dir(folder.unwrap().path()).unwrap())
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_dir())
        .collect();
    assert_ne!(stored, Vec::<std::path::PathBuf>::new());
    for folder in stored {
        std::fs::remove_dir_all(&folder).unwrap();
        std::fs::write(&folder, "").unwrap();
    }
    std::fs::write(project.path().join("bad.py"), "import os\n\nA = 1\n").unwrap();
    let output = rasp(project.path(), cache.path(), &["lint", "bad.py"]);
    let said = String::from_utf8_lossy(&output.stdout);
    let complained = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{said}{complained}");
    assert!(said.contains("F401"), "{said}{complained}");
    assert!(
        complained.contains("Failed to initialize cache at"),
        "{complained}"
    );
    if cfg!(unix) {
        assert!(
            complained.contains("Failed to write the cache"),
            "{complained}"
        );
    }
}

#[test]
fn a_cache_that_is_no_folder_puts_nothing_in_the_project() {
    let project = tempfile::tempdir().unwrap();
    let cache = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(project.path().join("rasp.toml"), "").unwrap();
    std::fs::write(project.path().join("bad.py"), "import os\n").unwrap();
    for args in [["lint", "bad.py"], ["fmt", "bad.py"]] {
        let output = rasp(project.path(), cache.path(), &args);
        let said = String::from_utf8_lossy(&output.stdout);
        let lints = args[0] == "lint";
        assert_eq!(output.status.code(), Some(i32::from(lints)), "{output:?}");
        assert_eq!(said.contains("F401"), lints, "{output:?}");
        assert!(!project.path().join(".ruff_cache").exists(), "{output:?}");
    }
}

#[test]
fn a_cache_in_the_project_is_not_checked() {
    let project = tempfile::tempdir().unwrap();
    let cache = project.path().join("own/cache");
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::write(project.path().join("rasp.toml"), "").unwrap();
    std::fs::write(project.path().join("good.py"), "VALUE = 1\n").unwrap();
    std::fs::write(cache.join(".gitignore"), "").unwrap();
    std::fs::write(cache.join("left.py"), "import os\nx  =  1\n").unwrap();
    for args in [&["lint"][..], &["fmt", "--check"]] {
        for shown in [Path::new("own/cache"), &cache] {
            let output = rasp(project.path(), shown, args);
            let said = String::from_utf8_lossy(&output.stdout);
            assert_eq!(output.status.code(), Some(0), "{args:?} {output:?}");
            assert!(!said.contains("left.py"), "{args:?} {output:?}");
        }
    }
}
