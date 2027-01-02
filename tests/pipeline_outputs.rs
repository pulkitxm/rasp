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

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git").args(args).current_dir(dir).status();
    assert!(status.unwrap().success(), "git {args:?}");
}

#[test]
fn a_file_by_hand_among_the_outputs_is_never_put_back() {
    for (is_ignored, is_tracked) in [(false, true), (true, true), (true, false)] {
        let dir = project(
            "mkdir -p docs && cat a docs/guide.md > docs/all.md",
            "docs/**",
        );
        let root = dir.path();
        let (guide, all) = (root.join("docs/guide.md"), root.join("docs/all.md"));
        let read = |path: &Path| std::fs::read_to_string(path).unwrap();
        git(root, &["init", "-q"]);
        let ignored = if is_ignored { "docs/all.md\n" } else { "" };
        std::fs::write(root.join(".gitignore"), format!(".rasp\n{ignored}")).unwrap();
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::write(&guide, "old\n").unwrap();
        if is_tracked {
            git(root, &["add", "docs/guide.md"]);
        }
        cached_after(root, || std::fs::remove_file(&all).unwrap());
        assert_eq!(read(&all), "oneold\n");
        for text in ["new\n", "newer\n"] {
            std::fs::write(&guide, text).unwrap();
            let planned = run(root, &["plan", "make"]);
            assert!(planned.contains("make  run "), "{planned}");
            let said = run(root, &["run", "make"]);
            assert!(!said.contains("make cached"), "{said}");
            assert_eq!(read(&guide), text, "{said}");
            assert_eq!(read(&all), format!("one{text}"), "{said}");
            let again = run(root, &["run", "make"]);
            assert!(again.contains("make cached"), "{again}");
        }
        std::fs::remove_file(&guide).unwrap();
        let said = run(root, &["run", "make"]);
        assert_eq!(said.contains("make cached"), !is_tracked, "{said}");
        assert_eq!(guide.exists(), !is_tracked, "{said}");
    }
}

#[test]
fn an_output_that_git_ignores_comes_back_though_the_last_run_left_it() {
    let dir = project(
        "mkdir -p dist && cat a > dist/a && test -f dist/b || echo b > dist/b",
        "dist/**",
    );
    let root = dir.path();
    git(root, &["init", "-q"]);
    std::fs::write(root.join(".gitignore"), "dist\n.rasp\n").unwrap();
    drop(run(root, &["run", "make"]));
    std::fs::write(root.join("a"), "two").unwrap();
    cached_after(root, || {
        std::fs::remove_dir_all(root.join("dist")).unwrap();
    });
    assert!(root.join("dist/b").is_file());
}
