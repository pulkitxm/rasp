#![cfg(any(windows, target_os = "macos"))]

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

fn write(dir: &Path, name: &str, text: &str) {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn text(dir: &Path, name: &str) -> String {
    std::fs::read_to_string(dir.join(name)).unwrap()
}

fn project(script: &str, outputs: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let config =
        format!("[tasks.make]\nrun = '{script}'\ninputs = [\"a\"]\noutputs = [\"{outputs}\"]\n");
    write(dir.path(), "rasp.toml", &config);
    write(dir.path(), "a", "one");
    dir
}

#[test]
fn a_file_under_another_spelling_of_its_name_is_not_overwritten() {
    let names = if cfg!(windows) {
        vec![("src/hand", "src/Hand")]
    } else {
        vec![
            ("src/hand", "src/Hand"),
            ("src/caf\u{e9}", "src/cafe\u{301}"),
        ]
    };
    for (before, after) in names {
        let dir = project("cp a src/made", "src/**");
        let dir = dir.path();
        write(dir, before, "first");
        if !dir.join(after).exists() {
            continue;
        }
        let out = Command::new("git")
            .args(["init", "-q"])
            .current_dir(dir)
            .output();
        assert!(out.unwrap().status.success());
        drop(run(dir, &["run", "make"]));
        std::fs::rename(dir.join(before), dir.join("aside")).unwrap();
        std::fs::rename(dir.join("aside"), dir.join(after)).unwrap();
        std::fs::write(dir.join(after), "second").unwrap();
        let shown = run(dir, &["run", "make"]);
        assert!(!shown.contains("make cached"), "{shown}");
        assert!(shown.contains("has changed and git does not"), "{shown}");
        assert_eq!(text(dir, after), "second", "{shown}");
    }
}

#[cfg(windows)]
mod links {
    use super::{project, run, text, write};
    use std::path::Path;
    use std::process::Command;

    fn junction(target: &Path, link: &Path) {
        let made = Command::new("cmd")
            .args(["/d", "/c", "mklink", "/J"])
            .args([link, target])
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
    }

    fn folder_link(target: &Path, link: &Path) {
        std::os::windows::fs::symlink_dir(target, link).unwrap();
    }

    fn file_link(target: &Path, link: &Path) {
        std::os::windows::fs::symlink_file(target, link).unwrap();
    }

    type Link = fn(&Path, &Path);

    #[test]
    fn a_result_from_the_cache_is_never_written_through_a_link() {
        let cases: [(&str, &str, Link); 5] = [
            ("dist/lib", "src", junction),
            ("dist/lib", "src", folder_link),
            ("dist", "src", junction),
            ("dist", "src", folder_link),
            ("dist/app", "src/app", file_link),
        ];
        for (name, target, link) in cases {
            let dir = project(
                "mkdir -p dist/lib && echo new > dist/app && echo new > dist/lib/app",
                "dist/**",
            );
            let dir = dir.path();
            write(dir, "src/app", "old");
            let first = run(dir, &["run", "make"]);
            assert!(!first.contains("make cached"), "{first}");
            write(dir, "rasp.toml", &(text(dir, "rasp.toml") + "\n"));
            drop(run(dir, &["run", "make"]));
            let path = dir.join(name);
            if path.is_dir() {
                std::fs::remove_dir_all(&path).unwrap();
            } else {
                std::fs::remove_file(&path).unwrap();
            }
            link(&dir.join(target), &path);
            let plan = run(dir, &["plan", "make"]);
            assert!(plan.contains("is a link now"), "{name}: {plan}");
            assert_eq!(text(dir, "src/app"), "old", "{name}: {plan}");
            let second = run(dir, &["run", "make"]);
            assert!(!second.contains("make cached"), "{name}: {second}");
            assert!(
                second.contains("is a link now, so the stored result is not put back"),
                "{name}: {second}"
            );
            assert!(path.is_symlink(), "{name}: {second}");
        }
    }

    #[test]
    fn outputs_behind_a_link_are_not_stored() {
        for outputs in ["dist/**", "dist", "dist/app"] {
            for link in [junction, folder_link] {
                let dir = project("echo new > dist/app", outputs);
                let dir = dir.path();
                std::fs::create_dir_all(dir.join("elsewhere")).unwrap();
                link(&dir.join("elsewhere"), &dir.join("dist"));
                for _ in 0..2 {
                    let shown = run(dir, &["run", "make"]);
                    assert!(!shown.contains("make cached"), "{outputs}: {shown}");
                    assert!(
                        shown.contains("dist is a link, and rasp does not store"),
                        "{outputs}: {shown}"
                    );
                }
            }
        }
    }
}
