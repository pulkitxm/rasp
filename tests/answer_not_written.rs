#![cfg(target_os = "linux")]

use std::path::Path;
use std::process::{Command, Stdio};

const COMMANDS: [&str; 45] = [
    "check",
    "check --format json",
    "check --format sarif",
    "check --format github",
    "lint",
    "lint --output-format json",
    "lint --output-format sarif",
    "lint --output-format github",
    "lint --output-format junit",
    "lint --output-format gitlab",
    "lint --output-format concise",
    "fmt --check",
    "fmt --check --output-format json",
    "fmt --check --output-format sarif",
    "fmt --check --output-format github",
    "spell",
    "spell --format json",
    "spell --format sarif",
    "spell --format github",
    "deadcode",
    "deadcode --reporter json",
    "deadcode --reporter codeclimate",
    "deadcode --reporter github-actions",
    "schema validate",
    "schema validate --format json",
    "i18n check",
    "env check",
    "doctor",
    "doctor --format json",
    "loc",
    "loc --files",
    "loc --streaming simple",
    "loc --streaming json",
    "loc --languages",
    "grep recieve .",
    "files",
    "tasks",
    "plan",
    "plan --json",
    "rules",
    "run check --report json=/dev/full",
    "run check --report junit=/dev/full",
    "run check --report sarif=/dev/full",
    "run check --report markdown=/dev/full",
    "ci",
];

fn write(dir: &Path, name: &str, text: &str) {
    std::fs::write(dir.join(name), text).unwrap();
}

#[test]
fn a_run_whose_answer_could_not_be_written_never_ends_well() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "app.js",
        "export const dead = 1;\ndebugger;\n\n// recieve\n",
    );
    write(dir.path(), "tool.py", "import os  \n");
    write(
        dir.path(),
        "package.json",
        "{ \"name\": \"app\", \"main\": \"main.js\" }\n",
    );
    write(dir.path(), "main.js", "export {};\n");
    write(dir.path(), "rasp.toml", "root = true\n");
    let wrong: Vec<String> = COMMANDS
        .into_iter()
        .filter_map(|command| {
            let full = std::fs::OpenOptions::new()
                .write(true)
                .open("/dev/full")
                .unwrap();
            let done = Command::new(env!("CARGO_BIN_EXE_rasp"))
                .args(command.split(' '))
                .current_dir(dir.path())
                .env("NO_COLOR", "1")
                .env_remove("GITHUB_ACTIONS")
                .stdin(Stdio::null())
                .stdout(full)
                .stderr(Stdio::piped())
                .output()
                .unwrap();
            done.status.success().then(|| command.to_owned())
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}
