use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "support/hadolint.rs"]
mod hadolint;

use hadolint::told_by_hadolint;
#[cfg(unix)]
use hadolint::{STARTS, told_by};

fn official() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("RASP_PARITY_HADOLINT") {
        return Some(PathBuf::from(path));
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "RASP_PARITY_HADOLINT must point at the official hadolint binary in CI"
    );
    None
}

const FILES: &[(&str, &str)] = &[
    (
        "Dockerfile",
        "FROM ubuntu\nRUN apt-get update && apt-get install -y curl\nRUN cd /tmp\nADD a.txt /a\nMAINTAINER someone\n",
    ),
    (
        "services/api/Dockerfile.prod",
        "FROM node:latest AS build\nWORKDIR app\nRUN npm install\nCOPY . .\nRUN sudo chmod 777 /app\nEXPOSE 99999\nCMD npm start\n",
    ),
    (
        "docker/worker.dockerfile",
        "FROM python:3.13-slim\n# hadolint ignore=DL3013\nRUN pip install requests\nRUN echo $HOME && cd / && ls\nUSER root\n",
    ),
];

type Key = (String, u64, u64, String);

fn project() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    _ = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&root)
        .status()
        .unwrap();
    for (rel, text) in FILES {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    (dir, root)
}

#[cfg(unix)]
#[test]
fn only_a_program_that_a_signal_killed_is_started_again() {
    for (script, code, starts, notes) in [
        ("exit 1", Some(1), 1, 0),
        (
            "[ \"$(wc -l < starts)\" -gt 1 ] || kill -SEGV $$; exit 3",
            Some(3),
            2,
            1,
        ),
        ("kill -SEGV $$", None, STARTS, STARTS),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let args = ["-c".to_owned(), format!("echo >> starts; {script}")];
        let mut lines = Vec::new();
        let output = told_by(Path::new("/bin/sh"), dir.path(), &args, &mut |line| {
            lines.push(line);
        });
        assert_eq!(output.and_then(|output| output.status.code()), code);
        let started = std::fs::read_to_string(dir.path().join("starts")).unwrap();
        assert_eq!(started.lines().count(), starts, "{script}");
        assert_eq!(lines.len(), notes, "{lines:?}");
    }
}

fn hadolint_findings(hadolint: &Path, root: &Path, files: &[String]) -> BTreeSet<Key> {
    let mut args = vec!["--format=json".to_owned(), "--no-color".to_owned()];
    args.extend_from_slice(files);
    let output = told_by_hadolint(hadolint, root, &args);
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["file"].as_str().unwrap().to_owned(),
                f["line"].as_u64().unwrap(),
                f["column"].as_u64().unwrap(),
                format!("hadolint/{}", f["code"].as_str().unwrap()),
            )
        })
        .collect()
}

fn inline_files() -> Vec<String> {
    FILES.iter().map(|(rel, _)| (*rel).to_owned()).collect()
}

fn rasp_report(root: &Path, no_cache: &str) -> serde_json::Value {
    rasp_report_with(root, no_cache, "")
}

fn rasp_report_with(root: &Path, no_cache: &str, shellcheck_options: &str) -> serde_json::Value {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json", "."])
        .current_dir(root)
        .env("RASP_NO_CACHE", no_cache)
        .env("SHELLCHECK_OPTS", shellcheck_options)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "rasp lint printed invalid JSON ({e}): {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    })
}

fn rasp_findings(root: &Path) -> BTreeSet<Key> {
    findings(&rasp_report(root, ""))
}

