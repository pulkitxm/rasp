#![cfg(feature = "js")]

use std::path::Path;
use std::process::{Command, Output};

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (rel, text) in files {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn deadcode(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("deadcode")
        .args(args)
        .current_dir(root)
        .env("RASP_NO_CACHE", "1")
        .env("NO_COLOR", "1")
        .env("CARGO_HOME", root.join("cargo-home"))
        .output()
        .unwrap()
}

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn findings(root: &Path) -> Vec<(String, String, u64, bool)> {
    let output = deadcode(root, &["--lang", "rust", "--reporter", "json"]);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let found = report["rust"].as_array().into_iter().flatten();
    found
        .map(|finding| {
            (
                finding["file"].as_str().unwrap().replace('\\', "/"),
                finding["name"].as_str().unwrap().to_owned(),
                finding["line"].as_u64().unwrap(),
                finding["guess"] == true,
            )
        })
        .collect()
}

fn manifest(dependencies: &str) -> String {
    format!("[package]\nname = \"p\"\nversion = \"0.1.0\"\n\n[dependencies]\n{dependencies}")
}

fn a_crate(package: &str, library: &str) -> String {
    format!("[package]\nname = \"{package}\"\nversion = \"1.0.0\"\n\n[lib]\nname = \"{library}\"\n")
}

#[test]
fn a_crate_that_its_derive_writes_out_is_used() {
    let dir = project(&[
        (
            "Cargo.toml",
            &manifest("serde = \"1\"\nserde_derive = \"1\"\nunused = \"1\"\n"),
        ),
        (
            "src/main.rs",
            "use serde_derive::Deserialize;\n#[derive(Deserialize)]\nstruct A;\nfn main() {}\n",
        ),
        ("vendor/serde/Cargo.toml", &a_crate("serde", "serde")),
        ("vendor/unused/Cargo.toml", &a_crate("unused", "unused")),
    ]);
    let names: Vec<String> = findings(dir.path())
        .into_iter()
        .map(|found| found.1)
        .collect();
    assert_eq!(names, ["unused"]);
    drop(deadcode(dir.path(), &["--lang", "rust", "--fix"]));
    let left = std::fs::read_to_string(dir.path().join("Cargo.toml")).unwrap();
    assert!(left.contains("serde = \"1\"\n"), "{left}");
    assert!(!left.contains("unused"), "{left}");
}

#[test]
fn a_library_with_another_name_than_its_package_is_used() {
    let registry = "cargo-home/registry/src/index.crates.io-0";
    let tokio = format!("{registry}/tokio_wasi-1.25.2/Cargo.toml");
    let other = format!("{registry}/other_wasi-1.0.0/Cargo.toml");
    let dir = project(&[
        (
            "Cargo.toml",
            &manifest("tokio_wasi = \"1\"\nother_wasi = \"1\"\n"),
        ),
        ("src/main.rs", "fn main() { tokio::spawn(); }\n"),
        (&tokio, &a_crate("tokio_wasi", "tokio")),
        (&other, &a_crate("other_wasi", "other")),
    ]);
    assert_eq!(
        findings(dir.path()),
        [("Cargo.toml".to_owned(), "other_wasi".to_owned(), 7, false)]
    );
}

#[test]
fn a_dependency_whose_library_is_not_known_is_a_guess_that_fix_keeps() {
    let dir = project(&[
        ("Cargo.toml", &manifest("tokio_wasi = \"1\"\n")),
        ("src/main.rs", "fn main() { tokio::spawn(); }\n"),
    ]);
    assert_eq!(
        findings(dir.path()),
        [("Cargo.toml".to_owned(), "tokio_wasi".to_owned(), 6, true)]
    );
    let shown = said(&deadcode(dir.path(), &["--lang", "rust"]));
    assert!(
        shown.contains("(a guess, its crate is not downloaded)"),
        "{shown}"
    );
    let fixed = said(&deadcode(dir.path(), &["--lang", "rust", "--fix"]));
    assert!(fixed.contains("kept 1 Rust dependency"), "{fixed}");
    assert!(fixed.contains("run `cargo fetch` and run again"), "{fixed}");
    let left = std::fs::read_to_string(dir.path().join("Cargo.toml")).unwrap();
    assert!(left.contains("tokio_wasi"), "{left}");
    let from_git = manifest("tool = { git = \"https://example.test/tool\" }\n");
    std::fs::write(dir.path().join("Cargo.toml"), from_git).unwrap();
    let fixed = said(&deadcode(dir.path(), &["--lang", "rust", "--fix"]));
    assert!(fixed.contains("libraries; check them by hand"), "{fixed}");
    assert!(!fixed.contains("cargo fetch"), "{fixed}");
}

#[test]
fn a_dependency_of_one_system_is_shown_on_its_line() {
    let text = "[package]\nname = \"p\"\nversion = \"0.1.0\"\n\n[target.'cfg(unix)'.dependencies]\nlibc = \"0.2\"\nnix = \"1\"\n";
    let dir = project(&[
        ("Cargo.toml", text),
        ("src/main.rs", "fn main() { libc::getpid(); }\n"),
    ]);
    assert_eq!(
        findings(dir.path()),
        [("Cargo.toml".to_owned(), "nix".to_owned(), 7, true)]
    );
}

#[test]
fn a_manifest_without_any_code_is_named_and_gets_no_finding() {
    let dir = project(&[
        ("Cargo.toml", &manifest("")),
        ("src/main.rs", "fn main() {}\n"),
        ("testdata/Cargo.toml", &manifest("a = \"1\"\nb = \"1\"\n")),
    ]);
    let output = deadcode(dir.path(), &["--lang", "rust", "testdata"]);
    let shown = said(&output);
    assert_eq!(output.status.code(), Some(0), "{shown}");
    assert!(!shown.contains("unused dependency"), "{shown}");
    assert!(shown.contains("its folder holds no Rust file"), "{shown}");
}

#[test]
fn packages_outside_the_workspace_are_named() {
    let dir = project(&[
        ("Cargo.toml", &manifest("")),
        ("src/main.rs", "fn main() {}\n"),
        ("fuzz/Cargo.toml", &manifest("a = \"1\"\n")),
        ("fuzz/src/main.rs", "fn main() {}\n"),
        (
            "web/package.json",
            "{ \"name\": \"web\", \"dependencies\": { \"a\": \"1\" } }\n",
        ),
        ("web/index.js", "console.log(1);\n"),
        ("testdata/Cargo.toml", &manifest("a = \"1\"\n")),
    ]);
    let shown = said(&deadcode(dir.path(), &[]));
    assert!(
        shown.contains("did not look at 2 packages outside the workspace: fuzz, web;"),
        "{shown}"
    );
    let output = deadcode(dir.path(), &["--reporter", "json"]);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let left = report["not_checked"].as_array().unwrap();
    assert_eq!(left.len(), 2, "{report}");
    let shown = said(&deadcode(dir.path(), &["fuzz"]));
    assert!(!shown.contains("did not look at"), "{shown}");
}
