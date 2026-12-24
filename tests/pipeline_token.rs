use std::process::Command;

fn seen_by_tasks(config: &str, withhold: &str) -> String {
    let project = tempfile::tempdir().unwrap();
    std::fs::write(project.path().join("rasp.toml"), config).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    for name in ["GITHUB_ACTIONS", "GITHUB_REPOSITORY", "GITHUB_STEP_SUMMARY"] {
        _ = command.env_remove(name);
    }
    let out = command
        .args(["run", "look", "--no-cache"])
        .env("RASP_GITHUB_TOKEN", "for-rasp-only")
        .env("GITHUB_TOKEN", "for-the-tasks")
        .env("RASP_WITHHOLD_GITHUB_TOKEN", withhold)
        .current_dir(project.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::read_to_string(project.path().join("seen.txt")).unwrap()
}

const PRINTS_BOTH: &str = "root = true\n\n[tasks.look]\nrun = 'echo \"[$RASP_GITHUB_TOKEN][$GITHUB_TOKEN]\" > seen.txt'\n";

#[test]
fn a_withheld_token_does_not_reach_a_task() {
    let seen = seen_by_tasks(PRINTS_BOTH, "1");
    assert_eq!(seen.trim_end(), "[][for-the-tasks]");
}

#[test]
fn a_task_sees_the_token_unless_it_is_withheld() {
    let seen = seen_by_tasks(PRINTS_BOTH, "");
    assert_eq!(seen.trim_end(), "[for-rasp-only][for-the-tasks]");
}

#[test]
fn a_task_that_sets_the_variable_itself_keeps_it() {
    let seen = seen_by_tasks(
        "root = true\n\n[tasks.look]\nrun = 'echo \"[$RASP_GITHUB_TOKEN]\" > seen.txt'\nenv = { RASP_GITHUB_TOKEN = \"set-by-the-task\" }\n",
        "1",
    );
    assert_eq!(seen.trim_end(), "[set-by-the-task]");
}

#[test]
fn a_task_that_asks_for_the_withheld_token_gets_it() {
    let asks = format!("{PRINTS_BOTH}pass_env = [\"RASP_GITHUB_TOKEN\"]\n");
    let seen = seen_by_tasks(&asks, "1");
    assert_eq!(seen.trim_end(), "[for-rasp-only][for-the-tasks]");
}
