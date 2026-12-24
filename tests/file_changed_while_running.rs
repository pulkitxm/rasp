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
        .env_remove("CARGO_TARGET_DIR")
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
            "pub fn one() -> i32 {\n    return 1;\n}\n// saved\n",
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
        let is_named = text(&output).contains("the file changed while rasp tried a fix in it");
        assert_eq!(is_named, !save.is_empty(), "{}", text(&output));
    }
}

fn crate_of(files: &[(&str, &str)]) -> tempfile::TempDir {
    let project = tempfile::tempdir().unwrap();
    let manifest = "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    for (name, text) in files.iter().chain(&[("Cargo.toml", manifest)]) {
        let path = project.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    project
}

const LONG: &str = "pub fn one() -> i32 {\n    return 1;\n}\n";

#[test]
fn a_rust_file_that_cannot_be_saved_does_not_stop_the_fixes_of_the_others() {
    let library = format!("pub mod made;\n{LONG}");
    let project = crate_of(&[("src/lib.rs", &library), ("src/made/mod.rs", LONG)]);
    let folder = project.path().join("src/made");
    let rights = |mode| std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode));
    rights(0o555).unwrap();
    let is_locked = std::fs::write(folder.join("probe"), "").is_err();
    let cargo = Path::new("cargo");
    let output = rasp(project.path(), &["lint", "--fix"], "RASP_CARGO", cargo);
    rights(0o755).unwrap();
    if !is_locked {
        return;
    }
    let said = text(&output);
    let read = |name: &str| std::fs::read_to_string(project.path().join(name)).unwrap();
    assert_eq!(read("src/made/mod.rs"), LONG, "{said}");
    assert!(!read("src/lib.rs").contains("return"), "{said}");
    assert_eq!(output.status.code(), Some(2), "{said}");
    assert_eq!(said.matches("cannot write").count(), 1, "{said}");
    assert!(said.contains("src/made/mod.rs: "), "{said}");
}

#[test]
fn every_rust_file_that_was_saved_during_a_trial_is_named() {
    let project = crate_of(&[
        ("src/lib.rs", "pub mod a;\npub mod b;\n"),
        ("src/a.rs", LONG),
        ("src/b.rs", LONG),
    ]);
    let tools = tempfile::tempdir().unwrap();
    let mine = "pub fn one() -> i32 {\n    2\n}\n";
    std::fs::write(tools.path().join("mine"), mine).unwrap();
    let cargo = tool(
        tools.path(),
        "cargo",
        "if [ \"$1\" = clippy ] && ! grep -q return src/a.rs; then\n[ -e \"$0.ran\" ] || { cp \"${0%/*}/mine\" src/a.rs; cp \"${0%/*}/mine\" src/b.rs; : > \"$0.ran\"; }\nexit 1\nfi\nexec cargo \"$@\"",
    );
    let output = rasp(project.path(), &["lint", "--fix"], "RASP_CARGO", &cargo);
    let said = text(&output);
    assert!(tools.path().join("cargo.ran").exists(), "{said}");
    for name in ["src/a.rs", "src/b.rs"] {
        let now = std::fs::read_to_string(project.path().join(name)).unwrap();
        assert_eq!(now, mine, "{said}");
        assert!(
            said.contains(&format!("{name}: the file changed")),
            "{said}"
        );
    }
}

#[test]
fn a_rust_file_that_was_saved_during_the_check_that_passed_is_named() {
    let project = crate_of(&[("src/lib.rs", LONG)]);
    let tools = tempfile::tempdir().unwrap();
    let mine = "pub fn one() -> i32 {\n    1 + 1\n}\n";
    std::fs::write(tools.path().join("mine"), mine).unwrap();
    let cargo = tool(
        tools.path(),
        "cargo",
        "if [ \"$1\" = clippy ] && ! grep -q return src/lib.rs && [ ! -e \"$0.ran\" ]; then\n: > \"$0.ran\"\ncargo \"$@\"\nended=$?\ncp \"${0%/*}/mine\" src/lib.rs\nexit $ended\nfi\nexec cargo \"$@\"",
    );
    let output = rasp(project.path(), &["lint", "--fix"], "RASP_CARGO", &cargo);
    let said = text(&output);
    assert!(tools.path().join("cargo.ran").exists(), "{said}");
    let now = std::fs::read_to_string(project.path().join("src/lib.rs")).unwrap();
    assert_eq!(now, mine, "{said}");
    assert_eq!(said.matches("the file changed").count(), 1, "{said}");
    assert_eq!(output.status.code(), Some(2), "{said}");
}

