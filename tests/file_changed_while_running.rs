#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::{Command, Output};

#[path = "support/signals.rs"]
mod signals;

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
    let path = project.path().join("a.rb");
    std::fs::write(&path, "a  = 1\n").unwrap();
    let formatter = tool(
        tools.path(),
        "rubocop",
        &format!(
            "case \"$*\" in *--version*) exit ;; esac\nprintf 'a  = 1\\nsaved = 1\\n' > '{}'\necho '====================' >&2\necho 'a = 1'",
            path.display()
        ),
    );
    let output = rasp(project.path(), &["fmt"], "RASP_RUBOCOP", &formatter);
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "a  = 1\nsaved = 1\n"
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
                "case \"$1\" in\nlocate-project) echo '{}';;\nmetadata) exec cargo \"$@\";;\nclippy)\nif grep -q 'fn a' src/lib.rs; then\n{save}\ncat <<'REPORT'\n{report}\nREPORT\nfi\necho '{{\"reason\":\"build-finished\",\"success\":true}}';;\nesac",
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
            let output = rasp(project.path(), arguments, "RASP_RUBOCOP", Path::new("none"));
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
    for (save, expected) in [
        ("", "pub fn a() {}\n"),
        ("// saved\n", "pub fn b() {}\n// saved\n"),
    ] {
        let (now, told) = end_before_a_fix_is_verified(save);
        assert_eq!(now, expected, "{told}");
        assert_eq!(
            told.contains("its fix could not be taken out"),
            !save.is_empty(),
            "{told}"
        );
    }
}

fn end_before_a_fix_is_verified(save: &str) -> (String, String) {
    signals::are_heard();
    let project = tempfile::tempdir().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let root = project.path().canonicalize().unwrap();
    let (path, report) = crate_with_a_name_to_fix(&root);
    std::fs::write(&path, "pub fn a() {}\n").unwrap();
    let cargo = tool(
        tools.path(),
        "cargo",
        &format!(
            "case \"$1\" in\nlocate-project) echo '{}';;\nmetadata) exec cargo \"$@\";;\nclippy)\nif grep -q 'fn a' src/lib.rs; then\ncat <<'REPORT'\n{report}\nREPORT\nelse\n: > \"$0.verifies\"\nsleep 60\nfi\necho '{{\"reason\":\"build-finished\",\"success\":true}}';;\nesac",
            root.join("Cargo.toml").display()
        ),
    );
    let child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--fix"])
        .current_dir(&root)
        .env("RASP_CARGO", &cargo)
        .env("RASP_NO_CACHE", "1")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while !cargo.with_extension("verifies").exists() {
        assert!(std::time::Instant::now() < end, "the fix is never verified");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "pub fn b() {}\n");
    std::fs::write(&path, format!("pub fn b() {{}}\n{save}")).unwrap();
    let sent = Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(sent.success());
    let output = child.wait_with_output().unwrap();
    assert!(!output.status.success());
    (std::fs::read_to_string(&path).unwrap(), text(&output))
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
fn cargo_ends_with_rasp_and_leaves_no_lockfile() {
    signals::are_heard();
    let project = tempfile::tempdir().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let source = "pub fn one() -> i32 {\n    return 1;\n}\n";
    let lib = project.path().join("src/lib.rs");
    std::fs::create_dir_all(project.path().join("src")).unwrap();
    std::fs::write(
        project.path().join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    std::fs::write(&lib, source).unwrap();
    let parked = tools.path().join("parked");
    let cargo = tool(
        tools.path(),
        "cargo",
        &format!(
            "if [ \"$1\" = clippy ]; then\n: > Cargo.lock\nsleep 300 &\necho $! > '{}'\nwait\nfi\nexec cargo \"$@\"",
            parked.display()
        ),
    );
    let lock = project.path().join("Cargo.lock");
    for arguments in [&["lint"][..], &["lint", "--fix"][..]] {
        for signal in ["-INT", "-TERM", "-HUP"] {
            drop(std::fs::remove_file(&parked));
            let mut rasp = Command::new(env!("CARGO_BIN_EXE_rasp"))
                .args(arguments)
                .current_dir(project.path())
                .env("RASP_CARGO", &cargo)
                .env("RASP_NO_CACHE", "1")
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap();
            let started = std::time::Instant::now();
            let asleep = loop {
                let written = std::fs::read_to_string(&parked).unwrap_or_default();
                if let Some(id) = written.strip_suffix('\n') {
                    break id.to_owned();
                }
                assert!(started.elapsed().as_secs() < 60, "cargo was never started");
                std::thread::sleep(std::time::Duration::from_millis(5));
            };
            assert!(lock.exists());
            let sent = Command::new("kill")
                .args([signal, &rasp.id().to_string()])
                .status()
                .unwrap();
            assert!(sent.success());
            assert!(!rasp.wait().unwrap().success());
            assert!(!lock.exists(), "{arguments:?} {signal}");
            let state = Command::new("ps")
                .args(["-o", "stat=", "-p", &asleep])
                .output()
                .unwrap();
            let state = String::from_utf8_lossy(&state.stdout).trim().to_owned();
            assert!(
                state.is_empty() || state.starts_with('Z'),
                "{arguments:?} {signal}: cargo still runs"
            );
            assert_eq!(std::fs::read_to_string(&lib).unwrap(), source);
        }
    }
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
