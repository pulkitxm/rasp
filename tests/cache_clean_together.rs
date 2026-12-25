use std::path::Path;
use std::process::{Command, Stdio};

const GONE: usize = 300;
const AT_ONCE: usize = 8;
const KINDS: [&str; 3] = ["results", "cargo-target", "ruff"];

fn clean(project: &Path, cache: &Path) -> std::process::Child {
    clean_with(project, cache, &[])
}

fn clean_with(project: &Path, cache: &Path, args: &[&str]) -> std::process::Child {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["cache", "clean"])
        .args(args)
        .current_dir(project)
        .env("RASP_CACHE_DIR", cache)
        .env_remove("GITHUB_ACTIONS")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

fn clean_together(tasks: bool, all: &[&str]) {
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
        .enumerate()
        .map(|(at, project)| {
            let args = if at % 2 == 0 { all } else { &[] };
            clean_with(project.path(), &cache, args)
        })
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
    clean_together(false, &[]);
}

#[test]
fn projects_that_clean_task_results_together_do_not_disturb_each_other() {
    clean_together(true, &[]);
}

#[test]
fn projects_that_clean_everything_do_not_disturb_those_that_clean_their_own() {
    clean_together(true, &["--all"]);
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

#[test]
fn a_clean_tells_that_it_removed_what_another_left() {
    let home = tempfile::tempdir().unwrap();
    let cache = home.path().join("cache");
    std::fs::create_dir_all(cache.join("results/.rasp-removed-stopped/folder")).unwrap();
    let project = tempfile::tempdir().unwrap();
    std::fs::write(project.path().join("rasp.toml"), "").unwrap();
    for told in ["removed what a stopped clean left in ", "no cache at "] {
        let output = clean(project.path(), &cache).wait_with_output().unwrap();
        let said = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "{said}");
        assert!(said.starts_with(told), "{said}");
    }
}

#[cfg(unix)]
#[test]
fn what_cannot_be_removed_is_named_after_all_else_is_gone() {
    use std::os::unix::fs::PermissionsExt as _;

    let home = tempfile::tempdir().unwrap();
    let cache = home.path().join("cache");
    let stuck = cache.join("cargo-target/.rasp-removed-stopped");
    let locked = stuck.join("folder/locked");
    std::fs::create_dir_all(&locked).unwrap();
    std::fs::write(locked.join("leaf"), "stored").unwrap();
    let gone = cache.join("results/0000000000000001");
    std::fs::create_dir_all(&gone).unwrap();
    std::fs::write(
        gone.join("root"),
        home.path().join("gone").to_str().unwrap(),
    )
    .unwrap();
    let task = cache.join("task.json");
    std::fs::write(&task, "{}").unwrap();
    let allow = |mode| {
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    allow(0o500);
    if std::fs::write(locked.join("probe"), "").is_ok() {
        return;
    }
    let project = tempfile::tempdir().unwrap();
    std::fs::write(project.path().join("rasp.toml"), "").unwrap();
    let output = clean(project.path(), &cache).wait_with_output().unwrap();
    allow(0o700);
    let said = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{said}");
    assert!(said.contains(stuck.to_str().unwrap()), "{said}");
    let told = String::from_utf8_lossy(&output.stdout);
    assert!(told.contains("removed results of"), "{told}");
    assert!(!gone.exists());
    assert!(!task.exists());
    assert!(locked.join("leaf").exists());
}

#[cfg(unix)]
#[test]
fn results_that_cannot_be_read_are_not_taken_for_none() {
    use std::os::unix::fs::PermissionsExt as _;

    let home = tempfile::tempdir().unwrap();
    let cache = home.path().join("cache");
    let results = cache.join("results");
    std::fs::create_dir_all(results.join("project")).unwrap();
    let allow = |mode| {
        std::fs::set_permissions(&results, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    allow(0o000);
    if std::fs::read_dir(&results).is_ok() {
        return;
    }
    let project = tempfile::tempdir().unwrap();
    std::fs::write(project.path().join("rasp.toml"), "").unwrap();
    let output = clean(project.path(), &cache).wait_with_output().unwrap();
    allow(0o700);
    let said = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{said}");
    assert!(said.contains(results.to_str().unwrap()), "{said}");
}
