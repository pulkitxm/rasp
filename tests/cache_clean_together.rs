use std::path::Path;
use std::process::{Command, Stdio};

const GONE: usize = 300;
const AT_ONCE: usize = 8;
const KINDS: [&str; 3] = ["results", "cargo-target", "ruff"];

fn clean(project: &Path, cache: &Path) -> std::process::Child {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["cache", "clean"])
        .current_dir(project)
        .env("RASP_CACHE_DIR", cache)
        .env_remove("GITHUB_ACTIONS")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

fn clean_together(tasks: bool) {
    let home = tempfile::tempdir().unwrap();
    let cache = home.path().join("cache");
    for gone in 0..GONE {
        let key = format!("{gone:016x}");
        let root = home.path().join(format!("gone-{gone}"));
        for kind in KINDS {
            let repo = cache.join(kind).join(&key);
            std::fs::create_dir_all(repo.join("tool")).unwrap();
            std::fs::write(repo.join("tool/entry"), "stored").unwrap();
            std::fs::write(repo.join("root"), root.to_str().unwrap()).unwrap();
        }
        if tasks {
            std::fs::create_dir_all(cache.join(&key)).unwrap();
            std::fs::write(cache.join(&key).join("output"), "stored").unwrap();
            std::fs::write(cache.join(format!("{key}.json")), "{}").unwrap();
        }
    }
    let projects: Vec<_> = (0..AT_ONCE)
        .map(|_| {
            let project = tempfile::tempdir().unwrap();
            std::fs::write(project.path().join("rasp.toml"), "").unwrap();
            project
        })
        .collect();
    let started: Vec<_> = projects
        .iter()
        .map(|project| clean(project.path(), &cache))
        .collect();
    for child in started {
        let output = child.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let left: Vec<_> = KINDS
        .iter()
        .map(|kind| cache.join(kind))
        .chain([cache.clone()])
        .filter_map(|folder| std::fs::read_dir(folder).ok())
        .flat_map(|folder| folder.flatten().map(|entry| entry.path()))
        .filter(|path| !KINDS.iter().any(|kind| path.ends_with(kind)))
        .filter(|path| !path.ends_with(".capped"))
        .collect();
    assert_eq!(left, Vec::<std::path::PathBuf>::new());
}

#[test]
fn projects_that_clean_the_cache_together_do_not_disturb_each_other() {
    clean_together(false);
}

#[test]
fn projects_that_clean_task_results_together_do_not_disturb_each_other() {
    clean_together(true);
}

#[test]
fn a_project_that_cleans_the_cache_leaves_what_ruff_stored_for_another() {
    let home = tempfile::tempdir().unwrap();
    let cache = home.path().join("cache");
    let other = cache.join("ruff/0000000000000001");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("root"), home.path().to_str().unwrap()).unwrap();
    std::fs::write(other.join("entry"), "stored").unwrap();
    let project = tempfile::tempdir().unwrap();
    std::fs::write(project.path().join("rasp.toml"), "").unwrap();
    let output = clean(project.path(), &cache).wait_with_output().unwrap();
    assert!(output.status.success());
    assert!(other.join("entry").exists());
}

#[cfg(unix)]
#[test]
fn what_a_stopped_clean_left_is_gone_after_the_next() {
    let home = tempfile::tempdir().unwrap();
    let cache = home.path().join("rasp");
    let left = ["", "results", "cargo-target", "ruff"]
        .map(|base| cache.join(base).join(".rasp-removed-stopped/folder/deep"));
    for left in &left {
        std::fs::create_dir_all(left).unwrap();
    }
    let project = tempfile::tempdir().unwrap();
    std::fs::write(project.path().join("rasp.toml"), "").unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["cache", "clean"])
        .current_dir(project.path())
        .env("XDG_CACHE_HOME", home.path())
        .env_remove("RASP_CACHE_DIR")
        .stdout(Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
    for left in &left {
        assert!(!left.exists(), "{}", left.display());
    }
}
