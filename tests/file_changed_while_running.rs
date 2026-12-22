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
    let path = project.path().join("a.c");
    std::fs::write(&path, "int  a;\n").unwrap();
    let clang_format = tool(
        tools.path(),
        "clang-format",
        "cat > /dev/null\nprintf 'int  a;\\nint saved;\\n' > a.c\nprintf 'int a;\\n'",
    );
    let output = rasp(project.path(), &["fmt"], "RASP_CLANG_FORMAT", &clang_format);
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "int  a;\nint saved;\n"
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
    std::fs::write(project.path().join("Dockerfile"), "FROM scratch\n").unwrap();
    let path = project.path().join("a.sh");
    for (save, expected) in [
        ("", "#!/bin/sh\necho \"$(date)\"\n"),
        (
            "[ -e \"$0.ran\" ] || printf '#!/bin/sh\\necho saved\\n' > a.sh\n: > \"$0.ran\"\n",
            "#!/bin/sh\necho saved\n",
        ),
    ] {
        std::fs::write(&path, "#!/bin/sh\necho \"`date`\"\n").unwrap();
        let hadolint = tool(tools.path(), "hadolint", &format!("{save}echo '[]'"));
        let output = rasp(
            project.path(),
            &["lint", "--fix"],
            "RASP_HADOLINT",
            &hadolint,
        );
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            expected,
            "{}",
            text(&output)
        );
    }
}
