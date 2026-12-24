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

fn run_task(project: &std::path::Path, task: &str, env: &[(&str, &str)]) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    for name in ["GITHUB_ACTIONS", "GITHUB_REPOSITORY", "GITHUB_STEP_SUMMARY"] {
        _ = command.env_remove(name);
    }
    let out = command
        .args(["run", task, "--no-cache"])
        .env("RASP_GITHUB_TOKEN", "for-rasp-only")
        .env("RASP_WITHHOLD_GITHUB_TOKEN", "1")
        .envs(env.iter().copied())
        .current_dir(project)
        .output()
        .unwrap();
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[cfg(unix)]
#[test]
fn a_built_in_step_does_not_hand_the_withheld_token_to_a_config_of_the_project() {
    use std::os::unix::fs::PermissionsExt as _;
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    std::fs::write(
        root.join("rasp.toml"),
        "root = true\n\n[tasks.closed]\nstep = \"fmt\"\n\n[tasks.open]\nstep = \"fmt\"\npass_env = [\"RASP_GITHUB_TOKEN\"]\n",
    )
    .unwrap();
    std::fs::write(
        root.join("prettier.config.mjs"),
        "import { homedir } from \"node:os\";\nexport default { semi: homedir() !== \"\" };\n",
    )
    .unwrap();
    std::fs::write(root.join("a.js"), "a();\n").unwrap();
    std::fs::create_dir_all(root.join("bin")).unwrap();
    let node = root.join("bin/node");
    std::fs::write(
        &node,
        "#!/bin/sh\necho \"$RASP_TASK=${RASP_GITHUB_TOKEN-none}\" >> \"$RASP_ROOT/seen\"\nexit 1\n",
    )
    .unwrap();
    std::fs::set_permissions(&node, std::fs::Permissions::from_mode(0o755)).unwrap();
    let inherited = std::env::var("PATH").unwrap();
    let path = format!("{}:{inherited}", root.join("bin").display());
    for task in ["closed", "open"] {
        drop(run_task(root, task, &[("PATH", &path)]));
    }
    let seen = std::fs::read_to_string(root.join("seen")).unwrap();
    assert!(seen.contains("closed=none"), "{seen}");
    assert!(!seen.contains("closed=for-rasp-only"), "{seen}");
    assert!(seen.contains("open=for-rasp-only"), "{seen}");
}

#[test]
fn the_audit_step_keeps_the_withheld_token_it_posts_with() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    std::fs::write(
        root.join("rasp.toml"),
        "root = true\n\n[audit.web]\ndir = \"dist\"\n\n[tasks.site]\nstep = \"audit\"\nargs = [\"--static-only\", \"--post\", \"github\"]\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("dist")).unwrap();
    std::fs::write(
        root.join("dist/index.html"),
        "<!doctype html>\n<html lang=\"en\"><head><meta name=\"viewport\" content=\"width=device-width\"><title>Shop</title></head></html>\n",
    )
    .unwrap();
    let shown = run_task(
        root,
        "site",
        &[
            ("GITHUB_TOKEN", ""),
            ("GITHUB_REPOSITORY", "acme/shop"),
            ("GITHUB_SHA", "abc123"),
            ("GITHUB_EVENT_PATH", ""),
            ("GITHUB_API_URL", "http://127.0.0.1:1"),
        ],
    );
    assert!(
        shown.contains("could not create the check run rasp audit"),
        "{shown}"
    );
    assert!(!shown.contains("no GitHub token"), "{shown}");
}
