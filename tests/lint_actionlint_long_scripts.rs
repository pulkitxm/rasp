use std::fmt::Write as _;
use std::process::Command;

struct Report {
    found: Vec<(String, String, String)>,
    failed: Vec<String>,
    code: Option<i32>,
}

impl Report {
    fn rules(&self) -> Vec<(&str, &str)> {
        let rules = self.found.iter();
        rules
            .map(|(path, rule, _)| (path.as_str(), rule.as_str()))
            .collect()
    }

    fn says(&self, text: &str) -> bool {
        self.found
            .iter()
            .any(|(_, _, message)| message.contains(text))
    }
}

fn lint(files: &[(&str, &str)]) -> Report {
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
    let list = |name: &str| report[name].as_array().unwrap().clone();
    let text = |item: &serde_json::Value, key: &str| item[key].as_str().unwrap().replace('\\', "/");
    Report {
        found: list("diagnostics")
            .iter()
            .map(|found| {
                (
                    text(found, "path"),
                    text(found, "rule"),
                    text(found, "message"),
                )
            })
            .collect(),
        failed: list("failed")
            .iter()
            .map(|failed| text(failed, "message"))
            .collect(),
        code: output.status.code(),
    }
}

#[test]
fn a_very_long_script_is_checked_like_any_other() {
    let mut long = String::from(
        "on: push\njobs:\n  a:\n    runs-on: ubuntu-oldest\n    steps:\n      - run: |\n",
    );
    for _ in 0..1100 {
        writeln!(long, "          echo {}", "a".repeat(60)).unwrap();
    }
    long.push_str("          echo $LAST\n");
    let short =
        "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo $A\n";
    let report = lint(&[("long.yml", &long), ("short.yml", short)]);
    assert_eq!(
        report.rules(),
        [
            (".github/workflows/long.yml", "actionlint/runner-label"),
            (".github/workflows/long.yml", "actionlint/shellcheck"),
            (".github/workflows/short.yml", "actionlint/shellcheck"),
        ]
    );
    assert!(report.says("SC2086:info:1101:6"), "{:?}", report.found);
    assert_eq!(report.failed, Vec::<String>::new());
    assert_eq!(report.code, Some(1));
}

const LINES: usize = 8_000;

fn workflow(top: &str, job: &str, step: &str, line: &str) -> String {
    let lines = format!("          {line}\n").repeat(LINES);
    format!(
        "on: push\n{top}jobs:\n  a:\n    runs-on: ubuntu-latest\n{job}    steps:\n      - run: echo $A\n        shell: bash\n      - {step}run: |\n{lines}          echo $LAST\n"
    )
}

const PYTHON: &str = "defaults:\n  run:\n    shell: python\n";

#[test]
fn a_very_long_script_for_another_shell_keeps_shellcheck_on() {
    let nested = "    defaults:\n      run:\n        shell: pwsh\n";
    let bash = "defaults:\n  run:\n    shell: bash\n";
    for (text, unchecked) in [
        (
            workflow("", "", "shell: python\n        ", "print(1)"),
            true,
        ),
        (workflow(PYTHON, "", "", "print(1)"), true),
        (workflow(bash, nested, "", "print(1)"), false),
        (
            workflow("", "", "", "print(1)").replace("ubuntu-latest", "windows-latest"),
            false,
        ),
        (
            workflow("", "", "", "print(1)").replace("ubuntu-latest", "[self-hosted, Windows]"),
            false,
        ),
    ] {
        let report = lint(&[("a.yml", &text)]);
        assert_eq!(
            report.rules(),
            [(".github/workflows/a.yml", "actionlint/shellcheck")]
        );
        assert!(!report.says("SC2086:info:8001"), "{:?}", report.found);
        assert_eq!(report.failed.len(), usize::from(unchecked));
        assert!(
            report.failed.iter().all(|failure| failure.starts_with(
                "actionlint could not lint .github/workflows/a.yml: the Python script at line "
            )),
            "{:?}",
            report.failed
        );
        assert_eq!(report.code, Some(if unchecked { 2 } else { 1 }));
    }
}

#[test]
fn a_very_long_script_is_checked_in_every_form_of_a_workflow() {
    let line = "echo abcdefgh";
    let plain = || workflow("", "", "", line);
    let twice = "env:\n          A: 1\n          A: 2\n        ";
    let shellcheck = (".github/workflows/a.yml", "actionlint/shellcheck");
    let syntax = (".github/workflows/a.yml", "actionlint/syntax-check");
    for (text, wanted) in [
        (
            workflow(PYTHON, "", "shell: bash -e {0}\n        ", line),
            vec![shellcheck, shellcheck],
        ),
        (
            workflow("", "", twice, line),
            vec![shellcheck, syntax, shellcheck],
        ),
        (format!("\u{feff}{}", plain()), vec![shellcheck, shellcheck]),
        (
            format!("{}---\na: 1\n", plain()),
            vec![shellcheck, shellcheck],
        ),
        (plain().replace('\n', "\r\n"), vec![shellcheck, shellcheck]),
    ] {
        let report = lint(&[("a.yml", &text)]);
        assert_eq!(report.rules(), wanted, "{:?}", report.found);
        assert!(report.says("SC2086:info:8001:6"), "{:?}", report.found);
        assert_eq!(report.failed, Vec::<String>::new());
        assert_eq!(report.code, Some(1));
    }
}
