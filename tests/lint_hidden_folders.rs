#![cfg(feature = "js")]

use std::process::Command;

#[test]
fn code_only_in_a_hidden_folder_is_linted() {
    for (name, source, rule) in [
        ("tool.py", "import os\n", "ruff/F401"),
        ("tool.js", "debugger;\n", "no-debugger"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("skills/.curated");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(dir.path().join("README.md"), "# Skills\n").unwrap();
        std::fs::write(folder.join(name), source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--no-cache", "--output-format", "concise"])
            .current_dir(dir.path())
            .env("NO_COLOR", "1")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout).replace('\\', "/");
        assert!(
            stdout.contains(&format!("skills/.curated/{name}:1:")) && stdout.contains(rule),
            "{name}: {output:?}"
        );
    }
}

#[test]
fn a_virtual_environment_is_no_reason_to_look_for_python() {
    let dir = tempfile::tempdir().unwrap();
    for (rel, text) in [
        ("app.js", "export const a = 1;\n"),
        (".venv/pyvenv.cfg", "home = /usr/bin\n"),
        (".venv/bin/activate", ""),
        (".venv/lib/site.py", "import os\n"),
        (".tools/pyvenv.cfg", "home = /usr/bin\n"),
        (".tools/bin/activate", ""),
        (".tools/lib/site.py", "import os\n"),
    ] {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--no-cache"])
        .current_dir(dir.path())
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{output:?}");
    assert!(!stderr.contains("No Python files"), "{stderr}");
}
