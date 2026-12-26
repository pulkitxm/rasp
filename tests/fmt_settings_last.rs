#[cfg(unix)]
#[path = "support/fake_formatter.rs"]
mod fake_formatter;

use std::path::Path;
use std::process::{Command, Output};

const LOOSE: &str = "{ \"semi\":false, \"useTabs\":true }\n";
const TIDY: &str = "{ \"semi\": false, \"useTabs\": true }\n";

const SHARED: &str = "{\n\t\"prettier\": \"./base.json\"\n}\n";

fn fmt(root: &Path, variables: &[(&str, &Path)]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "."])
        .current_dir(root)
        .envs(variables.iter().copied())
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
fn every_file_gets_its_settings_while_they_are_formatted_too() {
    let project = tempfile::tempdir().unwrap();
    let folders: Vec<_> = (0..200)
        .map(|number| project.path().join(format!("package {number}")))
        .collect();
    for folder in &folders {
        std::fs::create_dir_all(folder).unwrap();
        std::fs::write(folder.join(".prettierrc"), LOOSE).unwrap();
        std::fs::write(folder.join("package.json"), "{\n  \"name\": \"a\"\n}\n").unwrap();
        let shared = folder.join("shared");
        std::fs::create_dir_all(&shared).unwrap();
        std::fs::write(shared.join("base.json"), LOOSE).unwrap();
        std::fs::write(shared.join("package.json"), SHARED).unwrap();
        std::fs::write(shared.join("a.ts"), "let one = 1;\n").unwrap();
        for name in ["a.ts", "z.ts"] {
            std::fs::write(folder.join(name), "let one = 1;\n").unwrap();
        }
    }
    let output = fmt(project.path(), &[]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output));
    for folder in &folders {
        for (name, expected) in [
            (".prettierrc", TIDY),
            ("package.json", "{\n\t\"name\": \"a\"\n}\n"),
            ("shared/base.json", TIDY),
            ("shared/a.ts", "let one = 1\n"),
            ("a.ts", "let one = 1\n"),
            ("z.ts", "let one = 1\n"),
        ] {
            let path = folder.join(name);
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                expected,
                "{}",
                path.display()
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn settings_are_written_after_the_files_that_need_them() {
    let project = tempfile::tempdir().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let seen = tools.path().join("seen");
    let formatter = fake_formatter::that_prints(
        tools.path(),
        "cat > /dev/null\nsleep 1\ncat \"$SETTINGS\" > \"$SEEN\"\necho 'class A {}'",
    );
    std::fs::write(project.path().join(".prettierrc"), LOOSE).unwrap();
    std::fs::write(project.path().join("A.java"), "class  A {}\n").unwrap();
    let output = fmt(
        project.path(),
        &[
            (fake_formatter::VARIABLE, &formatter),
            ("SETTINGS", &project.path().join(".prettierrc")),
            ("SEEN", &seen),
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{}", text(&output));
    assert_eq!(std::fs::read_to_string(&seen).unwrap(), LOOSE);
    let written = std::fs::read_to_string(project.path().join(".prettierrc")).unwrap();
    assert_eq!(written, TIDY, "{}", text(&output));
}

#[test]
fn notes_keep_the_order_of_the_files() {
    let project = tempfile::tempdir().unwrap();
    for name in [".babelrc", "m.json", "package.json", "z.json"] {
        std::fs::write(project.path().join(name), b"\xff").unwrap();
    }
    let output = text(&fmt(project.path(), &[]));
    let places: Vec<_> = [".babelrc", "m.json", "package.json", "z.json"]
        .iter()
        .map(|name| {
            output
                .find(name)
                .unwrap_or_else(|| panic!("{name}: {output}"))
        })
        .collect();
    assert!(places.is_sorted(), "{output}");
}
