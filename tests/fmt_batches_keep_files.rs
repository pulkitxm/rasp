#[cfg(unix)]
#[path = "support/fake_formatter.rs"]
mod fake_formatter;

use std::path::{Path, PathBuf};
use std::process::Command;

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (name, text) in files {
        std::fs::write(root.join(name), text).unwrap();
    }
    (dir, root)
}

fn fmt(root: &Path, extra: &[(&str, &Path)]) -> String {
    let cache = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("fmt")
        .current_dir(root)
        .env("RASP_CACHE_DIR", cache.path())
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .envs(extra.iter().copied())
        .output()
        .unwrap();
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

const UNFORMATTED: &str = "fn  main( ){\nlet a=1;\n}\n";

#[test]
fn a_file_that_does_not_parse_is_named_and_the_rest_of_its_batch_is_formatted() {
    let names: Vec<String> = (0..40).map(|n| format!("f{n}.rs")).collect();
    let files: Vec<(&str, &str)> = names
        .iter()
        .map(|name| {
            let text = if name == "f7.rs" {
                "fn {{{ let\n"
            } else {
                UNFORMATTED
            };
            (name.as_str(), text)
        })
        .collect();
    let (_dir, root) = project(&files);
    let printed = fmt(&root, &[]);
    for (name, before) in files {
        let after = std::fs::read_to_string(root.join(name)).unwrap();
        if name == "f7.rs" {
            assert_eq!(after, before);
            assert!(printed.contains(name), "{printed}");
        } else {
            assert_eq!(
                after, "fn main() {\n    let a = 1;\n}\n",
                "{name}\n{printed}"
            );
            assert!(!printed.contains(&format!("{name}:")), "{printed}");
        }
    }
}

#[test]
fn a_config_above_the_temporary_directory_is_not_applied() {
    let elsewhere = tempfile::tempdir().unwrap();
    std::fs::write(elsewhere.path().join("rustfmt.toml"), "tab_spaces = 8\n").unwrap();
    let temporary = elsewhere.path().join("tmp");
    std::fs::create_dir_all(&temporary).unwrap();
    let (_dir, root) = project(&[("a.rs", UNFORMATTED), ("b.rs", UNFORMATTED)]);
    let printed = fmt(
        &root,
        &[
            ("TMPDIR", &temporary),
            ("TMP", &temporary),
            ("TEMP", &temporary),
        ],
    );
    for name in ["a.rs", "b.rs"] {
        assert_eq!(
            std::fs::read_to_string(root.join(name)).unwrap(),
            "fn main() {\n    let a = 1;\n}\n",
            "{printed}"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_file_edited_while_its_batch_runs_keeps_the_edit() {
    let before = "a  = 1\n";
    let (_dir, root) = project(&[("a.rb", before), ("b.rb", before)]);
    let tools = tempfile::tempdir().unwrap();
    let fake = fake_formatter::that_prints(
        tools.path(),
        &format!(
            "echo 'edited = 1' > '{}'\necho 'a = 1'",
            root.join("a.rb").display()
        ),
    );
    let printed = fmt(&root, &[(fake_formatter::VARIABLE, &fake)]);
    let read = |name| std::fs::read_to_string(root.join(name)).unwrap();
    assert_eq!(read("a.rb"), "edited = 1\n", "{printed}");
    assert_eq!(read("b.rb"), "a = 1\n", "{printed}");
    assert!(
        printed.contains("the file changed while rasp was running"),
        "{printed}"
    );
}

#[cfg(unix)]
#[test]
fn a_formatter_that_ends_without_a_word_is_reported_with_the_reason() {
    use std::os::unix::fs::PermissionsExt as _;
    for (end, reason) in [
        ("kill -9 $$", "killed by signal 9"),
        ("exit 3", "exited with code 3 and printed no error"),
    ] {
        let project = tempfile::tempdir().unwrap();
        let tools = tempfile::tempdir().unwrap();
        let formatter = tools.path().join("formatter");
        std::fs::write(&formatter, format!("#!/bin/sh\n{end}\n")).unwrap();
        std::fs::set_permissions(&formatter, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(project.path().join("a.rb"), "a = 1\n").unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", "."])
            .current_dir(project.path())
            .env("RASP_RUBOCOP", &formatter)
            .env("RASP_NO_CACHE", "1")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&output.stdout);
        assert_eq!(output.status.code(), Some(2), "{said}");
        assert!(said.contains(&format!("failed a.rb  {reason}")), "{said}");
    }
}
