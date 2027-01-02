#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::Command;

fn run(dir: &Path, args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_STEP_SUMMARY")
        .env_remove("RASP_CACHE_DIR")
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
}

fn project(script: &str, outputs: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a"), "one").unwrap();
    std::fs::write(
        dir.path().join("rasp.toml"),
        format!("[tasks.make]\nrun = '{script}'\ninputs = [\"a\"]\noutputs = [\"{outputs}\"]\n"),
    )
    .unwrap();
    dir
}

fn cached_after(dir: &Path, change: impl FnOnce()) {
    let first = run(dir, &["run", "make"]);
    assert!(!first.contains("make cached"), "{first}");
    change();
    let second = run(dir, &["run", "make"]);
    assert!(second.contains("make cached"), "{second}");
}

fn mode(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn a_program_from_the_cache_can_still_be_run() {
    let dir = project(
        "mkdir -p dist && echo hi > dist/cli && chmod 755 dist/cli",
        "dist/**",
    );
    let cli = dir.path().join("dist/cli");
    cached_after(dir.path(), || {
        std::fs::remove_dir_all(dir.path().join("dist")).unwrap();
    });
    assert_eq!(mode(&cli), 0o755, "written anew");
    std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o644)).unwrap();
    let again = run(dir.path(), &["run", "make"]);
    assert!(again.contains("make cached"), "{again}");
    assert_eq!(mode(&cli), 0o755, "with the same content");
}

#[test]
fn links_and_empty_folders_come_back_as_they_were() {
    let dir = project(
        "mkdir -p dist/real dist/empty && echo hi > dist/real/a && ln -s real dist/folder && ln -s real/a dist/file && ln -s gone dist/dangling",
        "dist/**",
    );
    let dist = dir.path().join("dist");
    cached_after(dir.path(), || std::fs::remove_dir_all(&dist).unwrap());
    let leads_to = |name: &str| std::fs::read_link(dist.join(name)).unwrap();
    assert_eq!(leads_to("folder"), Path::new("real"), "folder");
    assert_eq!(leads_to("file"), Path::new("real/a"), "file");
    assert_eq!(leads_to("dangling"), Path::new("gone"), "dangling");
    assert_eq!(
        std::fs::read_to_string(dist.join("folder/a")).unwrap(),
        "hi\n",
        "through the link"
    );
    assert!(dist.join("empty").is_dir(), "an empty folder");
}

#[test]
fn an_output_named_with_a_slash_or_a_star_comes_back() {
    for outputs in ["dist", "dist/", "./dist/", "d*t", "**/deep"] {
        let dir = project("mkdir -p dist/deep && echo hi > dist/deep/a", outputs);
        cached_after(dir.path(), || {
            std::fs::remove_dir_all(dir.path().join("dist")).unwrap();
        });
        assert!(dir.path().join("dist/deep/a").is_file(), "{outputs}");
    }
}

fn runs_again_after(dir: &Path, name: &str, target: &str) {
    let first = run(dir, &["run", "make"]);
    assert!(!first.contains("make cached"), "{first}");
    let path = dir.join(name);
    if path.is_dir() {
        std::fs::remove_dir_all(&path).unwrap();
    } else {
        std::fs::remove_file(&path).unwrap();
    }
    std::os::unix::fs::symlink(target, &path).unwrap();
    let second = run(dir, &["run", "make"]);
    assert!(!second.contains("make cached"), "{second}");
    let reason = format!("{name} is a link now, so the stored result is not put back");
    assert!(second.contains(&reason), "{second}");
}

#[test]
fn a_result_from_the_cache_is_never_written_through_a_link() {
    for (name, target) in [
        ("dist/app", "../src/app"),
        ("dist/lib", "../src"),
        ("dist/empty", "../src"),
        ("dist/links", "../src"),
        ("dist", "src"),
    ] {
        let dir = project(
            "rm -rf dist && mkdir -p dist/lib dist/empty dist/links && echo new > dist/app && echo new > dist/lib/app && ln -s ../app dist/links/to",
            "dist/**",
        );
        let (src, dist) = (dir.path().join("src"), dir.path().join("dist"));
        std::fs::create_dir(&src).unwrap();
        std::fs::write(src.join("app"), "old\n").unwrap();
        std::fs::set_permissions(src.join("app"), std::fs::Permissions::from_mode(0o600)).unwrap();
        runs_again_after(dir.path(), name, target);
        let found: Vec<_> = std::fs::read_dir(&src)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(found, ["app"], "{name}");
        let kept = std::fs::read_to_string(src.join("app")).unwrap();
        assert_eq!(kept, "old\n", "{name}");
        assert_eq!(mode(&src.join("app")), 0o600, "{name}");
        for file in ["app", "lib/app", "links/to"] {
            let made = std::fs::read_to_string(dist.join(file)).unwrap();
            assert_eq!(made, "new\n", "{name}: {file}");
        }
        let third = run(dir.path(), &["run", "make"]);
        assert!(third.contains("make cached"), "{name}: {third}");
    }
}