#[test]
fn a_rust_file_that_was_not_saved_is_named_when_nobody_reads_the_output() {
    let project = crate_of(&[("src/lib.rs", LONG)]);
    let path = project.path().join("src/lib.rs");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o444)).unwrap();
    if std::fs::OpenOptions::new().write(true).open(&path).is_ok() {
        return;
    }
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--fix"])
        .current_dir(project.path())
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("CARGO_TARGET_DIR")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let output = child.wait_with_output().unwrap();
    let said = text(&output);
    assert!(said.contains("src/lib.rs"), "{said}");
    assert_eq!(output.status.code(), Some(2), "{said}");
}

#[test]
fn stopping_a_rust_fix_at_any_moment_leaves_no_edit_that_was_not_checked() {
    let source = "pub fn one() -> i32 {\n    return 1;\n}\n";
    let mut stopped_while_checking = 0;
    for step in 0..12 {
        let project = tempfile::tempdir().unwrap();
        let tools = tempfile::tempdir().unwrap();
        let path = project.path().join("src/lib.rs");
        std::fs::create_dir_all(project.path().join("src")).unwrap();
        std::fs::write(
            project.path().join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        )
        .unwrap();
        std::fs::write(&path, source).unwrap();
        let checking = tools.path().join("cargo.checking");
        let cargo = tool(
            tools.path(),
            "cargo",
            "if [ \"$1\" = clippy ] && ! grep -q return src/lib.rs; then\n: > \"$0.checking\"\nsleep 0.2\nexit 1\nfi\nexec cargo \"$@\"",
        );
        let mut rasp = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--fix"])
            .current_dir(project.path())
            .env("RASP_CARGO", &cargo)
            .env("RASP_NO_CACHE", "1")
            .env_remove("GITHUB_ACTIONS")
            .env_remove("CARGO_TARGET_DIR")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let started = std::time::Instant::now();
        while !checking.exists() && started.elapsed().as_secs() < 60 {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        std::thread::sleep(std::time::Duration::from_millis(step * 25));
        stopped_while_checking += usize::from(std::fs::read_to_string(&path).unwrap() != source);
        assert!(
            Command::new("kill")
                .args(["-INT", &rasp.id().to_string()])
                .status()
                .unwrap()
                .success()
        );
        let status = rasp.wait().unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            source,
            "stopped after {step} steps: {status}"
        );
    }
    assert!(stopped_while_checking > 0);
}

#[test]
fn stopping_a_rust_lint_leaves_no_lockfile_behind() {
    let project = tempfile::tempdir().unwrap();
    let tools = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join("src")).unwrap();
    std::fs::write(
        project.path().join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    std::fs::write(project.path().join("src/lib.rs"), "").unwrap();
    let cargo = tool(
        tools.path(),
        "cargo",
        "if [ \"$1\" = clippy ]; then\n: > Cargo.lock\nsleep 5\nfi\nexec cargo \"$@\"",
    );
    let lock = project.path().join("Cargo.lock");
    for signal in ["-INT", "-TERM", "-HUP"] {
        let mut rasp = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .arg("lint")
            .current_dir(project.path())
            .env("RASP_CARGO", &cargo)
            .env("RASP_NO_CACHE", "1")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let started = std::time::Instant::now();
        while !lock.exists() {
            assert!(started.elapsed().as_secs() < 60, "cargo was never started");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(
            Command::new("kill")
                .args([signal, &rasp.id().to_string()])
                .status()
                .unwrap()
                .success()
        );
        assert!(!rasp.wait().unwrap().success());
        assert!(!lock.exists(), "{signal}");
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
