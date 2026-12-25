use std::path::Path;
use std::process::{Command, Output};

const MANIFEST: &str = "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
const LIBRARY: &str = "pub fn first(all: &[u8]) -> bool {\n    return all.is_empty();\n}\n";

fn package() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("Cargo.toml"), MANIFEST).unwrap();
    std::fs::write(dir.path().join("src/lib.rs"), LIBRARY).unwrap();
    dir
}

fn lint(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("lint")
        .args(args)
        .current_dir(root)
        .env("CARGO_TARGET_DIR", root.join("target"))
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn library(root: &Path) -> String {
    std::fs::read_to_string(root.join("src/lib.rs")).unwrap()
}

#[test]
fn a_fix_of_a_path_that_is_not_there_leaves_the_rest_of_the_project_alone() {
    let dir = package();
    for path in ["gone.js", "gone.py", "gone.rs"] {
        let output = lint(dir.path(), &["--fix", path]);
        assert_eq!(library(dir.path()), LIBRARY, "{path}: {output:?}");
    }
}

#[cfg(unix)]
#[test]
fn a_fix_of_a_link_to_nothing_leaves_the_rest_of_the_project_alone() {
    let dir = package();
    for path in ["src/link.js", "src/link.py", "src/link.rs"] {
        std::os::unix::fs::symlink("nothing", dir.path().join(path)).unwrap();
        let output = lint(dir.path(), &["--fix", path]);
        assert_eq!(library(dir.path()), LIBRARY, "{path}: {output:?}");
        assert!(
            !output.status.success() || path.ends_with("js"),
            "{output:?}"
        );
    }
}

#[test]
fn a_fix_that_is_only_to_be_shown_writes_nothing() {
    let dir = package();
    let output = lint(dir.path(), &["--fix", "--diff", "src/lib.rs"]);
    assert_eq!(library(dir.path()), LIBRARY, "{output:?}");
    let output = lint(dir.path(), &["--fix", "src/lib.rs"]);
    assert_ne!(library(dir.path()), LIBRARY, "{output:?}");
}

#[cfg(target_os = "linux")]
#[test]
fn a_fix_of_a_name_that_is_not_utf_8_leaves_the_rest_of_the_project_alone() {
    use std::os::unix::ffi::OsStrExt as _;

    let dir = package();
    let name = std::ffi::OsStr::from_bytes(b"src/bad\xff.rs");
    for there in [false, true] {
        if there {
            std::fs::write(dir.path().join(name), LIBRARY).unwrap();
        }
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint".as_ref(), "--fix".as_ref(), name])
            .current_dir(dir.path())
            .env("CARGO_TARGET_DIR", dir.path().join("target"))
            .output()
            .unwrap();
        assert_eq!(library(dir.path()), LIBRARY, "{output:?}");
        assert_eq!(output.status.code(), Some(2), "{output:?}");
    }
}

#[test]
fn a_name_after_two_dashes_that_starts_with_a_dash_is_the_only_one_fixed() {
    let query = "SELECT a  from t\n";
    let dir = package();
    for name in ["-y.sql", "other.sql"] {
        std::fs::write(dir.path().join(name), query).unwrap();
    }
    let output = lint(dir.path(), &["--fix", "--", "-y.sql"]);
    let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();
    assert_ne!(read("-y.sql"), query, "{output:?}");
    assert_eq!(read("other.sql"), query, "{output:?}");
    assert_eq!(library(dir.path()), LIBRARY, "{output:?}");
}
