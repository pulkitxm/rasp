use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::process::Command;

type Place = (u64, u64, u64, String);

fn runs(workflow: &str) -> BTreeSet<Vec<Place>> {
    let project = tempfile::tempdir().unwrap();
    let workflows = project.path().join(".github/workflows");
    std::fs::create_dir_all(&workflows).unwrap();
    std::fs::write(workflows.join("called.yml"), "on: [workflow_call\n").unwrap();
    std::fs::write(workflows.join("main.yml"), workflow).unwrap();
    let git = Command::new("git")
        .args(["init", "-q"])
        .current_dir(project.path())
        .status()
        .unwrap();
    assert!(git.success());
    (0..24)
        .map(|_| {
            let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
                .args([
                    "lint",
                    "--output-format",
                    "json",
                    ".github/workflows/main.yml",
                ])
                .current_dir(project.path())
                .env("RASP_NO_CACHE", "1")
                .env_remove("GITHUB_ACTIONS")
                .output()
                .unwrap();
            let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            let mut found: Vec<Place> = report["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .map(|found| {
                    (
                        found["line"].as_u64().unwrap(),
                        found["column"].as_u64().unwrap(),
                        found["end_column"].as_u64().unwrap(),
                        found["rule"].as_str().unwrap().to_owned(),
                    )
                })
                .collect();
            found.sort();
            found
        })
        .collect()
}

fn jobs(calls: &[(&str, &str)]) -> String {
    let mut text = "on: push\njobs:\n".to_owned();
    for (job, uses) in calls {
        write!(text, "  {job}:\n    uses: {uses}\n").unwrap();
    }
    for (job, _) in calls {
        let step = format!("run: echo '${{{{ needs.{job}.outputs.x }}}}'");
        write!(
            text,
            "  after-{job}:\n    needs: [{job}]\n    runs-on: ubuntu-latest\n    steps:\n      - {step}\n"
        )
        .unwrap();
    }
    text
}

fn call(line: u64, end: u64) -> Place {
    (line, 11, end, "actionlint/workflow-call".to_owned())
}

#[test]
fn a_broken_reusable_workflow_always_has_the_same_rule_and_place() {
    let missing = "./.github/workflows/missing.yml";
    let text = jobs(&[
        ("a", missing),
        ("b", missing),
        ("c", "./.github/workflows/called.yml"),
    ]);
    assert_eq!(
        runs(&text),
        BTreeSet::from([vec![call(4, 41), call(8, 40)]])
    );
}

#[test]
fn a_quoted_call_is_the_same_call() {
    let missing = "./.github/workflows/missing.yml";
    let text = jobs(&[("a", missing), ("b", &format!("\"{missing}\""))]);
    assert_eq!(runs(&text), BTreeSet::from([vec![call(4, 41)]]));
}

#[test]
fn a_malformed_call_is_reported_once() {
    let text = jobs(&[("a", "./.github/workflows/missing.yml@main")]);
    assert_eq!(runs(&text), BTreeSet::from([vec![call(4, 46)]]));
}

#[test]
fn text_that_looks_like_a_call_is_not_the_first_call() {
    let missing = "./.github/workflows/missing.yml";
    let text = format!(
        "on: push\njobs:\n  text:\n    runs-on: ubuntu-latest\n    env:\n      uses: {missing}\n    steps:\n      - run: |\n          cat <<END\n          uses: {missing}\n          END\n  a:\n    uses: {missing}\n"
    );
    assert_eq!(runs(&text), BTreeSet::from([vec![call(13, 41)]]));
}

#[test]
fn every_malformed_call_keeps_its_line() {
    let call_of = |job: &str| format!("  {job}:\n    uses: ./.github/workflows/missing.yml@main\n");
    let text = format!("on: push\njobs:\n{}{}", call_of("a"), call_of("b"));
    assert_eq!(
        runs(&text),
        BTreeSet::from([vec![call(4, 46), call(6, 46)]])
    );
}