#[test]
fn a_link_made_on_purpose_stays_where_it_is() {
    let dir = project("mkdir -p dist && echo new > dist/app", "dist/**");
    let other = tempfile::tempdir().unwrap();
    std::fs::write(other.path().join("kept"), "mine").unwrap();
    runs_again_after(dir.path(), "dist", other.path().to_str().unwrap());
    let leads_to = std::fs::read_link(dir.path().join("dist")).unwrap();
    assert_eq!(leads_to, other.path());
    for (name, text) in [("kept", "mine"), ("app", "new\n")] {
        let found = std::fs::read_to_string(other.path().join(name)).unwrap();
        assert_eq!(found, text, "{name}");
    }
}

#[test]
fn a_changed_file_that_git_sees_is_not_overwritten() {
    let dir = project("cp a src/made", "src/**");
    let (hand, made) = (dir.path().join("src/hand"), dir.path().join("src/made"));
    std::fs::create_dir(dir.path().join(".git")).unwrap();
    std::fs::create_dir(dir.path().join("src")).unwrap();
    std::fs::write(&hand, "first").unwrap();
    cached_after(dir.path(), || std::fs::remove_file(&made).unwrap());
    assert_eq!(std::fs::read_to_string(&made).unwrap(), "one");
    std::fs::write(&hand, "edited").unwrap();
    let after = run(dir.path(), &["run", "make"]);
    assert!(!after.contains("make cached"), "{after}");
    assert!(
        after.contains("src/hand has changed and git does not ignore it"),
        "{after}"
    );
    assert_eq!(std::fs::read_to_string(&hand).unwrap(), "edited");
    let again = run(dir.path(), &["run", "make"]);
    assert!(again.contains("make cached"), "{again}");
    assert_eq!(std::fs::read_to_string(&hand).unwrap(), "edited");
}

#[test]
fn an_older_result_still_comes_back_over_files_that_git_ignores() {
    let dir = project("mkdir -p dist && cp a dist/app", "dist/**");
    std::fs::create_dir(dir.path().join(".git")).unwrap();
    std::fs::write(dir.path().join(".gitignore"), "dist/\n").unwrap();
    for (text, is_cached) in [("one", false), ("two", false), ("one", true), ("two", true)] {
        std::fs::write(dir.path().join("a"), text).unwrap();
        let shown = run(dir.path(), &["run", "make"]);
        assert_eq!(shown.contains("make cached"), is_cached, "{shown}");
        let app = std::fs::read_to_string(dir.path().join("dist/app")).unwrap();
        assert_eq!(app, text, "{shown}");
    }
}

#[test]
fn new_files_stay_when_a_result_comes_back() {
    let dir = project("mkdir -p src && cp a src/made", "src/**");
    std::fs::create_dir(dir.path().join(".git")).unwrap();
    let new = dir.path().join("src/deep/new");
    cached_after(dir.path(), || {
        std::fs::remove_file(dir.path().join("src/made")).unwrap();
        std::fs::create_dir(dir.path().join("src/deep")).unwrap();
        std::fs::write(&new, "mine").unwrap();
    });
    assert!(dir.path().join("src/made").is_file());
    assert_eq!(std::fs::read_to_string(&new).unwrap(), "mine");
}

#[test]
fn another_branch_with_its_generated_files_is_still_cached() {
    let dir = project("mkdir -p src && cp a src/made", "src/**");
    std::fs::create_dir(dir.path().join(".git")).unwrap();
    for (text, is_cached) in [("one", false), ("two", false), ("one", true), ("two", true)] {
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        for name in ["a", "src/made"] {
            std::fs::write(dir.path().join(name), text).unwrap();
        }
        let shown = run(dir.path(), &["run", "make"]);
        assert_eq!(shown.contains("make cached"), is_cached, "{shown}");
    }
}
