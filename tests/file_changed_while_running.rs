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

fn crate_with_a_name_to_fix(root: &Path) -> (std::path::PathBuf, String) {
    let path = root.join("src/lib.rs");
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(root.join("Cargo.lock"), "version = 4\n").unwrap();
    let place = r#""file_name":"src/lib.rs","byte_start":7,"byte_end":8,"line_start":1,"line_end":1,"column_start":8,"column_end":9,"is_primary":true,"text":[{"text":"pub fn a() {}","highlight_start":8,"highlight_end":9}],"label":null,"expansion":null"#;
    let report = format!(
        r#"{{"reason":"compiler-message","package_id":"demo","message":{{"message":"name","code":{{"code":"clippy::name","explanation":null}},"level":"warning","spans":[{{{place},"suggested_replacement":null,"suggestion_applicability":null}}],"children":[{{"message":"rename","code":null,"level":"help","spans":[{{{place},"suggested_replacement":"b","suggestion_applicability":"MachineApplicable"}}],"children":[],"rendered":null}}],"rendered":"name"}}}}"#
    );
    (path, report)
}

#[test]
fn clippy_fixes_leave_a_file_saved_while_cargo_was_running() {
    let project = tempfile::tempdir().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let root = project.path().canonicalize().unwrap();
    let (path, report) = crate_with_a_name_to_fix(&root);
    for (save, expected) in [
        ("", "pub fn b() {}\n"),
        (
            "[ -e \"$0.ran\" ] || printf '// saved\\npub fn a() {}\\n' > src/lib.rs\n: > \"$0.ran\"",
            "// saved\npub fn a() {}\n",
        ),
    ] {
        std::fs::write(&path, "pub fn a() {}\n").unwrap();
        let cargo = tool(
            tools.path(),
            "cargo",
            &format!(
                "case \"$1\" in\nlocate-project) echo '{}';;\nclippy)\nif grep -q 'fn a' src/lib.rs; then\n{save}\ncat <<'REPORT'\n{report}\nREPORT\nfi;;\nesac",
                root.join("Cargo.toml").display()
            ),
        );
        let output = rasp(&root, &["lint", "--fix"], "RASP_CARGO", &cargo);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            expected,
            "{}",
            text(&output)
        );
        assert_eq!(
            text(&output).contains("the file changed while rasp was running"),
            !save.is_empty(),
            "{}",
            text(&output)
        );
    }
}

#[test]
#[cfg(feature = "python")]
fn a_file_and_a_link_to_it_are_fixed_and_formatted_together() {
    for arguments in [&["fmt"][..], &["lint", "--fix"]] {
        for _ in 0..10 {
            let project = tempfile::tempdir().unwrap();
            let path = project.path().join("real.py");
            std::fs::write(&path, "import os\nx = [ 1 ]\n").unwrap();
            std::os::unix::fs::symlink("real.py", project.path().join("link.py")).unwrap();
            let output = rasp(project.path(), arguments, "RASP_SHFMT", Path::new("none"));
            assert!(output.status.success(), "{}", text(&output));
            let now = std::fs::read_to_string(&path).unwrap();
            let wanted = if arguments == ["fmt"] {
                "import os\n\nx = [1]\n"
            } else {
                "x = [ 1 ]\n"
            };
            assert_eq!(now, wanted);
        }
    }
}

#[test]
fn a_clippy_fix_is_taken_back_when_rasp_ends_before_it_is_verified() {
    let project = tempfile::tempdir().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let root = project.path().canonicalize().unwrap();
    let (path, report) = crate_with_a_name_to_fix(&root);
    std::fs::write(&path, "pub fn a() {}\n").unwrap();
    let cargo = tool(
        tools.path(),
        "cargo",
        &format!(
            "case \"$1\" in\nlocate-project) echo '{}';;\nclippy)\nif grep -q 'fn a' src/lib.rs; then\ncat <<'REPORT'\n{report}\nREPORT\nelse\n: > \"$0.verifies\"\nsleep 60\nfi;;\nesac",
            root.join("Cargo.toml").display()
        ),
    );
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--fix"])
        .current_dir(&root)
        .env("RASP_CARGO", &cargo)
        .env("RASP_NO_CACHE", "1")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while !cargo.with_extension("verifies").exists() {
        assert!(std::time::Instant::now() < end, "the fix is never verified");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "pub fn b() {}\n");
    let sent = Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(sent.success());
    assert!(!child.wait().unwrap().success());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "pub fn a() {}\n");
}
