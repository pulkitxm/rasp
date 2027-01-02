use std::path::Path;
use std::process::{Command, Output};

const SOURCE: &str =
    "struct Wall {\n  func paint(color: String, until: Bool, by: String) -> Int {\n    1\n  }\n}\n";

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn read(root: &Path, path: &str) -> String {
    std::fs::read_to_string(root.join(path)).unwrap()
}

fn rasp(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("RASP_NO_DAEMON", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn finds_a_brace(root: &Path, path: &str) -> bool {
    let output = rasp(root, &["lint", path]);
    let said = [output.stdout, output.stderr].concat();
    let said = String::from_utf8(said).unwrap();
    assert!(said.contains("1 file"), "{said}");
    said.contains("swiftlint/opening_brace")
}

fn stays_after_the_formatter(root: &Path, path: &str) {
    write(root, path, SOURCE);
    assert!(rasp(root, &["fmt", path]).status.success());
    let text = read(root, path);
    assert!(text.contains("-> Int\n"), "{text}");
    assert!(!finds_a_brace(root, path), "{text}");
    let output = rasp(root, &["lint", "--fix", path]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(read(root, path), text);
}

#[test]
fn a_fix_leaves_the_brace_that_the_formatter_moved_down_at_the_set_width() {
    for (name, settings) in [
        ("rasp.toml", "[fmt.swift]\nprint_width = 60\n"),
        (".swift-format", r#"{"lineLength": 60}"#),
        (
            "rasp.toml",
            "[fmt.swift]\nprint_width = 100\ntab_width = 42\n",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), name, settings);
        stays_after_the_formatter(dir.path(), "Wall.swift");
    }
}

#[test]
fn each_folder_is_linted_with_its_own_width() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "rasp.toml", "[fmt.swift]\nprint_width = 100\n");
    write(
        dir.path(),
        "narrow/rasp.toml",
        "[fmt.swift]\nprint_width = 60\n",
    );
    stays_after_the_formatter(dir.path(), "narrow/Wall.swift");
    write(
        dir.path(),
        "Wall.swift",
        &read(dir.path(), "narrow/Wall.swift"),
    );
    assert!(finds_a_brace(dir.path(), "Wall.swift"));
}

#[test]
fn another_width_gives_another_answer() {
    for (name, narrow, wide) in [
        (
            "rasp.toml",
            "[fmt.swift]\nprint_width = 60\n",
            "[fmt.swift]\nprint_width = 100\n",
        ),
        (
            ".swift-format",
            r#"{"lineLength": 60}"#,
            r#"{"lineLength": 100}"#,
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), name, narrow);
        stays_after_the_formatter(dir.path(), "Wall.swift");
        write(dir.path(), name, wide);
        assert!(finds_a_brace(dir.path(), "Wall.swift"), "{name}");
        write(dir.path(), name, narrow);
        assert!(!finds_a_brace(dir.path(), "Wall.swift"), "{name}");
    }
}
