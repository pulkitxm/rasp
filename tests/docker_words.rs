use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

const OPTIONS: &str = include_str!("../crates/rasp-ci/tests/data/options.tsv");
const WORDS: &str = include_str!("fixtures/docker/words.txt");

fn official(variable: &str) -> Option<PathBuf> {
    let found = std::env::var_os(variable).map(PathBuf::from);
    assert!(
        found.is_some() || std::env::var_os("CI").is_none(),
        "{variable} must point at the official program in CI"
    );
    found
}

fn cases() -> BTreeMap<String, String> {
    let mut cases = BTreeMap::new();
    for group in WORDS.split("\n\n") {
        let (head, template) = group.trim().split_once('\n').unwrap();
        let (name, words) = head.split_once(": ").unwrap();
        for (index, word) in words.split(" ; ").enumerate() {
            let text = template.replace("{}", word);
            let file = format!("{name}/{index}.dockerfile");
            let text = format!("# {word}\nFROM a:1\n{text}\n");
            assert!(cases.insert(file.clone(), text).is_none(), "{file}");
        }
    }
    for (index, line) in OPTIONS.lines().enumerate() {
        let fields: Vec<&str> = line.split('\t').collect();
        let (tool, option) = (fields[0], fields[1]);
        let run = if tool == "pip" {
            format!("RUN pip install --no-cache-dir {option} word a==1")
        } else {
            format!("RUN dnf install -y {option} word a-1.0 && dnf clean all")
        };
        let file = format!("{tool}-options/{index}.dockerfile");
        let text = format!("# {option}\nFROM a:1\n{run}\n");
        assert!(cases.insert(file, text).is_none(), "{option}");
    }
    cases
}

const BETTER: [(&str, usize, usize); 4] = [
    ("github:x/a#1", 1, 0),
    ("#!/bin/ash", 0, 1),
    ("#!/bin/dash", 1, 2),
    ("#!/usr/bin/bash", 0, 1),
];

fn first_word(text: &str) -> &str {
    text.lines().next().unwrap().trim_start_matches("# ")
}

fn unknown_to_hadolint(text: &str) -> bool {
    const PIP: [&str; 25] = [
        "--all-releases",
        "--build-constraint",
        "--cache-dir",
        "--cert",
        "--client-cert",
        "--config-settings",
        "--download",
        "--exists-action",
        "--global-option",
        "--group",
        "--install-option",
        "--keyring-provider",
        "--log",
        "--only-final",
        "--refresh-package",
        "--report",
        "--requirements-from-script",
        "--resume-retries",
        "--retries",
        "--timeout",
        "--uploaded-prior-to",
        "--use-deprecated",
        "--use-feature",
        "-C",
        "-d",
    ];
    const DNF: [&str; 13] = [
        "--advisories",
        "--advisory",
        "--bz",
        "--bzs",
        "--color",
        "--cve",
        "--cves",
        "--disableexcludepkgs",
        "--disableexcludes",
        "--excludepkgs",
        "--rpmverbosity",
        "--sec-severity",
        "--secseverity",
    ];
    let option = first_word(text);
    let known: &[&str] = if text.contains("RUN pip") { &PIP } else { &DNF };
    known.contains(&option)
}

fn grouped(
    found: &serde_json::Value,
    file: &str,
    rule: &str,
) -> BTreeMap<String, BTreeSet<String>> {
    let mut groups: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for finding in found.as_array().unwrap() {
        let text = |key: &str| finding[key].as_str().unwrap().replace('\\', "/");
        let name = text(rule).trim_start_matches("hadolint/").to_owned();
        _ = groups.entry(text(file)).or_default().insert(name);
    }
    groups
}

fn json(command: &mut Command) -> serde_json::Value {
    let output = command.output().unwrap();
    serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {}", String::from_utf8_lossy(&output.stderr)))
}

fn hadolint(program: &Path, root: &Path, files: &[&String]) -> BTreeMap<String, BTreeSet<String>> {
    let mut found = BTreeMap::new();
    for batch in files.chunks(200) {
        let report = json(
            Command::new(program)
                .args(["--format=json", "--no-color"])
                .args(batch)
                .current_dir(root),
        );
        found.extend(grouped(&report, "file", "code"));
    }
    found
}

#[test]
fn every_known_word_is_judged_like_the_official_program() {
    let Some(program) = official("RASP_PARITY_HADOLINT") else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let cases = cases();
    for (file, text) in &cases {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let files: Vec<&String> = cases.keys().collect();
    let want = hadolint(&program, &root, &files);
    let report = json(
        Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--output-format", "json", "."])
            .current_dir(&root)
            .env_remove("GITHUB_ACTIONS"),
    );
    assert_eq!(report["summary"]["complete"], true, "{}", report["failed"]);
    let ours = grouped(&report["diagnostics"], "path", "rule");
    let mut wrong = Vec::new();
    for (file, text) in &cases {
        let mut want = want.get(file).cloned().unwrap_or_default();
        let ours = ours.get(file).cloned().unwrap_or_default();
        if file.contains("-options/") && unknown_to_hadolint(text) {
            let removed = want.remove("DL3013") || want.remove("DL3041");
            assert!(removed, "hadolint knows it now: {text}");
        }
        if BETTER.contains(&(first_word(text), want.len(), ours.len())) {
            continue;
        }
        if want != ours {
            wrong.push(format!("{file}: {text}hadolint {want:?}\nrasp {ours:?}\n"));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} differ\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
