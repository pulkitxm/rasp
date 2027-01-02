#![cfg(unix)]

use std::path::Path;
use std::process::{Command, Output};

const SCRIPT: &str =
    "echo ran >> times && test ! -e broken && mkdir -p dist && cp a dist/one && cp a dist/two";

fn run(dir: &Path) -> (Output, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["run", "make"])
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_STEP_SUMMARY")
        .env_remove("RASP_CACHE_DIR")
        .output()
        .unwrap();
    let said = [&out.stdout[..], &out.stderr[..]].concat();
    (out, String::from_utf8_lossy(&said).into_owned())
}

fn passes(dir: &Path) -> String {
    let (out, said) = run(dir);
    assert!(out.status.success(), "{said}");
    said
}

fn times(dir: &Path) -> usize {
    let times = std::fs::read_to_string(dir.join("times")).unwrap();
    times.lines().count()
}

fn stored() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a"), "one\n").unwrap();
    std::fs::write(
        dir.path().join("rasp.toml"),
        format!(
            "[tasks.make]\nrun = '{SCRIPT}'\ninputs = [\"a\"]\noutputs = [\"dist/one\", \"dist/two\"]\n"
        ),
    )
    .unwrap();
    drop(passes(dir.path()));
    drop(passes(dir.path()));
    assert_eq!(times(dir.path()), 1, "the second run comes from the cache");
    dir
}

fn damage_every_record(dir: &Path, damaged: impl Fn(&[u8]) -> Vec<u8>) {
    let mut records = 0;
    for entry in std::fs::read_dir(dir.join(".rasp/cache/runs")).unwrap() {
        let path = entry.unwrap().path();
        let whole = std::fs::read(&path).unwrap();
        std::fs::write(&path, damaged(&whole)).unwrap();
        records += 1;
    }
    assert!(records > 0);
}

#[test]
fn a_task_runs_again_when_its_stored_outputs_are_gone() {
    let dir = stored();
    std::fs::remove_dir_all(dir.path().join(".rasp/cache/outputs")).unwrap();
    std::fs::remove_dir_all(dir.path().join("dist")).unwrap();
    let said = passes(dir.path());
    assert!(said.contains("is missing; rerun with --force"), "{said}");
    assert_eq!(times(dir.path()), 2, "{said}");
    for name in ["dist/one", "dist/two"] {
        let text = std::fs::read_to_string(dir.path().join(name)).unwrap();
        assert_eq!(text, "one\n", "{name}");
    }
    let said = passes(dir.path());
    assert_eq!(times(dir.path()), 2, "{said}");
}

#[test]
fn a_task_that_fails_now_is_not_green_when_its_stored_outputs_are_gone() {
    let dir = stored();
    std::fs::remove_dir_all(dir.path().join(".rasp/cache/outputs")).unwrap();
    std::fs::write(dir.path().join("broken"), "").unwrap();
    let (out, said) = run(dir.path());
    assert!(!out.status.success(), "{said}");
    assert_eq!(times(dir.path()), 2, "{said}");
}

#[test]
fn a_damaged_record_is_no_result() {
    let cut: [fn(&[u8]) -> Vec<u8>; 2] = [|_| Vec::new(), |whole| {
        whole.iter().copied().take(whole.len() / 2).collect()
    }];
    for damaged in cut {
        let dir = stored();
        damage_every_record(dir.path(), damaged);
        std::fs::write(dir.path().join("broken"), "").unwrap();
        let (out, said) = run(dir.path());
        assert!(!out.status.success(), "{said}");
        std::fs::remove_file(dir.path().join("broken")).unwrap();
        drop(passes(dir.path()));
        assert_eq!(times(dir.path()), 3);
        drop(passes(dir.path()));
        assert_eq!(times(dir.path()), 3);
    }
}
