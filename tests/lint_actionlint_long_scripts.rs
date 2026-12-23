use std::fmt::Write as _;
use std::process::Command;

#[test]
fn a_very_long_script_is_checked_like_any_other() {
    let project = tempfile::tempdir().unwrap();
    let workflows = project.path().join(".github/workflows");
    std::fs::create_dir_all(&workflows).unwrap();
    let mut long = String::from(
        "on: push\njobs:\n  a:\n    runs-on: ubuntu-oldest\n    steps:\n      - run: |\n",
    );
    for _ in 0..1100 {
        writeln!(long, "          echo {}", "a".repeat(60)).unwrap();
    }
    std::fs::write(workflows.join("long.yml"), long).unwrap();
    std::fs::write(
        workflows.join("short.yml"),
        "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo $A\n",
    )
    .unwrap();
    std::fs::write(project.path().join("rasp.toml"), "[limits]\ntimeout = 60\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json"])
        .current_dir(project.path())
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let found: Vec<(&str, &str)> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|found| {
            (
                found["path"].as_str().unwrap(),
                found["rule"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            (".github/workflows/long.yml", "actionlint/runner-label"),
            (".github/workflows/short.yml", "actionlint/shellcheck"),
        ],
        "{report}"
    );
    assert_eq!(report["failed"], serde_json::json!([]), "{report}");
    assert_eq!(report["summary"]["complete"], true, "{report}");
}

fn lint(files: &[(&str, &str)]) -> (Vec<String>, Vec<String>) {
    let project = tempfile::tempdir().unwrap();
    let workflows = project.path().join(".github/workflows");
    std::fs::create_dir_all(&workflows).unwrap();
    for (name, text) in files {
        std::fs::write(workflows.join(name), text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json"])
        .current_dir(project.path())
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let texts = |list: &str, key: &str| {
        let items = report[list].as_array().unwrap().iter();
        items
            .map(|item| item[key].as_str().unwrap().to_owned())
            .collect()
    };
    (texts("diagnostics", "rule"), texts("failed", "message"))
}

fn workflow(top: &str, job: &str, step: &str) -> String {
    let lines = "          print(1)\n".repeat(8000);
    format!(
        "on: push\n{top}jobs:\n  a:\n    runs-on: ubuntu-latest\n{job}    steps:\n      - run: echo $A\n        shell: bash\n      - {step}run: |\n{lines}"
    )
}

#[test]
fn a_very_long_script_for_another_shell_keeps_shellcheck_on() {
    let python = "defaults:\n  run:\n    shell: python\n";
    let nested = "    defaults:\n      run:\n        shell: pwsh\n";
    let bash = "defaults:\n  run:\n    shell: bash\n";
    for (text, unchecked) in [
        (workflow("", "", "shell: python\n        "), 1),
        (workflow(python, "", ""), 1),
        (workflow(bash, nested, ""), 0),
    ] {
        let (shown, failed) = lint(&[("a.yml", &text)]);
        assert_eq!(shown, ["actionlint/shellcheck"]);
        assert_eq!(failed.len(), unchecked, "{failed:?}");
    }
    let (shown, failed) = lint(&[(
        "a.yml",
        &workflow(python, "", "shell: bash -e {0}\n        "),
    )]);
    assert!(shown.len() > 1 && failed.is_empty(), "{failed:?}");
}
