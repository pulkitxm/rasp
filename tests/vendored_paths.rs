use std::path::Path;
use std::process::Command;

const UNFORMATTED_JSON: &str = "{\"a\":1,\n\"b\":[1,2]}\n";
const UNFORMATTED_PY: &str = "x = [1,2,\n  3]\n";

const VENDORED: [&str; 5] = [
    "vendor/lib/data.json",
    "ios/Vendor/simde/data.json",
    "third_party/zlib/data.json",
    "third-party/fmt/data.json",
    "src/external/data.json",
];

fn project(config: Option<&str>) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap_or_else(|error| panic!("{error}"));
    let mut files: Vec<(String, &str)> = VENDORED
        .iter()
        .map(|rel| ((*rel).to_owned(), UNFORMATTED_JSON))
        .collect();
    files.push(("src/data.json".to_owned(), UNFORMATTED_JSON));
    files.push(("third_party/tool/gen.py".to_owned(), UNFORMATTED_PY));
    files.push(("src/app.py".to_owned(), UNFORMATTED_PY));
    if let Some(config) = config {
        files.push(("rasp.toml".to_owned(), config));
    }
    for (rel, text) in files {
        let path = root.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap_or_else(|error| panic!("{error}"));
        }
        std::fs::write(path, text).unwrap_or_else(|error| panic!("{error}"));
    }
    dir
}

fn check(root: &Path, paths: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--check"])
        .args(paths)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[test]
fn vendored_folders_are_skipped_by_default() {
    let dir = project(None);
    let text = check(dir.path(), &["."]);
    assert!(text.contains("src/data.json"), "{text}");
    assert!(text.contains("src/app.py"), "{text}");
    for rel in VENDORED.iter().chain(&["third_party/tool/gen.py"]) {
        assert!(!text.contains(rel), "{rel}:\n{text}");
    }
}

#[test]
fn the_vendored_switch_formats_them() {
    let dir = project(Some("[files]\nvendored = true\n"));
    let text = check(dir.path(), &["."]);
    for rel in VENDORED
        .iter()
        .chain(&["src/data.json", "third_party/tool/gen.py"])
    {
        assert!(text.contains(rel), "{rel}:\n{text}");
    }
}

#[test]
fn a_vendored_path_given_on_the_command_line_is_checked() {
    let dir = project(None);
    let text = check(dir.path(), &["ios/Vendor/simde/data.json", "third_party"]);
    assert!(text.contains("ios/Vendor/simde/data.json"), "{text}");
    assert!(text.contains("third_party/zlib/data.json"), "{text}");
    assert!(text.contains("third_party/tool/gen.py"), "{text}");
}

#[test]
fn an_output_folder_with_rust_swift_or_dart_source_is_checked() {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let root = dir.path();
    let manifest = "[package]\nname = \"tool\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    for (rel, text) in [
        (".git/HEAD", ""),
        ("app/build/helper.rs", "pub fn  help() {}\n"),
        ("app/build/data.json", UNFORMATTED_JSON),
        ("build/tool/Cargo.toml", manifest),
        ("build/tool/data.json", UNFORMATTED_JSON),
        ("tests/coverage/data.json", UNFORMATTED_JSON),
        ("tests/coverage/case.swift", ""),
        ("lib/target/data.json", UNFORMATTED_JSON),
        ("lib/target/target.dart", ""),
        ("xtask/coverage/Cargo.toml", manifest),
        ("xtask/coverage/data.json", UNFORMATTED_JSON),
        ("site/build/data.json", UNFORMATTED_JSON),
        ("site/coverage/data.json", UNFORMATTED_JSON),
        ("target/debug/data.json", UNFORMATTED_JSON),
    ] {
        let path = root.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap_or_else(|error| panic!("{error}"));
        }
        std::fs::write(path, text).unwrap_or_else(|error| panic!("{error}"));
    }
    let text = check(root, &["."]);
    for source in [
        "app/build",
        "build/tool",
        "tests/coverage",
        "lib/target",
        "xtask/coverage",
    ] {
        assert!(
            text.contains(&format!("{source}/data.json")),
            "{source}: {text}"
        );
    }
    for output in ["site/build", "site/coverage", "target/debug"] {
        assert!(!text.contains(output), "{output}: {text}");
    }
}
