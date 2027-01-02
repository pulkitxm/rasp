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

fn names(root: &Path) -> Vec<String> {
    let found = findings(root).into_iter().map(|found| found.1);
    found.collect()
}

const OUTSIDE: &str = r#"[package]
name = "app"
version = "0.1.0"
build = "../shared/build.rs"

[lib]
path = "../shared/lib.rs"

[[bench]]
name = "speed"
path = "../shared/benches/speed.rs"

[dependencies]
in-lib = "1"
in-module = "1"
in-folder = "1"
in-windows = "1"
in-inline = "1"
in-include = "1"
in-package = "1"
only-beside = "1"
nowhere = "1"

[dev-dependencies]
in-readme = "1"
in-bench = "1"

[build-dependencies]
in-build = "1"
"#;

const MAIN: &str = r#"#[path = "../../shared/other.rs"]
mod other;
#[cfg_attr(windows, path = "../../shared/windows.rs")]
mod system;
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/../shared/table.in"));
fn main() {}
"#;

const LIBRARY: &str = r#"#![doc = include_str!("../app/README.md")]
mod deep;
mod within {
    mod leaf;
}
pub fn x() { in_lib::getpid(); }
"#;

#[test]
fn code_outside_of_the_folder_of_its_package_uses_dependencies() {
    let mut files: Vec<(&str, &str)> = vec![
        ("Cargo.toml", "[workspace]\nmembers = [\"app\"]\n"),
        ("app/Cargo.toml", OUTSIDE),
        ("app/README.md", "```\nin_readme::tempdir();\n```\n"),
        ("app/src/main.rs", MAIN),
        ("shared/lib.rs", LIBRARY),
        ("shared/deep/mod.rs", "pub mod deeper;\nuse in_module::A;\n"),
        ("shared/deep/deeper.rs", "use in_folder::A;\n"),
        ("shared/within/leaf.rs", "use in_inline::A;\n"),
        ("shared/windows.rs", "use in_windows::A;\n"),
        ("shared/build.rs", "fn main() { in_build::Build::new(); }\n"),
        ("shared/other.rs", "use in_package::A;\n"),
        ("shared/table.in", "const A: u8 = in_include::A;\n"),
        ("shared/benches/speed.rs", "use in_bench::A;\n"),
        ("shared/beside.rs", "use only_beside::A;\n"),
    ];
    let vendored: Vec<(String, String)> = OUTSIDE
        .lines()
        .filter_map(|line| line.strip_suffix(" = \"1\""))
        .map(|name| {
            let text = a_crate(name, &name.replace('-', "_"));
            (format!("vendor/{name}/Cargo.toml"), text)
        })
        .collect();
    files.extend(vendored.iter().map(|(name, text)| (&**name, &**text)));
    let dir = project(&files);
    assert_eq!(names(dir.path()), ["nowhere", "only-beside"]);
    drop(deadcode(dir.path(), &["--lang", "rust", "--fix"]));
    let left = std::fs::read_to_string(dir.path().join("app/Cargo.toml")).unwrap();
    let wanted = OUTSIDE.replace("only-beside = \"1\"\nnowhere = \"1\"\n", "");
    assert_eq!(left, wanted);
}

#[test]
fn modules_that_a_macro_names_outside_of_the_package_use_dependencies() {
    let package =
        manifest("used = \"1\"\nunused = \"1\"\n") + "\n[lib]\npath = \"../shared/lib.rs\"\n";
    let dir = project(&[
        ("Cargo.toml", "[workspace]\nmembers = [\"app\"]\n"),
        ("app/Cargo.toml", &package),
        (
            "shared/lib.rs",
            "macro_rules! all { ($($name:ident)*) => { $(mod $name;)* } }\nall!(one two);\n",
        ),
        ("shared/two.rs", "use used::A;\n"),
        ("shared/other/Cargo.toml", &manifest("")),
        ("shared/other/src/lib.rs", "use unused::A;\n"),
    ]);
    assert_eq!(names(dir.path()), ["unused"]);
}

#[test]
fn members_of_a_pattern_with_several_stars_are_looked_at() {
    let member = manifest("unused = \"1\"\n");
    let (one, two) = ("crates/g/one/Cargo.toml", "crates/g/two/Cargo.toml");
    for (pattern, wanted) in [
        ("crates/*/*", vec![one, two]),
        ("./crates/*/*/", vec![one, two]),
        ("crates/**", vec![one, two]),
        ("**/one", vec![one]),
        ("crates/?/t*", vec![two]),
        ("crates/g/[a-o]ne", vec![one]),
        ("*/g/two", vec![two]),
    ] {
        let root = format!("[workspace]\nmembers = [{pattern:?}]\nexclude = [\"crates/h\"]\n");
        let dir = project(&[
            ("Cargo.toml", &root),
            ("crates/README.md", ""),
            (one, &member),
            ("crates/g/one/src/lib.rs", "pub fn a() {}\n"),
            (two, &member),
            ("crates/g/two/src/lib.rs", "pub fn a() {}\n"),
            ("crates/h/one/Cargo.toml", &member),
            ("crates/h/one/src/lib.rs", "pub fn a() {}\n"),
            ("crates/g/target/one/Cargo.toml", &member),
            ("crates/g/target/one/src/lib.rs", "pub fn a() {}\n"),
        ]);
        let found = findings(dir.path()).into_iter().map(|found| found.0);
        assert_eq!(found.collect::<Vec<String>>(), wanted, "{pattern}");
    }
}

#[test]
fn a_dependency_that_generated_code_may_use_is_a_guess_that_fix_keeps() {
    for include in [
        "include!(concat!(env!(\"OUT_DIR\"), \"/bindings.rs\"));\n",
        "tonic::include_proto!(\"shop\");\n",
    ] {
        let dir = project(&[
            ("Cargo.toml", &manifest("prost = \"1\"\n")),
            ("src/lib.rs", include),
            ("vendor/prost/Cargo.toml", &a_crate("prost", "prost")),
        ]);
        let wanted = [("Cargo.toml".to_owned(), "prost".to_owned(), 6, true)];
        assert_eq!(findings(dir.path()), wanted, "{include}");
        let fixed = said(&deadcode(dir.path(), &["--lang", "rust", "--fix"]));
        assert!(
            fixed.contains("kept 1 Rust dependency because a build script writes code"),
            "{fixed}"
        );
        assert!(!fixed.contains("the names of their libraries"), "{fixed}");
        let left = std::fs::read_to_string(dir.path().join("Cargo.toml")).unwrap();
        assert!(left.contains("prost"), "{left}");
    }
}
