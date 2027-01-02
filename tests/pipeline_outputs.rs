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

const BUNDLE: &str = "[tasks.build]\nrun = \"sh mk.sh\"\ninputs = [\"mk.sh\", \"name\", \"*.js\"]\noutputs = [\"dist/**\"]\n\n[tasks.pack]\nrun = \"ls dist\"\ndeps = [\"build\"]\ninputs = [\"mk.sh\"]\n";

fn bundles(script: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in [
        ("rasp.toml", BUNDLE),
        ("mk.sh", script),
        ("a.js", "1\n"),
        ("b.js", "2\n"),
    ] {
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    dir
}

const BUILDS: &str = "rm -rf dist\nmkdir -p dist/$(cat name)\ncp $(cat name) dist/$(cat name)/\nln -s $(cat name) dist/to-$(cat name)\n";
const ADDS: &str = "mkdir -p dist/$(cat name)\ncp $(cat name) dist/$(cat name)/\n";

fn build(dir: &Path, name: &str) -> String {
    std::fs::write(dir.join("name"), name).unwrap();
    run(dir, &["run", "build"])
}

#[test]
fn a_cached_build_takes_away_what_the_last_build_made() {
    let dir = bundles(BUILDS);
    let root = dir.path();
    drop(build(root, "a.js"));
    drop(build(root, "b.js"));
    std::fs::write(root.join("name"), "a.js").unwrap();
    let said = run(root, &["run", "pack"]);
    assert!(said.contains("build cached"), "{said}");
    assert!(said.contains("a.js"), "{said}");
    assert!(!said.contains("b.js"), "{said}");
    assert!(!root.join("dist/b.js").exists());
    assert!(!root.join("dist/to-b.js").is_symlink());
    let said = build(root, "b.js");
    assert!(said.contains("build cached"), "{said}");
    assert!(!root.join("dist/a.js").exists(), "after a cached one");
    assert!(root.join("dist/b.js/b.js").exists());
}

#[test]
fn a_cached_build_keeps_what_the_last_build_did_not_make() {
    let dir = bundles(ADDS);
    let root = dir.path();
    std::fs::create_dir_all(root.join("dist/b.js")).unwrap();
    drop(build(root, "a.js"));
    std::fs::write(root.join("dist/mine"), "mine").unwrap();
    drop(build(root, "b.js"));
    std::fs::write(root.join("dist/b.js/late"), "mine").unwrap();
    let said = build(root, "a.js");
    assert!(said.contains("build cached"), "{said}");
    assert!(!root.join("dist/b.js/b.js").exists(), "made by the build");
    assert!(root.join("dist/mine").exists(), "there before the build");
    assert!(root.join("dist/b.js/late").exists(), "there after it");

    drop(build(root, "b.js"));
    std::fs::write(root.join("dist/b.js/b.js"), "edited\n").unwrap();
    drop(build(root, "a.js"));
    assert!(root.join("dist/b.js/b.js").exists(), "edited by hand");
}

#[test]
fn a_cached_build_keeps_what_another_task_writes_in_its_folder() {
    let dir = bundles(ADDS);
    let root = dir.path();
    let config = format!(
        "{BUNDLE}\n[tasks.extra]\nrun = \"echo 1 > dist/extra\"\ninputs = [\"mk.sh\"]\noutputs = [\"dist/extra\"]\ndeps = [\"build\"]\n"
    );
    std::fs::write(root.join("rasp.toml"), config).unwrap();
    for name in ["a.js", "b.js", "a.js", "b.js"] {
        std::fs::write(root.join("name"), name).unwrap();
        let said = run(root, &["run", "extra"]);
        assert!(root.join("dist/extra").exists(), "{said}");
    }
}

#[test]
fn records_without_a_note_of_what_was_made_are_still_used() {
    let dir = bundles(BUILDS);
    let root = dir.path();
    drop(build(root, "a.js"));
    drop(build(root, "b.js"));
    drop(std::fs::remove_dir_all(root.join(".rasp/cache/made")));
    let said = build(root, "a.js");
    assert!(said.contains("build cached"), "{said}");
    assert!(root.join("dist/a.js/a.js").exists());
    assert!(
        root.join("dist/b.js/b.js").exists(),
        "nobody knows its maker"
    );
}

#[test]
fn names_of_outputs_come_back_as_they_were() {
    let dir = project(
        r"mkdir -p dist && echo 1 > dist/x\\y.js && mkdir dist/x && echo 2 > dist/x/y.js",
        "dist/**",
    );
    let dist = dir.path().join("dist");
    cached_after(dir.path(), || std::fs::remove_dir_all(&dist).unwrap());
    let read = |name: &str| std::fs::read_to_string(dist.join(name)).unwrap();
    assert_eq!(read(r"x\y.js"), "1\n");
    assert_eq!(read("x/y.js"), "2\n");
}

#[cfg(target_os = "linux")]
#[test]
fn an_output_whose_name_is_no_text_is_not_cached() {
    let dir = project(
        r#"mkdir -p dist && echo 1 > "dist/$(printf "a\377")""#,
        "dist/**",
    );
    for _ in 0..2 {
        let said = run(dir.path(), &["run", "make"]);
        assert!(!said.contains("make cached"), "{said}");
        assert!(said.contains("is not valid UTF-8"), "{said}");
    }
}
