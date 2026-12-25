#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::{Command, Output};

fn tool(directory: &Path, name: &str, script: &str) -> std::path::PathBuf {
    let path = directory.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn rasp(directory: &Path, arguments: &[&str], variable: &str, tool: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(arguments)
        .current_dir(directory)
        .env(variable, tool)
        .env("RASP_NO_CACHE", "1")
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[test]
fn fmt_leaves_a_file_saved_while_it_was_being_formatted() {
    let project = tempfile::tempdir().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let path = project.path().join("a.sh");
    std::fs::write(&path, "echo   a\n").unwrap();
    let shfmt = tool(
        tools.path(),
        "shfmt",
        "cat > /dev/null\nprintf 'echo   a\\necho saved\\n' > a.sh\nprintf 'echo a\\n'",
    );
    let output = rasp(project.path(), &["fmt"], "RASP_SHFMT", &shfmt);
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "echo   a\necho saved\n"
    );
    assert_eq!(output.status.code(), Some(2), "{}", text(&output));
    assert!(
        text(&output).contains("the file changed while rasp was running"),
        "{}",
        text(&output)
    );
}

#[test]
fn lint_fix_leaves_a_file_saved_while_it_was_being_linted() {
    let project = tempfile::tempdir().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let path = project.path().join("a.sh");
    let source = "#!/bin/sh\necho $1\n";
    let report = r#"{"comments":[{"file":"a.sh","line":2,"endLine":2,"column":6,"endColumn":8,"level":"info","code":2250,"message":"braces","fix":{"replacements":[{"line":2,"column":7,"endLine":2,"endColumn":7,"replacement":"{"},{"line":2,"column":8,"endLine":2,"endColumn":8,"replacement":"}"}]}}]}"#;
    for (save, expected) in [
        ("", "#!/bin/sh\necho ${1}\n"),
        (
            "[ -e \"$0.ran\" ] || printf '#!/bin/sh\\nset -eu\\necho $1\\n' > a.sh\n: > \"$0.ran\"\n",
            "#!/bin/sh\nset -eu\necho $1\n",
        ),
    ] {
        std::fs::write(&path, source).unwrap();
        let shellcheck = tool(
            tools.path(),
            "shellcheck",
            &format!("{save}cat <<'REPORT'\n{report}\nREPORT\nexit 1"),
        );
        let output = rasp(
            project.path(),
            &["lint", "--fix"],
            "RASP_SHELLCHECK",
            &shellcheck,
        );
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            expected,
            "{}",
            text(&output)
        );
    }
}

#[test]
fn lint_fix_keeps_what_was_saved_while_a_rust_fix_was_being_checked() {
    let project = tempfile::tempdir().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let path = project.path().join("src/lib.rs");
    std::fs::create_dir_all(project.path().join("src")).unwrap();
    std::fs::write(
        project.path().join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    let source = "pub fn one() -> i32 {\n    return 1;\n}\n";
    for (save, expected) in [
        ("", source),
        (
            "echo '// saved' >> src/lib.rs; ",
            "pub fn one() -> i32 {\n    1\n}\n// saved\n",
        ),
    ] {
        std::fs::write(&path, source).unwrap();
        drop(std::fs::remove_file(tools.path().join("cargo.ran")));
        let cargo = tool(
            tools.path(),
            "cargo",
            &format!(
                "if [ \"$1\" = clippy ] && ! grep -q return src/lib.rs; then\n[ -e \"$0.ran\" ] || {{ {save}: > \"$0.ran\"; }}\nexit 1\nfi\nexec cargo \"$@\""
            ),
        );
        let output = rasp(project.path(), &["lint", "--fix"], "RASP_CARGO", &cargo);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            expected,
            "{}",
            text(&output)
        );
    }
}

#[test]
fn lint_fix_of_rust_names_a_file_saved_during_the_run_and_fixes_the_other_workspaces() {
    let project = tempfile::tempdir().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let source = "pub fn one() -> i32 {\n    return 1;\n}\n";
    for name in ["first", "second"] {
        let dir = project.path().join(name);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(
            dir.join("Cargo.toml"),
            format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"),
        )
        .unwrap();
        std::fs::write(dir.join("src/lib.rs"), source).unwrap();
    }
    let cargo = tool(
        tools.path(),
        "cargo",
        "cargo \"$@\"\ncode=$?\nif [ \"$1\" = clippy ] && [ \"${PWD##*/}\" = first ] && [ ! -e \"$0.ran\" ]; then\n: > \"$0.ran\"\n{ echo '// saved'; cat src/lib.rs; } > saved && mv saved src/lib.rs\nfi\nexit $code",
    );
    let output = rasp(project.path(), &["lint", "--fix"], "RASP_CARGO", &cargo);
    let read =
        |name: &str| std::fs::read_to_string(project.path().join(name).join("src/lib.rs")).unwrap();
    assert_eq!(
        read("first"),
        format!("// saved\n{source}"),
        "{}",
        text(&output)
    );
    assert_eq!(
        read("second"),
        "pub fn one() -> i32 {\n    1\n}\n",
        "{}",
        text(&output)
    );
    assert_eq!(output.status.code(), Some(2), "{}", text(&output));
    assert!(
        text(&output).contains("the file changed while rasp was running"),
        "{}",
        text(&output)
    );
}

#[test]
fn findings_of_a_file_saved_while_it_was_being_linted_are_not_kept_for_its_old_text() {
    let project = tempfile::tempdir().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let path = project.path().join("a.sh");
    let source = "#!/bin/sh\necho $1\n";
    let report = r#"{"comments":[{"file":"a.sh","line":2,"endLine":2,"column":6,"endColumn":8,"level":"error","code":2086,"message":"quotes"}]}"#;
    let shellcheck = tool(
        tools.path(),
        "shellcheck",
        &format!(
            "if [ ! -e \"$0.ran\" ]; then : > \"$0.ran\"; printf '#!/bin/sh\\n' > a.sh; fi\nif grep -q echo a.sh; then cat <<'REPORT'\n{report}\nREPORT\nexit 1; fi\necho '{{\"comments\":[]}}'"
        ),
    );
    let lint = || {
        std::fs::write(&path, source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .arg("lint")
            .current_dir(project.path())
            .env("RASP_SHELLCHECK", &shellcheck)
            .env("RASP_CACHE_DIR", cache.path())
            .env("NO_COLOR", "1")
            .env_remove("RASP_NO_CACHE")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        text(&output)
    };
    assert!(!lint().contains("SC2086"));
    for run in ["second", "third"] {
        let output = lint();
        assert!(output.contains("SC2086"), "{run}: {output}");
    }
}
