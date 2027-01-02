use std::path::Path;
use std::process::Command;

fn lint(root: &Path, timings: &Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "."])
        .current_dir(root)
        .env("RASP_NO_CACHE", "1")
        .env("RASP_TIMINGS", timings)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

#[test]
fn every_engine_and_tool_run_leaves_one_line() {
    let project = tempfile::tempdir().unwrap();
    let logs = tempfile::tempdir().unwrap();
    std::fs::write(
        project.path().join("a.php"),
        "<?php\n\ndeclare(strict_types=1);\n",
    )
    .unwrap();
    let log = logs.path().join("timings.jsonl");
    for runs in 1..=2 {
        let output = lint(project.path(), &log);
        assert!(output.status.success(), "{output:?}");
        let lines: Vec<serde_json::Value> = std::fs::read_to_string(&log)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        for (kind, last) in [("engine", ""), ("tool", "a.php")] {
            let found: Vec<_> = lines
                .iter()
                .filter(|line| line["kind"] == kind && line["name"] == "mago")
                .collect();
            assert_eq!(found.len(), runs, "{lines:?}");
            assert!(found.iter().all(|line| line["last"] == last), "{lines:?}");
            assert!(found.iter().all(|line| line["ms"].is_u64()), "{lines:?}");
        }
    }
}

#[test]
fn a_log_that_cannot_be_written_is_said_and_the_run_goes_on() {
    let project = tempfile::tempdir().unwrap();
    std::fs::write(project.path().join("a.sh"), "#!/bin/sh\ntrue\n").unwrap();
    let output = lint(project.path(), &project.path().join("absent/timings"));
    assert!(output.status.success(), "{output:?}");
    let said = String::from_utf8_lossy(&output.stderr);
    assert_eq!(said.matches("RASP_TIMINGS").count(), 1, "{said}");
}
