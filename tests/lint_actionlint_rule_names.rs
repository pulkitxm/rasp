use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::process::Command;

#[test]
fn a_broken_reusable_workflow_always_has_the_same_rule_and_place() {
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
    let mut text = "on: push\njobs:\n".to_owned();
    for (job, workflow) in [("a", "missing"), ("b", "missing"), ("c", "called")] {
        write!(
            text,
            "  {job}:\n    uses: ./.github/workflows/{workflow}.yml\n"
        )
        .unwrap();
    }
    for job in ["a", "b", "c"] {
        let step = format!("run: echo '${{{{ needs.{job}.outputs.x }}}}'");
        write!(
            text,
            "  after-{job}:\n    needs: [{job}]\n    runs-on: ubuntu-latest\n    steps:\n      - {step}\n"
        )
        .unwrap();
    }
    write(".github/workflows/main.yml", &text);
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
        (8, 11, "actionlint/workflow-call".to_owned()),
    ];
    assert_eq!(runs, BTreeSet::from([expected]));
}
