#![cfg(feature = "js")]

use std::path::Path;
use std::process::{Command, Output};

fn write(root: &Path, files: &[(&str, &str)]) {
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

fn deadcode(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("deadcode")
        .args(args)
        .current_dir(root)
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap()
}

fn unused(root: &Path, args: &[&str]) -> Vec<String> {
    let output = deadcode(root, &[&["--reporter", "json"], args].concat());
    let report: serde_json::Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&output.stderr)));
    let mut found = Vec::new();
    for issue in report["js"]["issues"].as_array().into_iter().flatten() {
        for dependency in issue["dependencies"].as_array().into_iter().flatten() {
            found.push(format!(
                "{} {}",
                issue["file"].as_str().unwrap(),
                dependency["name"].as_str().unwrap()
            ));
        }
    }
    for finding in report["rust"].as_array().into_iter().flatten() {
        let file = finding["file"].as_str().unwrap().replace('\\', "/");
        found.push(format!("{file} {}", finding["name"].as_str().unwrap()));
    }
    found.sort();
    found
}

fn package(dependency: &str) -> String {
    format!(
        "{{ \"name\": \"p\", \"main\": \"index.js\", \"dependencies\": {{ \"{dependency}\": \"1\" }} }}\n"
    )
}

fn cargo(dependency: &str) -> String {
    format!(
        "[package]\nname = \"p\"\nversion = \"0.1.0\"\n\n[dependencies]\n{dependency} = \"1\"\n"
    )
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    write(dir.path(), files);
    dir
}

const JS: &str = "console.log(1);\n";

const RUST: &str = "fn main() {}\n";

