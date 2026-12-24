use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::process::Command;

type Place = (u64, u64, u64, String);

fn runs(workflow: &str) -> BTreeSet<Vec<Place>> {
    repeated(workflow, 24)
}

fn repeated(workflow: &str, times: usize) -> BTreeSet<Vec<Place>> {
    let project = tempfile::tempdir().unwrap();
    let workflows = project.path().join(".github/workflows");
    std::fs::create_dir_all(&workflows).unwrap();
    std::fs::write(workflows.join("called.yml"), "on: [workflow_call\n").unwrap();
    std::fs::write(workflows.join("main.yml"), workflow).unwrap();
    let action = project.path().join("tools/plan");
    std::fs::create_dir_all(&action).unwrap();
    std::fs::write(action.join("action.yml"), "name: [Plan\n").unwrap();
    let git = Command::new("git")
        .args(["init", "-q"])
        .current_dir(project.path())
        .status()
        .unwrap();
    assert!(git.success());
    (0..times)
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

#[test]
fn a_shared_step_list_and_a_second_document_change_nothing() {
    let missing = "./.github/workflows/missing.yml";
    let mut text = "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps: &s\n      - uses: actions/checkout@v4\n  b:\n".to_owned();
    writeln!(text, "    uses: {missing}").unwrap();
    for job in ["c", "d", "f", "g"] {
        write!(
            text,
            "  {job}:\n    runs-on: ubuntu-latest\n    steps: *s\n"
        )
        .unwrap();
    }
    write!(text, "  e:\n    uses: {missing}\n---\n").unwrap();
    assert_eq!(runs(&text), BTreeSet::from([vec![call(8, 41)]]));
}

#[test]
fn a_broken_action_is_reported_at_its_first_step() {
    let mut text = "on: push\njobs:\n".to_owned();
    for (job, uses) in [
        ("a", "{name: é, uses: ./tools/plan}"),
        ("b", "uses: \"./tools/plan\""),
        ("c", "uses: ./tools/plan"),
    ] {
        write!(
            text,
            "  {job}:\n    runs-on: ubuntu-latest\n    steps:\n      - {uses}\n"
        )
        .unwrap();
    }
    let place = (6, 25, 37, "actionlint/action".to_owned());
    assert_eq!(runs(&text), BTreeSet::from([vec![place]]));
}

#[test]
fn hundreds_of_old_actions_are_quick() {
    let mut text = "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n".to_owned();
    for _ in 0..1500 {
        text.push_str("      - uses: actions/checkout@v2\n");
    }
    let start = std::time::Instant::now();
    let found = repeated(&text, 1);
    assert_eq!(found.first().unwrap().len(), 1500);
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
}

#[test]
fn two_spellings_of_one_action_are_reported_at_the_first_of_each() {
    let mut text = "on: push\njobs:\n".to_owned();
    for (job, uses) in [
        ("a", "./tools/plan"),
        ("b", "./tools/plan/"),
        ("c", "./tools/plan"),
        ("d", "./tools/plan/"),
    ] {
        writeln!(
            text,
            "  {job}:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: {uses}"
        )
        .unwrap();
    }
    let place = |line, end| (line, 15, end, "actionlint/action".to_owned());
    assert_eq!(
        runs(&text),
        BTreeSet::from([vec![place(6, 26), place(10, 27)]])
    );
}

#[test]
fn many_different_missing_workflows_are_quick() {
    let mut text = "on: push\njobs:\n".to_owned();
    for (job, name) in (0..1500).chain(0..1500).enumerate() {
        writeln!(
            text,
            "  j{job}:\n    uses: ./.github/workflows/no{name}.yml"
        )
        .unwrap();
    }
    let start = std::time::Instant::now();
    let found = repeated(&text, 1);
    assert_eq!(found.first().unwrap().len(), 1500);
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
}
