use std::collections::BTreeSet;
use std::process::Command;

#[test]
fn a_broken_local_reference_always_has_the_same_rule_and_place() {
    let project = tempfile::tempdir().unwrap();
    let write = |rel: &str, text: &str| {
        let path = project.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let git = Command::new("git")
        .args(["init", "-q"])
        .current_dir(project.path())
        .status()
        .unwrap();
    assert!(git.success());
    write(".github/workflows/called.yml", "on: [workflow_call\n");
    write(".github/actions/plan/action.yml", "name: [Plan\n");
    let job = |name: &str, uses: &str| {
        format!(
            "  {name}:\n    uses: ./.github/workflows/{uses}.yml\n    with:\n      to: ${{{{ github.sha }}}}\n"
        )
    };
    write(
        ".github/workflows/main.yml",
        &format!(
            "on: push\njobs:\n{}{}{}{}  plan:\n    runs-on: ubuntu-latest\n    steps:\n      - id: plan\n        uses: ./.github/actions/plan\n      - run: echo '${{{{ steps.plan.outputs.to }}}}'\n",
            job("a", "missing"),
            job("b", "missing"),
            job("c", "called"),
            job("d", "called"),
        ),
    );
    let runs: BTreeSet<Vec<(u64, u64, String)>> = (0..24)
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
            let mut found: Vec<(u64, u64, String)> = report["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .map(|found| {
                    (
                        found["line"].as_u64().unwrap(),
                        found["column"].as_u64().unwrap(),
                        found["rule"].as_str().unwrap().to_owned(),
                    )
                })
                .collect();
            found.sort();
            found
        })
        .collect();
    let expected = vec![
        (4, 11, "actionlint/workflow-call".to_owned()),
        (12, 11, "actionlint/workflow-call".to_owned()),
        (23, 15, "actionlint/action".to_owned()),
    ];
    assert_eq!(runs, BTreeSet::from([expected]));
}