#[test]
fn the_projects_of_every_named_folder_are_analyzed() {
    let dir = project(&[
        ("api/package.json", &package("one")),
        ("api/index.js", JS),
        ("web/app/package.json", &package("two")),
        ("web/app/index.js", JS),
        ("cli/Cargo.toml", &cargo("three")),
        ("cli/src/main.rs", RUST),
        ("docs/a.md", "x\n"),
    ]);
    let all = [
        "api/package.json one",
        "cli/Cargo.toml three",
        "web/app/package.json two",
    ];
    for folders in [["api", "web", "cli", "docs"], ["docs", "cli", "web", "api"]] {
        assert_eq!(unused(dir.path(), &folders), all, "{folders:?}");
        let js = [&["--lang", "js"], folders.as_slice()].concat();
        assert_eq!(unused(dir.path(), &js), [all[0], all[2]], "{folders:?}");
    }
    assert_eq!(unused(dir.path(), &["api"]), [all[0]]);
    let output = deadcode(dir.path(), &["docs", "web/app/none"]);
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn a_project_that_several_named_folders_belong_to_is_analyzed_once() {
    let root = "{ \"name\": \"r\", \"private\": true, \"workspaces\": [\"packages/*\"] }\n";
    let workspace = "[workspace]\nresolver = \"2\"\nmembers = [\"crates/*\"]\n";
    let dir = project(&[
        ("package.json", root),
        ("Cargo.toml", workspace),
        ("packages/a/package.json", &package("one")),
        ("packages/a/index.js", JS),
        ("packages/b/package.json", &package("two")),
        ("packages/b/index.js", JS),
        ("crates/a/Cargo.toml", &cargo("three")),
        ("crates/a/src/main.rs", RUST),
        ("crates/b/Cargo.toml", &cargo("four")),
        ("crates/b/src/main.rs", RUST),
    ]);
    let js = ["packages/a/package.json one", "packages/b/package.json two"];
    let rust = ["crates/a/Cargo.toml three", "crates/b/Cargo.toml four"];
    assert_eq!(unused(dir.path(), &["packages/a", "packages/b"]), js);
    assert_eq!(
        unused(dir.path(), &[".", "packages/b"]),
        [rust, js].concat()
    );
    assert_eq!(unused(dir.path(), &["crates/a", "crates/b"]), rust);
}

#[test]
fn a_named_folder_outside_the_workspace_around_it_is_a_project_of_its_own() {
    let root = "{ \"name\": \"r\", \"private\": true, \"workspaces\": [\"packages/*\"] }\n";
    let workspace =
        "[workspace]\nresolver = \"2\"\nmembers = [\"crates/*\"]\nexclude = [\"fuzz\"]\n";
    let dir = project(&[
        ("package.json", root),
        ("Cargo.toml", workspace),
        ("packages/a/package.json", &package("one")),
        ("packages/a/index.js", JS),
        ("tools/x/package.json", &package("two")),
        ("tools/x/index.js", JS),
        ("crates/a/Cargo.toml", &cargo("three")),
        ("crates/a/src/main.rs", RUST),
        ("fuzz/Cargo.toml", &cargo("four")),
        ("fuzz/src/main.rs", RUST),
        ("loose/Cargo.toml", &cargo("five")),
        ("loose/src/main.rs", RUST),
    ]);
    for (folder, found) in [
        ("tools/x", "tools/x/package.json two"),
        ("fuzz", "fuzz/Cargo.toml four"),
        ("loose", "loose/Cargo.toml five"),
        ("packages/a", "packages/a/package.json one"),
        ("crates/a", "crates/a/Cargo.toml three"),
    ] {
        assert_eq!(unused(dir.path(), &[folder]), [found], "{folder}");
        let code = deadcode(dir.path(), &[folder]).status.code();
        assert_eq!(code, Some(1), "{folder}");
        let (_, in_it) = found.rsplit_once('/').unwrap();
        let inside = dir.path().join(folder);
        assert_eq!(deadcode(&inside, &[]).status.code(), Some(1), "{folder}");
        if !folder.ends_with("/a") {
            assert_eq!(unused(&inside, &[]), [in_it], "{folder}");
        }
    }
    assert_eq!(
        unused(dir.path(), &["fuzz", "crates/a", "tools/x", "packages/a"]),
        [
            "crates/a/Cargo.toml three",
            "fuzz/Cargo.toml four",
            "packages/a/package.json one",
            "tools/x/package.json two",
        ]
    );
    assert_eq!(
        unused(dir.path(), &["tools/x", "."]),
        [
            "crates/a/Cargo.toml three",
            "packages/a/package.json one",
            "tools/x/package.json two",
        ]
    );
}

#[test]
fn fixing_several_named_folders_changes_each_of_them() {
    let dir = project(&[
        ("api/Cargo.toml", &cargo("one")),
        ("api/src/main.rs", RUST),
        ("web/Cargo.toml", &cargo("two")),
        ("web/src/main.rs", RUST),
        ("api/vendor/one/Cargo.toml", "[package]\nname = \"one\"\n"),
        ("web/vendor/two/Cargo.toml", "[package]\nname = \"two\"\n"),
    ]);
    let output = deadcode(dir.path(), &["--fix", "api", "web"]);
    assert_eq!(output.status.code(), Some(0));
    for (folder, dependency) in [("api", "one"), ("web", "two")] {
        let text = std::fs::read_to_string(dir.path().join(folder).join("Cargo.toml")).unwrap();
        assert!(!text.contains(dependency), "{text}");
    }
}

#[test]
fn projects_in_hidden_folders_count_without_a_manifest_at_the_root() {
    let dir = project(&[
        (".github/actions/a/package.json", &package("one")),
        (".github/actions/a/index.js", JS),
        (".tools/cli/Cargo.toml", &cargo("two")),
        (".tools/cli/src/main.rs", RUST),
        ("web/package.json", &package("three")),
        ("web/index.js", JS),
        (".next/package.json", &package("four")),
        (".next/index.js", JS),
    ]);
    assert_eq!(
        unused(dir.path(), &[]),
        [
            ".github/actions/a/package.json one",
            ".tools/cli/Cargo.toml two",
            "web/package.json three"
        ]
    );
}

#[cfg(unix)]
#[test]
fn a_pipe_named_like_a_style_sheet_or_a_page_holds_nothing_up() {
    for name in ["a.css", "pages/a.html", "a.vue", "a.py"] {
        let dir = project(&[("package.json", &package("left")), ("index.js", "")]);
        let pipe = dir.path().join(name);
        std::fs::create_dir_all(pipe.parent().unwrap()).unwrap();
        nix::unistd::mkfifo(&pipe, nix::sys::stat::Mode::S_IRWXU).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["deadcode", "--reporter", "json"])
            .current_dir(dir.path())
            .env("RASP_NO_CACHE", "1")
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if std::time::Instant::now() > end {
                child.kill().unwrap();
                _ = child.wait().unwrap();
                panic!("rasp waits for {name}");
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        assert_eq!(status.code(), Some(1), "{name}");
        assert_eq!(unused(dir.path(), &[]), ["package.json left"], "{name}");
    }
}