fn findings(report: &serde_json::Value) -> BTreeSet<Key> {
    report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["rule"].as_str().unwrap().starts_with("hadolint/"))
        .map(|d| {
            (
                d["path"].as_str().unwrap().to_owned(),
                d["line"].as_u64().unwrap(),
                d["column"].as_u64().unwrap(),
                d["rule"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn lint_matches_hadolint() {
    let Some(hadolint) = official() else {
        return;
    };
    let (_dir, root) = project();
    let want = hadolint_findings(&hadolint, &root, &inline_files());
    assert!(want.len() > 5, "the corpus triggers hadolint");
    assert_eq!(rasp_findings(&root), want);
}

#[test]
fn options_for_shellcheck_in_the_environment_change_nothing() {
    let Some(hadolint) = official() else {
        return;
    };
    let (_dir, root) = project();
    let want = hadolint_findings(&hadolint, &root, &inline_files());
    assert!(
        want.iter().any(|key| key.3 == "hadolint/SC2164"),
        "{want:?}"
    );
    for options in ["-S error", "-e SC2164", "-f gcc"] {
        let report = rasp_report_with(&root, "1", options);
        assert_eq!(findings(&report), want, "{options}");
        assert_eq!(report["summary"]["complete"], true, "{options}: {report}");
    }
}

#[test]
fn lint_respects_hadolint_config_and_rasp_rules() {
    let Some(hadolint) = official() else {
        return;
    };
    let (_dir, root) = project();
    std::fs::write(
        root.join(".hadolint.yaml"),
        "ignored:\n  - DL3006\noverride:\n  error:\n    - DL3003\n",
    )
    .unwrap();
    let want = hadolint_findings(&hadolint, &root, &inline_files());
    assert!(
        want.iter().all(|k| k.3 != "hadolint/DL3006"),
        "config applies"
    );
    assert_eq!(rasp_findings(&root), want);
    std::fs::write(
        root.join("rasp.toml"),
        "[rules]\n\"hadolint/DL3020\" = \"off\"\n",
    )
    .unwrap();
    let filtered: BTreeSet<Key> = want
        .into_iter()
        .filter(|k| k.3 != "hadolint/DL3020")
        .collect();
    assert_eq!(rasp_findings(&root), filtered);
}

#[test]
fn a_dockerfile_that_crashes_hadolint_is_linted() {
    let Some(hadolint) = official() else {
        return;
    };
    let (_dir, root) = project();
    let mut want = hadolint_findings(&hadolint, &root, &inline_files());
    std::fs::write(
        root.join("Dockerfile.build"),
        "FROM alpine AS build_x\nFROM build_${A}${B} AS build\n",
    )
    .unwrap();
    let crash = told_by_hadolint(&hadolint, &root, &["Dockerfile.build".to_owned()]);
    assert!(
        String::from_utf8_lossy(&crash.stderr).contains("Data.Text.breakOn: empty input"),
        "{crash:?}"
    );
    assert!(want.insert((
        "Dockerfile.build".to_owned(),
        1,
        1,
        "hadolint/DL3006".to_owned()
    )));
    for no_cache in ["", "", "1"] {
        let report = rasp_report(&root, no_cache);
        assert_eq!(findings(&report), want);
        assert_eq!(report["summary"]["complete"], true, "{report}");
    }
}

fn variants(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut variants = vec![text.to_owned()];
    for index in 0..lines.len() {
        let mut shorter = lines.clone();
        _ = shorter.remove(index);
        variants.push(shorter.concat());
        if index > 0 {
            let mut swapped = lines.clone();
            swapped.swap(index - 1, index);
            variants.push(swapped.concat());
        }
    }
    variants
}

#[test]
fn lint_matches_hadolint_on_every_variant_of_the_fixtures() {
    let Some(hadolint) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/docker");
    let mut files = Vec::new();
    for entry in std::fs::read_dir(fixtures).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_stem().unwrap().to_str().unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        for (index, variant) in variants(&text).into_iter().enumerate() {
            let rel = format!("{name}-{index}.dockerfile");
            std::fs::write(root.join(&rel), variant).unwrap();
            files.push(rel);
        }
    }
    let want = hadolint_findings(&hadolint, &root, &files);
    let rules: BTreeSet<&str> = want.iter().map(|key| key.3.as_str()).collect();
    assert!(rules.len() > 50, "the fixtures trigger {rules:?}");
    let ours = rasp_findings(&root);
    let missing: Vec<&Key> = want.difference(&ours).collect();
    let extra: Vec<&Key> = ours.difference(&want).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "missing {missing:#?}, extra {extra:#?}"
    );
}

#[test]
fn a_dockerfile_named_like_a_flag_is_linted_with_the_rest() {
    if official().is_none() {
        return;
    }
    let (_dir, root) = project();
    std::fs::write(root.join("-x.dockerfile"), "FROM ubuntu\n").unwrap();
    let paths: BTreeSet<String> = rasp_findings(&root).into_iter().map(|key| key.0).collect();
    assert!(paths.contains("-x.dockerfile"), "{paths:?}");
    assert!(paths.contains("Dockerfile"), "{paths:?}");
}
