use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

const FILES: &[(&str, &str)] = &[
    (
        "Cargo.toml",
        "[workspace]\nmembers = [\"app\"]\nresolver = \"3\"\n\n[workspace.package]\nedition = \"2024\"\n",
    ),
    (
        "app/Cargo.toml",
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition.workspace = true\n",
    ),
    ("rustfmt.toml", "max_width = 70\n"),
    (
        "app/src/main.rs",
        "mod util;\nfn main(){\n    let v:Vec<i32>=vec![1,2,3];\n    if v.len() == 0 { println!(\"empty\"); }\n    let unused = 5;\n    println!(\"{}\", util::double(v.iter().map(|x| x.clone()).sum()));\n}\n",
    ),
    (
        "app/src/util.rs",
        "pub fn double(x:i32)->i32{ return x*2 }\npub fn label(name: &String) -> String { format!(\"{}\", name) }\n",
    ),
];

const SPLIT_FILES: &[(&str, &str)] = &[
    (
        "Cargo.toml",
        "[workspace]\nmembers = [\"alpha\", \"beta\"]\nresolver = \"3\"\n\n[workspace.package]\nedition = \"2024\"\n",
    ),
    (
        "alpha/Cargo.toml",
        "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition.workspace = true\n",
    ),
    (
        "alpha/src/lib.rs",
        "#![deny(clippy::needless_return)]\npub fn one() -> i32 {\n    return 1;\n}\n",
    ),
    (
        "beta/Cargo.toml",
        "[package]\nname = \"beta\"\nversion = \"0.1.0\"\nedition.workspace = true\n",
    ),
    (
        "beta/src/lib.rs",
        "pub fn two(name: &String) -> usize {\n    name.len()\n}\n",
    ),
];

type Key = (String, u64, u64, String);

fn cargo() -> Option<PathBuf> {
    let found = Command::new("cargo")
        .args(["clippy", "--version"])
        .output()
        .is_ok_and(|o| o.status.success());
    if found {
        return Some(PathBuf::from("cargo"));
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "cargo clippy must be installed in CI"
    );
    None
}

fn project(name: &str) -> (tempfile::TempDir, PathBuf) {
    project_with(name, FILES)
}

fn project_with(name: &str, files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    _ = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&root)
        .status()
        .unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    std::fs::write(root.join(".gitignore"), format!("/target\n# {name}\n")).unwrap();
    (dir, root)
}

fn rasp(root: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("CARGO_BUILD_JOBS", "1")
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn official(cargo: &Path, root: &Path, args: &[&str]) -> std::process::Output {
    Command::new(cargo)
        .args(args)
        .current_dir(root)
        .env("CARGO_BUILD_JOBS", "1")
        .env("CARGO_TERM_COLOR", "never")
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap()
}

#[test]
fn fmt_matches_cargo_fmt() {
    let Some(cargo) = cargo() else {
        return;
    };
    let (_expected_dir, expected) = project("fmt-expected");
    assert!(
        official(&cargo, &expected, &["fmt", "--all"])
            .status
            .success()
    );
    let (_dir, root) = project("fmt");
    let output = rasp(&root, &["fmt", "."]);
    assert!(
        output.status.success(),
        "rasp fmt failed: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    for (rel, original) in FILES.iter().filter(|(rel, _)| rel.ends_with("rs")) {
        let got = std::fs::read_to_string(root.join(rel)).unwrap();
        assert_ne!(got, *original, "{rel} was reformatted");
        assert_eq!(
            got,
            std::fs::read_to_string(expected.join(rel)).unwrap(),
            "{rel} differs from cargo fmt"
        );
    }
}

#[test]
fn fmt_leaves_the_files_that_rustfmt_toml_ignores() {
    if cargo().is_none() {
        return;
    }
    let untidy = "pub fn  value( )->i32{ 1 }\n";
    let (_dir, root) = project_with(
        "fmt-ignore",
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            (
                "rustfmt.toml",
                "ignore = [\"src/generated\", \"/bindings.rs\", \"*_pb.rs\"]\n",
            ),
            ("src/lib.rs", untidy),
            ("src/bindings.rs", untidy),
            ("src/generated/api.rs", untidy),
            ("src/user_pb.rs", untidy),
            ("bindings.rs", untidy),
            ("nested/.rustfmt.toml", "max_width = 80\n"),
            ("nested/user_pb.rs", untidy),
        ],
    );
    let output = rasp(&root, &["fmt", "."]);
    assert!(
        output.status.success(),
        "rasp fmt failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let changed = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap() != untidy;
    for rel in ["src/lib.rs", "src/bindings.rs", "nested/user_pb.rs"] {
        assert!(changed(rel), "{rel} is formatted");
    }
    for rel in ["src/generated/api.rs", "src/user_pb.rs", "bindings.rs"] {
        assert!(!changed(rel), "{rel} is ignored by rustfmt.toml");
    }
}

fn clippy_findings(cargo: &Path, root: &Path) -> BTreeSet<Key> {
    let output = official(
        cargo,
        root,
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--keep-going",
            "--message-format=json",
        ],
    );
    let mut keys = BTreeSet::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let value: serde_json::Value = serde_json::from_str(line).unwrap();
        if value["reason"] != "compiler-message" {
            continue;
        }
        let message = &value["message"];
        if !matches!(message["level"].as_str(), Some("error" | "warning")) {
            continue;
        }
        let Some(span) = message["spans"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["is_primary"] == true)
        else {
            continue;
        };
        let code = message["code"]["code"].as_str().unwrap_or("rustc");
        let rule = code
            .strip_prefix("clippy::")
            .map_or_else(|| format!("rustc/{code}"), |lint| format!("clippy/{lint}"));
        _ = keys.insert((
            span["file_name"].as_str().unwrap().replace('\\', "/"),
            span["line_start"].as_u64().unwrap(),
            span["column_start"].as_u64().unwrap(),
            rule,
        ));
    }
    keys
}

#[test]
fn fmt_names_the_options_only_nightly_rustfmt_reads() {
    if cargo().is_none() {
        return;
    }
    let version = Command::new("rustfmt").arg("--version").output().unwrap();
    if String::from_utf8_lossy(&version.stdout).contains("nightly") {
        return;
    }
    let (_dir, root) = project_with(
        "nightly-options",
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            (
                "rustfmt.toml",
                "max_width = 80\ngroup_imports = \"StdExternalCrate\"\nimports_granularity = \"Crate\"\n",
            ),
            ("src/lib.rs", "pub mod other;\npub fn  one() {}\n"),
            ("src/other.rs", "pub fn  two() {}\n"),
            ("broken/src/lib.rs", "pub fn three( {}\n"),
        ],
    );
    let output = rasp(&root, &["fmt", "."]);
    let shown = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    let note = "only nightly rustfmt reads group_imports and imports_granularity";
    assert_eq!(shown.matches(note).count(), 1, "one note: {shown}");
    assert!(!shown.contains("max_width"), "stable options work: {shown}");
    assert!(
        !shown.contains("can't set"),
        "the parse error comes without the option warnings: {shown}"
    );
}

fn rasp_findings(root: &Path) -> BTreeSet<Key> {
    let output = rasp(root, &["lint", "--output-format", "json", "."]);
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "rasp lint printed invalid JSON ({e}): {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    });
    let found: Vec<Key> = value["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["path"].as_str().unwrap().to_owned(),
                d["line"].as_u64().unwrap(),
                d["column"].as_u64().unwrap(),
                d["rule"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    let unique: BTreeSet<Key> = found.iter().cloned().collect();
    assert_eq!(
        found.len(),
        unique.len(),
        "each finding is reported once, like cargo's own output: {found:?}"
    );
    unique
}

#[test]
fn fmt_treats_windows_line_endings_as_cargo_fmt_does() {
    let Some(cargo) = cargo() else {
        return;
    };
    let clean = "pub fn one() -> u8 {\r\n    1\r\n}\r\n";
    let untidy = "pub fn  two() -> u8 {\r\n    2\r\n}\r\n";
    let manifest = "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    let marked = "\u{feff}pub fn three() -> u8 {\r\n    3\r\n}\r\n";
    let untidy_marked = "\u{feff}pub fn  four() -> u8 {\n    4\n}\n";
    for style in ["Auto", "Unix", "Windows"] {
        let config = format!("newline_style = \"{style}\"\n");
        let files = [
            ("Cargo.toml", manifest),
            ("rustfmt.toml", config.as_str()),
            (
                "src/lib.rs",
                "pub mod clean;\npub mod marked;\npub mod untidy;\npub mod untidy_marked;\n",
            ),
            ("src/clean.rs", clean),
            ("src/untidy.rs", untidy),
            ("src/marked.rs", marked),
            ("src/untidy_marked.rs", untidy_marked),
        ];
        let (_expected_dir, expected) = project_with("crlf-expected", &files);
        assert!(official(&cargo, &expected, &["fmt"]).status.success());
        let (_dir, root) = project_with("crlf", &files);
        let output = rasp(&root, &["fmt", "src"]);
        assert!(output.status.success(), "{output:?}");
        for (rel, _) in &files[2..] {
            assert_eq!(
                std::fs::read_to_string(root.join(rel)).unwrap(),
                std::fs::read_to_string(expected.join(rel)).unwrap(),
                "{style}: {rel} differs from cargo fmt"
            );
        }
    }
}

#[test]
fn fmt_reads_newline_style_from_the_directory_of_the_file() {
    let Some(cargo) = cargo() else {
        return;
    };
    let script = "fn main() {\r\n    println!(\"hi\");\r\n}\r\n";
    let manifest = "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    for (outer, inner) in [("Auto", "Unix"), ("Unix", "Auto")] {
        let above = format!("newline_style = \"{outer}\"\n");
        let beside = format!("newline_style = \"{inner}\"\n");
        let files = [
            ("rustfmt.toml", above.as_str()),
            ("demo/rustfmt.toml", beside.as_str()),
            ("demo/Cargo.toml", manifest),
            ("demo/src/lib.rs", "pub fn one() {}\n"),
            ("demo/build.rs", script),
        ];
        let (_expected_dir, expected) = project_with("crlf-beside-expected", &files);
        assert!(
            official(&cargo, &expected.join("demo"), &["fmt"])
                .status
                .success()
        );
        let (_dir, root) = project_with("crlf-beside", &files);
        let output = rasp(&root, &["fmt", "demo/build.rs"]);
        assert!(output.status.success(), "{output:?}");
        assert_eq!(
            std::fs::read_to_string(root.join("demo/build.rs")).unwrap(),
            std::fs::read_to_string(expected.join("demo/build.rs")).unwrap(),
            "{inner} beside the file, {outer} above it"
        );
    }
}

#[test]
fn lint_matches_cargo_clippy() {
    let Some(cargo) = cargo() else {
        return;
    };
    let (_dir, root) = project("lint");
    let want = clippy_findings(&cargo, &root);
    assert!(
        want.iter().any(|k| k.3.starts_with("clippy/")),
        "clippy lints fire: {want:?}"
    );
    assert!(
        want.iter().any(|k| k.3 == "rustc/unused_variables"),
        "rustc lints fire: {want:?}"
    );
    assert_eq!(rasp_findings(&root), want);
}

#[test]
fn fmt_uses_the_workspace_edition_for_a_test_kept_beside_the_crates() {
    let Some(cargo) = cargo() else {
        return;
    };
    let shared = "use std::{u16::MAX, thread::sleep, thread::Builder};\n";
    let files = [
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"member\"]\nresolver = \"3\"\n\n[workspace.package]\nedition = \"2024\"\n",
        ),
        (
            "member/Cargo.toml",
            "[package]\nname = \"member\"\nversion = \"0.1.0\"\nedition.workspace = true\n\n[[test]]\nname = \"shared\"\npath = \"../tests/shared.rs\"\n",
        ),
        ("member/src/lib.rs", ""),
        ("tests/shared.rs", shared),
    ];
    let (_expected_dir, expected) = project_with("shared-expected", &files);
    assert!(
        official(&cargo, &expected, &["fmt", "--all"])
            .status
            .success()
    );
    let (_dir, root) = project_with("shared", &files);
    drop(rasp(&root, &["fmt", "tests"]));
    assert_eq!(
        std::fs::read_to_string(root.join("tests/shared.rs")).unwrap(),
        std::fs::read_to_string(expected.join("tests/shared.rs")).unwrap()
    );
}

#[test]
fn fmt_uses_the_edition_a_workspace_root_package_inherits_from_itself() {
    if cargo().is_none() {
        return;
    }
    let source = "use std::{u8, u16};\n\npub fn first(value: Option<u8>) -> u8 {\n    if let Some(value) = value\n        && value > 1\n    {\n        return value;\n    }\n    0\n}\n";
    let (_dir, root) = project_with(
        "root-package",
        &[
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"member\"]\n\n[workspace.package]\nedition = \"2024\"\n\n[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition.workspace = true\n",
            ),
            ("src/lib.rs", source),
            (
                "member/Cargo.toml",
                "[package]\nname = \"member\"\nversion = \"0.1.0\"\nedition.workspace = true\n",
            ),
            ("member/src/lib.rs", source),
            (
                "apart/Cargo.toml",
                "[package]\nname = \"apart\"\nversion = \"0.1.0\"\nedition.workspace = true\nworkspace = \"../other\"\n",
            ),
            ("apart/src/lib.rs", source),
            (
                "other/Cargo.toml",
                "[workspace]\nmembers = [\"../apart\"]\n\n[workspace.package]\nedition = \"2024\"\n",
            ),
        ],
    );
    let output = rasp(&root, &["fmt", "--check", "."]);
    assert!(
        output.status.success(),
        "files cargo fmt calls clean are left alone: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn lint_reports_crates_checked_after_a_failing_one() {
    let Some(cargo) = cargo() else {
        return;
    };
    let (_dir, root) = project_with("split", SPLIT_FILES);
    let want = clippy_findings(&cargo, &root);
    assert!(
        want.iter().any(|k| k.0 == "beta/src/lib.rs"),
        "the crate after the failing one is checked: {want:?}"
    );
    assert_eq!(rasp_findings(&root), want);
}

const UNTIDY: &str = "pub fn owned(name: &str) -> String {\n    return name.to_owned();\n}\n";

#[test]
fn lint_fix_writes_only_the_files_it_was_given() {
    if cargo().is_none() {
        return;
    }
    let (_dir, root) = project_with(
        "fix-scope",
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            (
                "src/lib.rs",
                "pub mod asked;\npub mod generated;\npub mod other;\n",
            ),
            ("src/asked.rs", UNTIDY),
            ("src/generated.rs", UNTIDY),
            ("src/other.rs", UNTIDY),
        ],
    );
    std::fs::write(root.join(".gitignore"), "/target\n/src/generated.rs\n").unwrap();
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
    let opened = std::fs::File::open(root.join("src/asked.rs")).unwrap();
    drop(rasp(&root, &["lint", "--fix", "src/asked.rs"]));
    assert_ne!(read("src/asked.rs"), UNTIDY);
    assert_eq!(std::io::read_to_string(opened).unwrap(), UNTIDY);
    assert_eq!(read("src/other.rs"), UNTIDY);
    assert_eq!(read("src/generated.rs"), UNTIDY);
    drop(rasp(&root, &["lint", "--fix", "."]));
    assert_ne!(read("src/other.rs"), UNTIDY);
    assert_eq!(read("src/generated.rs"), UNTIDY);
}

#[test]
fn lint_fix_takes_back_a_fix_that_stops_a_target_from_compiling() {
    if cargo().is_none() {
        return;
    }
    let library = "use std::fmt::Debug;\n\npub mod asked;\n\npub fn one() -> u8 {\n    1\n}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n\n    fn show<T: Debug>(value: T) -> String {\n        format!(\"{value:?}\")\n    }\n\n    #[test]\n    fn shows() {\n        assert_eq!(show(one()), \"1\");\n    }\n}\n";
    let (_dir, root) = project_with(
        "fix-breaks",
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("src/lib.rs", library),
            ("src/asked.rs", UNTIDY),
        ],
    );
    drop(rasp(&root, &["lint", "--fix", "."]));
    assert_ne!(
        std::fs::read_to_string(root.join("src/asked.rs")).unwrap(),
        UNTIDY
    );
    assert_eq!(
        std::fs::read_to_string(root.join("src/lib.rs")).unwrap(),
        library
    );
}

#[test]
fn lint_fix_matches_cargo_clippy_fix() {
    let Some(cargo) = cargo() else {
        return;
    };
    let (_expected_dir, expected) = project("fix-expected");
    drop(official(
        &cargo,
        &expected,
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--message-format=json",
            "--fix",
            "--allow-dirty",
            "--allow-staged",
            "--allow-no-vcs",
        ],
    ));
    let (_dir, root) = project("fix");
    drop(rasp(&root, &["lint", "--fix", "."]));
    let mut changed = 0;
    for (rel, original) in FILES {
        let got = std::fs::read_to_string(root.join(rel)).unwrap();
        changed += usize::from(got != *original);
        assert_eq!(
            got,
            std::fs::read_to_string(expected.join(rel)).unwrap(),
            "{rel} differs from cargo clippy --fix"
        );
    }
    assert!(changed > 0, "clippy fixed something");
}

const STALE_FILES: &[(&str, &str)] = &[
    (
        "Cargo.toml",
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\nhelper = { path = \"helper\" }\n",
    ),
    (
        "Cargo.lock",
        "version = 4\n\n[[package]]\nname = \"demo\"\nversion = \"0.1.0\"\n",
    ),
    (
        "src/lib.rs",
        "pub fn one() -> usize {\n    helper::one()\n}\n",
    ),
    (
        "helper/Cargo.toml",
        "[package]\nname = \"helper\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    ),
    (
        "helper/src/lib.rs",
        "pub fn one() -> usize {\n    return 1;\n}\n",
    ),
];

fn git_in(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(["-c", "user.email=dev@example.com", "-c", "user.name=Dev"])
        .args(args)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}");
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn lint_leaves_the_tree_alone_and_says_a_lockfile_is_out_of_date() {
    if cargo().is_none() {
        return;
    }
    let (_dir, root) = project_with("stale", STALE_FILES);
    drop(git_in(&root, &["add", "-A"]));
    drop(git_in(&root, &["commit", "-qm", "init"]));
    let cache = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json", "."])
        .current_dir(&root)
        .env("CARGO_BUILD_JOBS", "1")
        .env("RASP_CACHE_DIR", cache.path())
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let rules: Vec<(&str, &str)> = value["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| (d["rule"].as_str().unwrap(), d["path"].as_str().unwrap()))
        .collect();
    assert!(rules.contains(&("cargo/lockfile", "Cargo.lock")), "{value}");
    assert!(
        rules.contains(&("clippy/needless_return", "helper/src/lib.rs")),
        "{value}"
    );
    assert_eq!(
        git_in(&root, &["status", "--porcelain", "--untracked-files=all"]),
        ""
    );
}

fn rasp_cached(root: &Path, cache: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("CARGO_BUILD_JOBS", "1")
        .env("RASP_CACHE_DIR", cache)
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

#[test]
fn cache_clean_removes_the_cargo_builds_lint_made() {
    if cargo().is_none() {
        return;
    }
    let (_dir, root) = project_with("builds", STALE_FILES);
    let cache = tempfile::tempdir().unwrap();
    let builds = cache.path().join("cargo-target");
    let stats = |root: &Path| -> serde_json::Value {
        serde_json::from_slice(
            &rasp_cached(root, cache.path(), &["cache", "stats", "--json"]).stdout,
        )
        .unwrap()
    };
    drop(rasp_cached(&root, cache.path(), &["lint", "."]));
    assert!(builds.is_dir(), "the helper crate builds in the cache");
    let before = stats(&root);
    assert_eq!(before["cargo_builds"]["count"], 1, "{before}");
    assert!(
        before["cargo_builds"]["bytes"].as_u64().unwrap() > 0,
        "{before}"
    );
    let text =
        String::from_utf8_lossy(&rasp_cached(&root, cache.path(), &["cache", "stats"]).stdout)
            .into_owned();
    assert!(text.contains("cargo     1 build, "), "{text}");
    let cleaned = rasp_cached(&root, cache.path(), &["cache", "clean"]);
    let cleaned = String::from_utf8_lossy(&cleaned.stdout);
    assert!(cleaned.contains("removed cargo builds in "), "{cleaned}");
    assert_eq!(stats(&root)["cargo_builds"]["count"], 0);
    drop(rasp_cached(&root, cache.path(), &["lint", "."]));
    assert!(builds.is_dir(), "built again");
    let (_other, other) = project_with("other", FILES);
    drop(rasp_cached(
        &other,
        cache.path(),
        &["cache", "clean", "--all"],
    ));
    assert!(!builds.exists(), "--all removes every cargo build");
}

#[test]
fn lint_builds_an_ignored_target_in_the_cache_not_the_project() {
    if cargo().is_none() {
        return;
    }
    let (_dir, root) = project_with("ignored", FILES);
    std::fs::write(root.join("tool.py"), "import os\n").unwrap();
    let cache = tempfile::tempdir().unwrap();
    drop(rasp_cached(&root, cache.path(), &["lint", "."]));
    assert!(!root.join("target").exists(), "no build in the project");
    assert!(
        !root.join(".ruff_cache").exists(),
        "no ruff cache in the project"
    );
    assert!(
        cache.path().join("cargo-target").is_dir(),
        "the build is in the cache"
    );
    assert!(
        cache.path().join("ruff").is_dir(),
        "ruff's cache is in the cache"
    );
    let stats: serde_json::Value = serde_json::from_slice(
        &rasp_cached(&root, cache.path(), &["cache", "stats", "--json"]).stdout,
    )
    .unwrap();
    assert_eq!(stats["cargo_builds"]["count"], 1, "{stats}");
    assert!(stats["ruff_bytes"].as_u64().unwrap() > 0, "{stats}");
    drop(rasp_cached(&root, cache.path(), &["cache", "clean"]));
    assert!(
        !cache.path().join("ruff").exists(),
        "cache clean removes ruff's cache"
    );
}

#[test]
fn lint_reuses_a_target_the_project_already_has() {
    if cargo().is_none() {
        return;
    }
    let (_dir, root) = project_with("existing", FILES);
    std::fs::create_dir_all(root.join("target")).unwrap();
    let cache = tempfile::tempdir().unwrap();
    drop(rasp_cached(&root, cache.path(), &["lint", "."]));
    assert!(
        root.join("target/debug").is_dir(),
        "clippy used the existing target"
    );
    let builds = std::fs::read_dir(cache.path().join("cargo-target"))
        .into_iter()
        .flatten()
        .flatten()
        .flat_map(|repo| {
            std::fs::read_dir(repo.path())
                .into_iter()
                .flatten()
                .flatten()
        })
        .filter(|entry| entry.path().is_dir())
        .count();
    assert_eq!(builds, 0, "no second build in the cache");
}

const BROKEN_FILES: &[(&str, &str)] = &[
    (
        "good/Cargo.toml",
        "[package]\nname = \"good\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    ),
    (
        "good/src/lib.rs",
        "pub fn one() -> i32 {\n    return 1;\n}\n",
    ),
    (
        "bad/Cargo.toml",
        "[package]\nname = \"bad\"\nversion = \"0.1.0\"\nedition = \"2099\"\n",
    ),
    (
        "bad/src/lib.rs",
        "pub fn two() -> i32 {\n    return 2;\n}\n",
    ),
];

#[test]
fn lint_says_when_cargo_cannot_read_a_manifest() {
    let Some(_) = cargo() else {
        return;
    };
    let (_dir, root) = project_with("broken", BROKEN_FILES);
    let output = rasp(&root, &["lint", "--output-format", "json", "."]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stdout.contains("\"complete\": false")
            && stderr.contains("clippy could not lint bad/Cargo.toml"),
        "a crate clippy never checked is not reported as clean: {stdout}{stderr}"
    );
    assert!(
        stdout.contains("good/src/lib.rs"),
        "the other crate is still linted: {stdout}{stderr}"
    );
}

#[test]
fn lint_says_when_a_build_script_stops_clippy() {
    let Some(_) = cargo() else {
        return;
    };
    let (_dir, root) = project_with("stopped", SPLIT_FILES);
    std::fs::write(
        root.join("alpha/build.rs"),
        "fn main() { panic!(\"no\") }\n",
    )
    .unwrap();
    let output = rasp(&root, &["lint", "--output-format", "json", "."]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stdout.contains("\"complete\": false")
            && stderr
                .contains("clippy could not lint alpha/Cargo.toml: failed to run custom build"),
        "a crate clippy never checked is not reported as clean: {stdout}{stderr}"
    );
    assert!(
        !stderr.contains("clippy could not lint beta"),
        "the other crate was checked: {stderr}"
    );
    assert!(
        stdout.contains("beta/src/lib.rs"),
        "the findings of the other crate stay: {stdout}{stderr}"
    );
}

fn linted(root: &Path, targets: &[&str]) -> (Option<i32>, String, String) {
    let output = rasp(
        root,
        &[&["lint", "--output-format", "json"], targets].concat(),
    );
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

const MISTYPED: &str = "pub fn two() -> i32 {\n    \"two\"\n}\n";

#[test]
fn lint_says_when_a_file_it_was_not_given_stops_the_crate() {
    let Some(_) = cargo() else {
        return;
    };
    let (_dir, root) = project_with(
        "stopped-by-another-file",
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("src/lib.rs", "pub mod a;\npub mod b;\n"),
            ("src/a.rs", "pub fn one() -> i32 {\n    return 1;\n}\n"),
            ("src/b.rs", MISTYPED),
            ("tests/broken.rs", ""),
            ("tests/fine.rs", ""),
        ],
    );
    let (code, stdout, stderr) = linted(&root, &["src/a.rs"]);
    assert_eq!(code, Some(2), "{stdout}{stderr}");
    assert!(
        stderr.contains("clippy could not lint Cargo.toml: src/b.rs:2:5 has an error that stops it: mismatched types"),
        "{stdout}{stderr}"
    );
    let (code, stdout, stderr) = linted(&root, &["."]);
    assert_eq!(code, Some(1), "{stdout}{stderr}");
    assert!(stdout.contains("rustc/E0308"), "{stdout}{stderr}");
    assert!(
        !stderr.contains("could not lint"),
        "the reported error says why: {stderr}"
    );
    std::fs::write(root.join("src/b.rs"), "").unwrap();
    std::fs::write(root.join("tests/broken.rs"), MISTYPED).unwrap();
    for target in ["src/a.rs", "tests/fine.rs"] {
        let (code, stdout, stderr) = linted(&root, &[target]);
        assert!(
            code != Some(2) && !stderr.contains("could not lint"),
            "clippy checked {target}: {stdout}{stderr}"
        );
    }
}

#[test]
fn lint_tells_the_targets_of_a_package_apart() {
    let Some(_) = cargo() else {
        return;
    };
    let (_dir, root) = project_with(
        "targets",
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[features]\ndefault = [\"cli\"]\ncli = []\noff = []\n\n[[bin]]\nname = \"tool\"\npath = \"tool/main.rs\"\nrequired-features = [\"cli\"]\n\n[[bin]]\nname = \"unused\"\npath = \"unused/main.rs\"\nrequired-features = [\"off\"]\n",
            ),
            (
                "src/lib.rs",
                "#[path = \"../shared.rs\"]\npub mod shared;\n",
            ),
            (
                "tool/main.rs",
                "mod mistyped;\n#[path = \"../shared.rs\"]\nmod shared;\nfn main() {\n    println!(\"{}{}\", mistyped::two(), shared::one());\n}\n",
            ),
            ("tool/mistyped.rs", MISTYPED),
            ("unused/main.rs", "fn main() {}\n"),
            ("shared.rs", "pub fn one() -> i32 {\n    1\n}\n"),
        ],
    );
    let (code, stdout, stderr) = linted(&root, &["tool/main.rs"]);
    assert_eq!(code, Some(2), "{stdout}{stderr}");
    assert!(
        stderr.contains("clippy could not lint Cargo.toml: tool/mistyped.rs:2:5 has an error that stops it: mismatched types"),
        "{stdout}{stderr}"
    );
    std::fs::write(
        root.join("tool/mistyped.rs"),
        "pub fn two() -> i32 {\n    2\n}\n",
    )
    .unwrap();
    std::fs::write(
        root.join("shared.rs"),
        "#![deny(clippy::needless_return)]\npub fn one() -> i32 {\n    return 1;\n}\n",
    )
    .unwrap();
    let (code, stdout, stderr) = linted(&root, &["tool/main.rs"]);
    assert!(
        code == Some(2)
            && stderr.contains("clippy could not lint Cargo.toml: shared.rs:3:5 has an error that stops it: unneeded `return`"),
        "cargo never started this one: {stdout}{stderr}"
    );
    let (code, stdout, stderr) = linted(&root, &["unused/main.rs"]);
    assert!(
        code == Some(0) && !stderr.contains("could not lint"),
        "its feature is off, so cargo never builds it: {stdout}{stderr}"
    );
}

#[test]
fn lint_knows_the_features_that_other_crates_turn_on() {
    let Some(_) = cargo() else {
        return;
    };
    let (_dir, root) = project_with(
        "features",
        &[
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"tool\", \"user\"]\nresolver = \"3\"\n",
            ),
            (
                "tool/Cargo.toml",
                "[package]\nname = \"tool\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[features]\nall = [\"cli\"]\ncli = []\n\n[[bin]]\nname = \"tool\"\nrequired-features = [\"cli\"]\n",
            ),
            (
                "tool/src/lib.rs",
                "#![deny(clippy::needless_return)]\npub fn one() -> i32 {\n    return 1;\n}\n",
            ),
            ("tool/src/main.rs", "fn main() {}\n"),
            (
                "user/Cargo.toml",
                "[package]\nname = \"user\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nrenamed = { path = \"../tool\", package = \"tool\" }\n\n[features]\ndefault = [\"renamed/all\"]\n",
            ),
            ("user/src/lib.rs", ""),
        ],
    );
    let (code, stdout, stderr) = linted(&root, &["tool/src/main.rs"]);
    assert!(
        code == Some(2) && stderr.contains("clippy could not lint tool/Cargo.toml"),
        "{stdout}{stderr}"
    );
}

#[test]
fn lint_says_what_a_finding_that_is_turned_off_kept_from_being_checked() {
    let Some(_) = cargo() else {
        return;
    };
    let (_dir, root) = project_with(
        "turned-off",
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[lints.clippy]\nneedless_return = \"deny\"\n",
            ),
            (
                "rasp.toml",
                "[rules]\n\"clippy/needless_return\" = \"off\"\n",
            ),
            ("src/lib.rs", "pub fn one() -> i32 {\n    return 1;\n}\n"),
            ("tests/a.rs", "#[test]\nfn a() {}\n"),
        ],
    );
    let (code, stdout, stderr) = linted(&root, &["src/lib.rs", "tests/a.rs"]);
    assert!(
        code == Some(2)
            && stderr.contains("clippy could not lint Cargo.toml: src/lib.rs:2:5 has an error that stops it: unneeded `return`"),
        "{stdout}{stderr}"
    );
}

#[test]
fn lint_reads_the_target_folder_from_the_workspace_and_not_from_a_member() {
    let Some(_) = cargo() else {
        return;
    };
    let (_dir, root) = project_with(
        "member-config",
        &[
            (
                "nested/Cargo.toml",
                "[workspace]\nmembers = [\"member\"]\nresolver = \"3\"\n",
            ),
            (
                "nested/member/Cargo.toml",
                "[package]\nname = \"member\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            (
                "nested/member/src/lib.rs",
                "pub fn one() -> i32 {\n    return 1;\n}\n",
            ),
            (
                "nested/member/.cargo/config.toml",
                "[build]\ntarget-dir = \"out\"\n",
            ),
            ("nested/member/out/kept", ""),
        ],
    );
    let cache = tempfile::tempdir().unwrap();
    let output = rasp_cached(&root, cache.path(), &["lint", "."]);
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("needless_return"),
        "{output:?}"
    );
    assert!(!root.join("nested/target").exists(), "{output:?}");
}

const DEPENDENT_FILES: &[(&str, &str)] = &[
    (
        "Cargo.toml",
        "[workspace]\nmembers = [\"alpha\", \"beta\", \"gamma\"]\nresolver = \"3\"\n",
    ),
    (
        "alpha/Cargo.toml",
        "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nbeta = { path = \"../beta\" }\n",
    ),
    ("alpha/src/lib.rs", "pub fn one() {}\n"),
    (
        "beta/Cargo.toml",
        "[package]\nname = \"beta\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    ),
    (
        "beta/src/lib.rs",
        "#![deny(clippy::needless_return)]\npub fn one() -> i32 {\n    return 1;\n}\n",
    ),
    (
        "gamma/Cargo.toml",
        "[package]\nname = \"gamma\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    ),
    ("gamma/src/lib.rs", "pub fn one() {}\n"),
    ("gamma/build.rs", "fn main() { panic!(\"no\") }\n"),
];

#[test]
fn lint_names_every_crate_that_another_crate_kept_from_being_checked() {
    let Some(_) = cargo() else {
        return;
    };
    let (_dir, root) = project_with("dependent", DEPENDENT_FILES);
    let (_, stdout, stderr) = linted(&root, &["."]);
    assert!(stdout.contains("clippy/needless_return"), "{stdout}");
    assert!(stdout.contains("\"complete\": false"), "{stdout}");
    assert!(
        stderr.contains(
            "clippy could not lint gamma/Cargo.toml: failed to run custom build command for `gamma"
        ),
        "{stderr}"
    );
    let report: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert!(
        report["skipped"]
            .as_array()
            .unwrap()
            .iter()
            .any(|skipped| skipped["path"] == "alpha/src/lib.rs"),
        "{stdout}"
    );
    assert!(!stderr.contains("lint beta/Cargo.toml"), "{stderr}");
    let (code, _, stderr) = linted(&root, &["alpha/src/lib.rs"]);
    assert_eq!(code, Some(2), "{stderr}");
    assert!(
        stderr.contains(
            "clippy could not lint alpha/Cargo.toml: beta/src/lib.rs:3:5 has an error that stops it"
        ),
        "{stderr}"
    );
    assert_eq!(stderr.lines().count(), 1, "only the reason: {stderr}");
    let (code, stdout, stderr) = linted(&root, &["beta/src/lib.rs"]);
    assert_eq!(code, Some(1), "{stdout}{stderr}");
    assert!(!stderr.contains("could not lint"), "{stderr}");
}

#[test]
fn lint_names_a_build_script_beside_an_error_outside_the_workspace() {
    let Some(_) = cargo() else {
        return;
    };
    let package = |name: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n")
    };
    let user = package("user") + "\n[dependencies]\nouter = { path = \"../../outer\" }\n";
    let (_dir, root) = project_with(
        "outer",
        &[
            ("outer/Cargo.toml", &package("outer")),
            ("outer/src/lib.rs", MISTYPED),
            (
                "ws/Cargo.toml",
                "[workspace]\nmembers = [\"script\", \"user\"]\nresolver = \"3\"\n",
            ),
            ("ws/script/Cargo.toml", &package("script")),
            ("ws/script/build.rs", "fn main() { panic!(\"no\") }\n"),
            ("ws/script/src/lib.rs", "pub fn one() {}\n"),
            ("ws/user/Cargo.toml", &user),
            ("ws/user/src/lib.rs", "pub fn one() {}\n"),
        ],
    );
    let (code, stdout, stderr) = linted(&root.join("ws"), &["."]);
    assert_eq!(code, Some(2), "{stdout}{stderr}");
    for expected in [
        "script/Cargo.toml: failed to run custom build command for `script",
        "outer/src/lib.rs:2:5 has an error that stops it: mismatched types",
    ] {
        assert!(stderr.contains(expected), "{expected}: {stderr}");
    }
}

#[cfg(unix)]
#[test]
fn lint_knows_a_member_whose_folder_cargo_spells_in_another_way() {
    use std::os::unix::fs::PermissionsExt as _;

    let Some(cargo) = cargo() else {
        return;
    };
    let (_dir, root) = project_with("spelled", DEPENDENT_FILES);
    let other = tempfile::tempdir().unwrap();
    let link = other.path().canonicalize().unwrap().join("link");
    std::os::unix::fs::symlink(&root, &link).unwrap();
    let wrapper = other.path().join("cargo");
    std::fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\n[ \"$1\" = clippy ] || exec '{cargo}' \"$@\"\nout=$('{cargo}' \"$@\")\ncode=$?\nprintf '%s\\n' \"$out\" | sed 's#\"manifest_path\":\"{}/#\"manifest_path\":\"{}/#'\nexit $code\n",
            root.display(),
            link.display(),
            cargo = cargo.display(),
        ),
    )
    .unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json"])
        .current_dir(&root)
        .env("RASP_CARGO", &wrapper)
        .env("CARGO_BUILD_JOBS", "1")
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{stderr}");
    assert!(
        stderr.contains(
            "clippy could not lint gamma/Cargo.toml: failed to run custom build command for `gamma"
        ),
        "{stderr}"
    );
}

#[test]
fn lint_reads_the_cargo_config_of_a_nested_workspace() {
    let Some(cargo) = cargo() else {
        return;
    };
    let (_dir, root) = project_with(
        "nested-config",
        &[
            (
                "nested/Cargo.toml",
                "[package]\nname = \"nested\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            (
                "nested/src/lib.rs",
                "pub fn one() -> i32 {\n    return 1;\n}\n",
            ),
            (
                "nested/.cargo/config.toml",
                "[build]\ntarget-dir = \"out\"\n",
            ),
        ],
    );
    let nested = root.join("nested");
    assert!(official(&cargo, &nested, &["clippy"]).status.success());
    assert!(nested.join("out").is_dir());
    let cache = tempfile::tempdir().unwrap();
    let output = rasp_cached(&root, cache.path(), &["lint", "."]);
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("needless_return"),
        "{output:?}"
    );
    assert!(
        !cache.path().join("cargo-target").exists(),
        "no second build in the cache"
    );
    assert!(!nested.join("target").exists());
}

const GUARDED: &str = "fn main() {\n    let text = std::fs::read_to_string(\"src/lib.rs\").unwrap();\n    assert!(text.contains(\"return\"), \"the build needs it\");\n}\n";

#[test]
fn lint_fix_takes_back_what_the_next_run_could_not_check() {
    let Some(_) = cargo() else {
        return;
    };
    let returns = "pub fn one() -> i32 {\n    return 1;\n}\n";
    let denied = "#![deny(clippy::should_implement_trait)]\npub struct One;\nimpl One {\n    pub fn next(&mut self) -> Option<i32> {\n        None\n    }\n}\n";
    let (_dir, root) = project_with(
        "unverified",
        &[
            (
                "first/Cargo.toml",
                "[workspace]\nmembers = [\"guarded\", \"denied\"]\nresolver = \"3\"\n",
            ),
            (
                "first/guarded/Cargo.toml",
                "[package]\nname = \"guarded\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("first/guarded/build.rs", GUARDED),
            ("first/guarded/src/lib.rs", returns),
            (
                "first/denied/Cargo.toml",
                "[package]\nname = \"denied\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("first/denied/src/lib.rs", denied),
            (
                "second/Cargo.toml",
                "[package]\nname = \"second\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("second/build.rs", GUARDED),
            ("second/src/lib.rs", returns),
            (
                "third/Cargo.toml",
                "[package]\nname = \"third\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("third/src/lib.rs", returns),
        ],
    );
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
    let output = rasp(&root, &["lint", "--fix", "--output-format", "json", "."]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(read("first/guarded/src/lib.rs"), returns, "{stderr}");
    assert_eq!(read("second/src/lib.rs"), returns, "{stderr}");
    assert_eq!(
        read("third/src/lib.rs"),
        "pub fn one() -> i32 {\n    1\n}\n",
        "{stderr}"
    );
    assert!(stdout.contains("second/src/lib.rs"), "{stdout}{stderr}");
}

#[cfg(unix)]
#[test]
fn lint_fix_goes_on_after_cargo_dies_in_the_middle_of_a_workspace() {
    use std::os::unix::fs::PermissionsExt as _;

    let Some(_) = cargo() else {
        return;
    };
    let returns = "pub fn one() -> i32 {\n    return 1;\n}\n";
    let manifest = |name: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n")
    };
    let (_dir, root) = project_with(
        "dies",
        &[
            ("one/Cargo.toml", &manifest("one")),
            ("one/src/lib.rs", returns),
            ("two/Cargo.toml", &manifest("two")),
            ("two/src/lib.rs", returns),
        ],
    );
    let outside = tempfile::tempdir().unwrap();
    let wrapper = outside.path().join("cargo");
    std::fs::write(
        &wrapper,
        "#!/bin/sh\ncase \"$1 $PWD\" in\n\"clippy \"*/one) grep -q return src/lib.rs || { rm \"$0\"; exit 1; } ;;\nesac\nexec cargo \"$@\"\n",
    )
    .unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--fix", "."])
        .current_dir(&root)
        .env("RASP_CARGO", &wrapper)
        .env("CARGO_BUILD_JOBS", "1")
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        std::fs::read_to_string(root.join("one/src/lib.rs")).unwrap(),
        returns,
        "{stderr}"
    );
    assert!(
        stderr.contains("clippy could not lint one/Cargo.toml")
            && stderr.contains("clippy could not lint two/Cargo.toml"),
        "the lint goes on and says what it could not check: {stderr}"
    );
}

#[cfg(unix)]
#[test]
fn fmt_reads_the_line_endings_of_every_folder_without_rustfmt() {
    use std::os::unix::fs::PermissionsExt as _;

    let (_dir, root) = project_with(
        "crlf-folders",
        &[(
            "Cargo.toml",
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        )],
    );
    let clean = "pub fn one() -> u8 {\r\n    1\r\n}\r\n";
    for folder in 0..40 {
        let dir = root.join(format!("src/f{folder}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.rs"), clean).unwrap();
    }
    let outside = tempfile::tempdir().unwrap();
    let log = outside.path().join("log");
    let wrapper = outside.path().join("rustfmt");
    std::fs::write(
        &wrapper,
        format!("#!/bin/sh\necho \"$1\" >> '{}'\nexit 1\n", log.display()),
    )
    .unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    let format = || {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", "src"])
            .current_dir(&root)
            .env("RASP_NO_CACHE", "1")
            .env("RASP_RUSTFMT", &wrapper)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert!(!log.exists(), "the formatter is part of rasp");
    };
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
    format();
    assert_eq!(read("src/f7/a.rs"), clean);
    std::fs::write(
        root.join("src/f7/rustfmt.toml"),
        "newline_style = \"Unix\"\n",
    )
    .unwrap();
    format();
    assert_eq!(read("src/f7/a.rs"), clean.replace("\r\n", "\n"));
    assert_eq!(read("src/f8/a.rs"), clean);
}

#[cfg(unix)]
#[test]
fn lint_asks_cargo_about_a_workspace_once() {
    use std::os::unix::fs::PermissionsExt as _;

    let Some(_) = cargo() else {
        return;
    };
    let (_dir, root) = project_with("once", SPLIT_FILES);
    let outside = tempfile::tempdir().unwrap();
    let log = outside.path().join("log");
    let wrapper = outside.path().join("cargo");
    std::fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\necho \"$1\" >> '{}'\nexec cargo \"$@\"\n",
            log.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    for name in ["three", "four", "five"] {
        std::fs::write(root.join(format!("beta/src/{name}.rs")), "").unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "."])
        .current_dir(&root)
        .env("RASP_CARGO", &wrapper)
        .env("CARGO_BUILD_JOBS", "1")
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    let calls = std::fs::read_to_string(&log).unwrap();
    let asked = calls
        .lines()
        .filter(|call| ["metadata", "locate-project"].contains(call))
        .count();
    assert_eq!(
        asked,
        1,
        "{calls}{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn lint_reports_and_fixes_a_module_whose_path_goes_through_a_parent_folder() {
    let Some(_) = cargo() else {
        return;
    };
    let source = "pub fn one() -> i32 {\n    return 1;\n}\n";
    let (_dir, root) = project_with(
        "parent-path",
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            (
                "src/lib.rs",
                "#[path = \"../shared.rs\"]\npub mod shared;\n",
            ),
            (
                "examples/tool.rs",
                "#[path = \"../shared.rs\"]\nmod shared;\nfn main() {\n    println!(\"{}\", shared::one());\n}\n",
            ),
            ("shared.rs", source),
        ],
    );
    let (_, stdout, stderr) = linted(&root, &["shared.rs"]);
    assert_eq!(
        stdout.matches("clippy/needless_return").count(),
        1,
        "{stdout}{stderr}"
    );
    assert!(
        stdout.contains("\"path\": \"shared.rs\""),
        "{stdout}{stderr}"
    );
    let output = rasp(&root, &["lint", "--fix", "."]);
    assert_eq!(
        std::fs::read_to_string(root.join("shared.rs")).unwrap(),
        "pub fn one() -> i32 {\n    1\n}\n",
        "{output:?}"
    );
}

#[test]
fn lint_blames_a_broken_crate_only_for_files_it_can_hold() {
    let Some(_) = cargo() else {
        return;
    };
    let manifest = |name: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n")
    };
    let (fine, broken) = (manifest("fine"), manifest("broken"));
    let (_dir, root) = project_with(
        "holders",
        &[
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"fine\", \"broken\"]\nresolver = \"3\"\n",
            ),
            ("fine/Cargo.toml", &fine),
            (
                "fine/src/lib.rs",
                "#[path = \"../../shared/used.rs\"]\npub mod used;\n",
            ),
            ("broken/Cargo.toml", &broken),
            (
                "broken/src/lib.rs",
                "#[path = \"../../shared/lost.rs\"]\npub mod lost;\nmod mistyped;\n",
            ),
            ("broken/src/mistyped.rs", MISTYPED),
            ("shared/used.rs", ""),
            ("shared/lost.rs", ""),
            ("loose.rs", ""),
            ("fine/scripts/run.rs", ""),
        ],
    );
    for target in ["loose.rs", "shared/used.rs", "fine/scripts/run.rs"] {
        let (code, stdout, stderr) = linted(&root, &[target]);
        assert!(
            code == Some(0) && !stderr.contains("could not lint"),
            "{target}: {stdout}{stderr}"
        );
    }
    let (code, stdout, stderr) = linted(&root, &["shared/lost.rs"]);
    assert!(
        code == Some(2) && stderr.contains("clippy could not lint broken/Cargo.toml"),
        "{stdout}{stderr}"
    );
}

#[test]
fn lint_names_a_file_that_a_file_it_was_not_given_stopped() {
    let Some(_) = cargo() else {
        return;
    };
    let (_dir, root) = project_with(
        "two-broken-bins",
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("src/bin/one.rs", "fn main() {\n    let _: i32 = \"\";\n}\n"),
            (
                "src/bin/two.rs",
                "#[path = \"../part/mod.rs\"]\nmod part;\nfn main() {}\n",
            ),
            ("src/part/mod.rs", MISTYPED),
        ],
    );
    let (code, stdout, stderr) = linted(&root, &["src/bin/one.rs", "src/bin/two.rs"]);
    assert!(
        code == Some(2)
            && stdout.contains("\"complete\": false")
            && stderr.contains("could not lint Cargo.toml: src/part/mod.rs:2:5 has an error that stops it: mismatched types"),
        "{stdout}{stderr}"
    );
}

#[test]
fn lint_fix_takes_back_a_fix_in_a_crate_that_an_earlier_fix_made_checkable() {
    let Some(_) = cargo() else {
        return;
    };
    let returns = "pub fn one() -> i32 {\n    return 1;\n}\n";
    let (_dir, root) = project_with(
        "made-checkable",
        &[
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"alpha\", \"beta\"]\nresolver = \"3\"\n",
            ),
            (
                "alpha/Cargo.toml",
                "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nbeta = { path = \"../beta\" }\n",
            ),
            ("alpha/build.rs", GUARDED),
            ("alpha/src/lib.rs", returns),
            (
                "beta/Cargo.toml",
                "[package]\nname = \"beta\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            (
                "beta/src/lib.rs",
                "#![deny(clippy::needless_return)]\npub fn one() -> i32 {\n    return 1;\n}\n",
            ),
        ],
    );
    let output = rasp(&root, &["lint", "--fix", "."]);
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
    assert!(!read("beta/src/lib.rs").contains("return 1"), "{output:?}");
    assert_eq!(read("alpha/src/lib.rs"), returns, "{output:?}");
}

#[test]
fn lint_fix_takes_back_a_fix_whose_test_build_never_ran() {
    let Some(_) = cargo() else {
        return;
    };
    let shared = "use std::collections::HashMap;\n\npub fn one() -> i32 {\n    1\n}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n\n    #[test]\n    fn empty() {\n        assert!(HashMap::<i32, i32>::new().is_empty());\n    }\n}\n";
    let source = format!("#[path = \"../../shared.rs\"]\npub mod shared;\n\n{shared}");
    let (_dir, root) = project_with(
        "test-build",
        &[
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"app\", \"helper\"]\nresolver = \"3\"\n",
            ),
            (
                "app/Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dev-dependencies]\nhelper = { path = \"../helper\" }\n",
            ),
            ("app/src/lib.rs", &source),
            ("shared.rs", shared),
            (
                "helper/Cargo.toml",
                "[package]\nname = \"helper\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("helper/src/lib.rs", MISTYPED),
        ],
    );
    let output = rasp(&root, &["lint", "--fix", "."]);
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
    assert_eq!(read("app/src/lib.rs"), source, "{output:?}");
    assert_eq!(read("shared.rs"), shared, "{output:?}");
    let (_, _, stderr) = linted(&root, &["app/src/lib.rs"]);
    assert!(
        stderr.contains(
            "clippy could not lint app/Cargo.toml: helper/src/lib.rs:2:5 has an error that stops it: mismatched types"
        ) && !stderr.contains("Checking "),
        "{stderr}"
    );
}

#[test]
fn lint_knows_which_target_holds_a_module() {
    let Some(_) = cargo() else {
        return;
    };
    let returns = "pub fn one() -> i32 {\n    return 1;\n}\n";
    let (_dir, root) = project_with(
        "lib-and-main",
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[lints.clippy]\nshould_implement_trait = \"deny\"\n",
            ),
            (
                "src/lib.rs",
                "pub mod util;\npub struct One;\nimpl One {\n    pub fn next(&mut self) -> Option<i32> {\n        None\n    }\n}\n",
            ),
            ("src/util.rs", returns),
            (
                "src/main.rs",
                "mod cli;\nfn main() {\n    println!(\"{}{}\", app::util::one(), cli::one());\n}\n",
            ),
            ("src/cli.rs", returns),
        ],
    );
    let (code, stdout, stderr) = linted(&root, &["src/util.rs"]);
    assert!(
        code == Some(0) && stdout.contains("needless_return") && !stderr.contains("could not lint"),
        "the library holds this one: {stdout}{stderr}"
    );
    let (code, stdout, stderr) = linted(&root, &["src/cli.rs"]);
    assert!(
        code == Some(2) && stderr.contains("clippy could not lint Cargo.toml: src/lib.rs:4"),
        "only the program holds this one: {stdout}{stderr}"
    );
    let output = rasp(&root, &["lint", "--fix", "."]);
    assert_eq!(
        std::fs::read_to_string(root.join("src/util.rs")).unwrap(),
        "pub fn one() -> i32 {\n    1\n}\n",
        "{output:?}"
    );
}

#[test]
fn lint_blames_no_crate_for_a_program_whose_feature_is_off() {
    let Some(_) = cargo() else {
        return;
    };
    let other = if cfg!(windows) { "unix" } else { "windows" };
    let user = |name: &str, table: &str, tail: &str| {
        format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n{table}\ntool = {{ path = \"../tool\", features = [\"cli\"]{tail} }}\n"
        )
    };
    let elsewhere = user(
        "elsewhere",
        &format!("[target.'cfg({other})'.dependencies]"),
        "",
    );
    let built = user("built", "[build-dependencies]", "");
    let maybe = user("maybe", "[dependencies]", ", optional = true");
    let (_dir, root) = project_with(
        "feature-off",
        &[
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"tool\", \"elsewhere\", \"built\", \"maybe\", \"broken\"]\nresolver = \"3\"\n",
            ),
            (
                "tool/Cargo.toml",
                "[package]\nname = \"tool\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[features]\ncli = []\n\n[[bin]]\nname = \"tool\"\nrequired-features = [\"cli\"]\n",
            ),
            ("tool/src/lib.rs", ""),
            ("tool/src/main.rs", "fn main() {}\n"),
            ("elsewhere/Cargo.toml", &elsewhere),
            ("elsewhere/src/lib.rs", ""),
            ("built/Cargo.toml", &built),
            ("built/build.rs", "fn main() {}\n"),
            ("built/src/lib.rs", ""),
            ("maybe/Cargo.toml", &maybe),
            ("maybe/src/lib.rs", ""),
            (
                "broken/Cargo.toml",
                "[package]\nname = \"broken\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("broken/src/lib.rs", MISTYPED),
        ],
    );
    let (code, stdout, stderr) = linted(&root, &["tool/src/main.rs"]);
    assert!(
        code == Some(0) && !stderr.contains("could not lint"),
        "{stdout}{stderr}"
    );
}

#[test]
fn lint_fix_keeps_what_a_crate_it_could_not_check_uses() {
    let Some(_) = cargo() else {
        return;
    };
    let shared =
        "pub(crate) use std::collections::HashMap;\npub(crate) fn one() -> i32 {\n    1\n}\n";
    let own = "pub fn two() -> i32 {\n    return 2;\n}\n";
    let first = "mod util;\nmod own;\npub use own::two;\npub struct One;\nimpl One {\n    pub fn next(&mut self) -> Option<i32> {\n        Some(util::one())\n    }\n}\n";
    let (_dir, root) = project_with(
        "shared-by-two",
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[lints.clippy]\nshould_implement_trait = \"deny\"\n",
            ),
            ("src/lib.rs", first),
            ("src/own.rs", own),
            ("src/util.rs", shared),
            (
                "src/main.rs",
                "mod util;\nfn main() {\n    let map: util::HashMap<i32, i32> = util::HashMap::new();\n    println!(\"{}{}{}\", map.len(), util::one(), app::two());\n}\n",
            ),
        ],
    );
    let output = rasp(&root, &["lint", "--fix", "."]);
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
    assert_eq!(read("src/util.rs"), shared, "{output:?}");
    assert_eq!(
        read("src/own.rs"),
        "pub fn two() -> i32 {\n    2\n}\n",
        "{output:?}"
    );
}

#[test]
fn lint_names_a_file_that_only_looks_held_by_a_checked_crate() {
    let Some(_) = cargo() else {
        return;
    };
    let returns = "pub fn one() -> i32 {\n    return 1;\n}\n";
    let (_dir, root) = project_with(
        "looks held",
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[features]\nextra = []\n",
            ),
            (
                "src/lib.rs",
                "// mod told;\n#[cfg(feature = \"extra\")]\nmod gated;\npub mod held;\n",
            ),
            ("src/held.rs", returns),
            ("src/told.rs", returns),
            ("src/gated.rs", returns),
            ("src/outer/inner.rs", returns),
            ("src/bad.rs", MISTYPED),
            (
                "src/main.rs",
                "mod bad;\nmod told;\nmod gated;\nmod outer {\n    pub mod inner;\n}\nfn main() {\n    let path = \"/dev/stdin\";\n    println!(\"{path}\");\n}\n",
            ),
        ],
    );
    for file in ["src/told.rs", "src/gated.rs", "src/outer/inner.rs"] {
        let (code, stdout, stderr) = linted(&root, &[file]);
        assert!(
            code == Some(2) && stderr.contains("clippy could not lint Cargo.toml: src/bad.rs"),
            "{file}: {stdout}{stderr}"
        );
    }
    let (code, stdout, stderr) = linted(&root, &["src/held.rs"]);
    assert!(
        code == Some(0) && !stderr.contains("could not lint"),
        "{stdout}{stderr}"
    );
}

#[test]
fn lint_fix_says_why_it_could_not_save_a_file_and_fixes_the_others() {
    if cargo().is_none() {
        return;
    }
    let (_dir, root) = project_with(
        "locked",
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("src/lib.rs", "pub mod first;\npub mod locked;\n"),
            ("src/first.rs", UNTIDY),
            ("src/locked.rs", UNTIDY),
        ],
    );
    let locked = root.join("src/locked.rs");
    let mut permissions = std::fs::metadata(&locked).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&locked, permissions).unwrap();
    if std::fs::OpenOptions::new()
        .write(true)
        .open(&locked)
        .is_ok()
    {
        return;
    }
    let output = rasp(&root, &["lint", "--fix", "."]);
    let said = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{said}");
    assert!(
        said.contains("locked.rs") && !said.contains("changed while"),
        "{said}"
    );
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
    assert_eq!(read("src/locked.rs"), UNTIDY, "{said}");
    assert_eq!(
        read("src/first.rs"),
        "pub fn owned(name: &str) -> String {\n    name.to_owned()\n}\n",
        "{said}"
    );
}

#[test]
fn lint_fix_leaves_a_file_that_two_workspaces_hold_alone() {
    if cargo().is_none() {
        return;
    }
    let shared = "pub fn f(x: Option<u8>, b: bool) -> u8 {\n    if let Some(a) = x {\n        if b {\n            return a;\n        }\n    }\n    0\n}\n";
    let manifest = |name: &str, edition: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"{edition}\"\n")
    };
    let (new, old) = (manifest("new", "2024"), manifest("old", "2021"));
    for held in [
        "#[path = \"../../new/src/x.rs\"]\npub mod x;\n",
        "#[path = r\"../../new/src/x.rs\"]\npub mod x;\n",
        "pub mod x {\n    include!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/../new/src/x.rs\"));\n}\n",
    ] {
        let (_dir, root) = project_with(
            "editions",
            &[
                ("new/Cargo.toml", &new),
                ("new/src/lib.rs", "pub mod own;\npub mod x;\n"),
                ("new/src/own.rs", UNTIDY),
                ("new/src/x.rs", shared),
                ("old/Cargo.toml", &old),
                ("old/src/lib.rs", held),
            ],
        );
        let output = rasp(&root, &["lint", "--fix", "."]);
        let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
        assert_eq!(read("new/src/x.rs"), shared, "{output:?}");
        assert_ne!(read("new/src/own.rs"), UNTIDY, "{output:?}");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert_eq!(
            stdout.matches("clippy/collapsible_if").count(),
            1,
            "{stdout}"
        );
    }
}

#[test]
fn lint_fixes_a_file_that_only_the_virtual_workspace_holds() {
    if cargo().is_none() {
        return;
    }
    let member = |name: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n")
    };
    let (a, b) = (member("a"), member("b"));
    let held = "#[path = \"../../../shared/x.rs\"]\npub mod x;\n";
    let (_dir, root) = project_with(
        "shared",
        &[
            (
                "Cargo.toml",
                "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n",
            ),
            ("crates/a/Cargo.toml", &a),
            ("crates/a/src/lib.rs", held),
            ("crates/b/Cargo.toml", &b),
            ("crates/b/src/lib.rs", held),
            ("shared/x.rs", UNTIDY),
        ],
    );
    let output = rasp(&root, &["lint", "--fix", "."]);
    let after = std::fs::read_to_string(root.join("shared/x.rs")).unwrap();
    assert_ne!(after, UNTIDY, "{output:?}");
    assert_eq!(output.status.code(), Some(0), "{output:?}");
}

#[cfg(unix)]
#[test]
fn lint_shows_and_fixes_what_clippy_finds_behind_a_link() {
    use std::os::unix::fs::symlink;
    if cargo().is_none() {
        return;
    }
    let (_dir, root) = project_with(
        "links",
        &[
            (
                "Cargo.toml",
                "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n",
            ),
            (
                "real/a/Cargo.toml",
                "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("real/a/src/lib.rs", "pub mod file;\npub mod folder;\n"),
            ("other/file.rs", UNTIDY),
            ("other/folder/mod.rs", UNTIDY),
        ],
    );
    std::fs::create_dir_all(root.join("crates")).unwrap();
    symlink("../real/a", root.join("crates/a")).unwrap();
    symlink("../../../other/file.rs", root.join("real/a/src/file.rs")).unwrap();
    symlink("../../../other/folder", root.join("real/a/src/folder")).unwrap();
    let output = rasp(&root, &["lint", "--no-cache", "."]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    for rel in ["other/file.rs", "other/folder/mod.rs"] {
        assert!(stdout.contains(rel), "{rel}: {stdout}");
    }
    let output = rasp(&root, &["lint", "--fix", "."]);
    for rel in ["other/file.rs", "other/folder/mod.rs"] {
        let after = std::fs::read_to_string(root.join(rel)).unwrap();
        assert_ne!(after, UNTIDY, "{rel}: {output:?}");
    }
    assert!(root.join("real/a/src/file.rs").is_symlink());
}

#[test]
fn lint_fix_writes_a_file_with_two_names_only_when_one_workspace_holds_both() {
    if cargo().is_none() {
        return;
    }
    let package = |name: &str, own: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{own}")
    };
    for is_one in [true, false] {
        let own = if is_one { "" } else { "\n[workspace]\n" };
        let (one, two) = (package("one", own), package("two", own));
        let mut files = vec![
            ("a/Cargo.toml", one.as_str()),
            ("a/src/lib.rs", "pub mod file;\n"),
            ("a/src/file.rs", UNTIDY),
            ("b/Cargo.toml", &two),
            ("b/src/lib.rs", "pub mod file;\n"),
        ];
        if is_one {
            files.push((
                "Cargo.toml",
                "[workspace]\nresolver = \"3\"\nmembers = [\"a\", \"b\"]\n",
            ));
        }
        let (_dir, root) = project_with("two-names", &files);
        let [here, there] = ["a/src/file.rs", "b/src/file.rs"].map(|rel| root.join(rel));
        std::fs::hard_link(&here, &there).unwrap();
        let output = rasp(&root, &["lint", "--fix", "."]);
        let after = std::fs::read_to_string(&here).unwrap();
        assert_eq!(after != UNTIDY, is_one, "{output:?}");
        assert_eq!(std::fs::read_to_string(&there).unwrap(), after);
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(!said.contains("changed while"), "{said}");
        if !is_one {
            let found = String::from_utf8_lossy(&output.stdout);
            for rel in ["a/src/file.rs", "b/src/file.rs"] {
                assert!(found.contains(rel), "{rel}: {found}");
            }
        }
    }
}

const LINKED: &str = "[package]\nname = \"NAME\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[features]\ndefault = []\nextra = []\n";

const SHARED: &str = "use std::fmt::Debug;\n\n#[cfg(feature = \"extra\")]\npub fn show(value: &impl Debug) -> String {\n    format!(\"{value:?}\")\n}\n";

#[test]
fn lint_fix_takes_back_a_fix_that_breaks_the_crate_of_the_other_name() {
    if cargo().is_none() {
        return;
    }
    let one = LINKED.replace("NAME", "one");
    let two = LINKED
        .replace("NAME", "two")
        .replace("default = []", "default = [\"extra\"]");
    let modules = "pub mod other;\npub mod shared;\n";
    for (bad, is_built) in [("", true), ("pub fn (\n", false)] {
        let (_dir, root) = project_with(
            "breaks",
            &[
                (
                    "Cargo.toml",
                    "[workspace]\nresolver = \"3\"\nmembers = [\"one\", \"two\"]\n",
                ),
                ("one/Cargo.toml", &one),
                ("one/src/lib.rs", modules),
                ("one/src/other.rs", UNTIDY),
                ("one/src/shared.rs", SHARED),
                ("two/Cargo.toml", &two),
                ("two/src/lib.rs", &format!("{modules}{bad}")),
                ("two/src/other.rs", UNTIDY),
            ],
        );
        let names = ["one/src/shared.rs", "two/src/shared.rs"].map(|rel| root.join(rel));
        std::fs::hard_link(&names[0], &names[1]).unwrap();
        let output = rasp(&root, &["lint", "--fix", "."]);
        for name in &names {
            assert_eq!(std::fs::read_to_string(name).unwrap(), SHARED, "{output:?}");
        }
        let is_fixed = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap() != UNTIDY;
        assert!(is_fixed("one/src/other.rs"), "{output:?}");
        assert_eq!(is_fixed("two/src/other.rs"), is_built, "{output:?}");
    }
}

#[test]
fn lint_fix_leaves_a_file_alone_that_another_workspace_reads_under_any_name() {
    if cargo().is_none() {
        return;
    }
    let package = |name: &str| {
        format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n"
        )
    };
    let two = package("two");
    for (manifest, lib, twin) in [
        (
            two.as_str(),
            "#[path = \"../../one/src/b.rs\"]\npub mod b;\n",
            "one/src/b.rs",
        ),
        ("[package\n", "pub mod b;\n", "two/src/b.rs"),
    ] {
        let (_dir, root) = project_with(
            "other-workspace",
            &[
                ("one/Cargo.toml", &package("one")),
                ("one/src/lib.rs", "pub mod a;\n"),
                ("one/src/a.rs", UNTIDY),
                ("two/Cargo.toml", manifest),
                ("two/src/lib.rs", lib),
            ],
        );
        let path = root.join("one/src/a.rs");
        std::fs::hard_link(&path, root.join(twin)).unwrap();
        let output = rasp(&root, &["lint", "--fix", "."]);
        let after = std::fs::read_to_string(&path).unwrap();
        assert_eq!(after, UNTIDY, "{twin}: {output:?}");
        let found = String::from_utf8_lossy(&output.stdout);
        assert!(found.contains("one/src/a.rs"), "{twin}: {output:?}");
    }
}

#[test]
fn names_with_two_rustfmt_styles_are_left_alone_beside_a_biome_config() {
    if cargo().is_none() {
        return;
    }
    let (_dir, root) = project_with(
        "biome",
        &[
            ("biome.json", "{}\n"),
            ("a/x.rs", "fn main() {\n    run();\n}\n"),
            ("b/rustfmt.toml", "hard_tabs = true\n"),
        ],
    );
    let names = ["a/x.rs", "b/x.rs"].map(|rel| root.join(rel));
    std::fs::hard_link(&names[0], &names[1]).unwrap();
    let before = std::fs::read_to_string(&names[0]).unwrap();
    let output = rasp(&root, &["fmt"]);
    assert_eq!(std::fs::read_to_string(&names[1]).unwrap(), before);
    assert_ne!(output.status.code(), Some(0), "{output:?}");
    let said = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    assert!(said.contains("it is the same file as "), "{said}");
}

#[test]
fn lint_fix_leaves_a_file_of_another_crate_alone() {
    let Some(_) = cargo() else {
        return;
    };
    let shared =
        "pub(crate) use std::collections::HashMap;\npub(crate) fn one() -> i32 {\n    1\n}\n";
    let manifest = |name: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n")
    };
    let (first, second) = (manifest("first"), manifest("second"));
    let (_dir, root) = project_with(
        "two-crates",
        &[
            ("first/Cargo.toml", &first),
            (
                "first/src/lib.rs",
                "#[path = \"../../shared/util.rs\"]\nmod util;\npub fn a() -> i32 {\n    return util::one();\n}\n",
            ),
            ("second/Cargo.toml", &second),
            (
                "second/src/lib.rs",
                "#[path = \"../../shared/util.rs\"]\nmod util;\npub fn b() -> usize {\n    let map: util::HashMap<i32, i32> = util::HashMap::new();\n    map.len() + util::one().unsigned_abs() as usize\n}\n",
            ),
            ("shared/util.rs", shared),
        ],
    );
    let output = rasp(&root, &["lint", "--fix", "."]);
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
    assert_eq!(read("shared/util.rs"), shared, "{output:?}");
    assert!(
        read("first/src/lib.rs").contains("\n    util::one()\n"),
        "{output:?}"
    );
}

#[test]
fn lint_follows_the_cargo_config_of_a_nested_workspace() {
    let Some(_) = cargo() else {
        return;
    };
    let (_dir, root) = project_with(
        "nested",
        &[
            (
                "svc/Cargo.toml",
                "[package]\nname = \"svc\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            (
                "svc/src/lib.rs",
                "pub fn one() -> i32 {\n    return 1;\n}\n",
            ),
            (
                "svc/.cargo/config.toml",
                "[build]\ntarget-dir = \"../build\"\n",
            ),
            ("build/.gitignore", "*\n"),
        ],
    );
    let output = rasp(&root, &["lint", "."]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("needless_return"), "{stdout}");
    assert!(root.join("build/debug").is_dir(), "{stdout}");
}

#[test]
fn lint_names_a_crate_when_only_some_of_its_targets_were_checked() {
    let Some(_) = cargo() else {
        return;
    };
    let (_dir, root) = project_with(
        "targets",
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"mix\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("src/lib.rs", "pub mod shared;\n"),
            ("src/shared.rs", "pub fn one() -> i32 {\n    1\n}\n"),
            (
                "src/main.rs",
                "mod cli;\nfn main() -> i32 {\n    \"no\"\n}\n",
            ),
            ("src/cli.rs", "pub fn two() {}\n"),
            ("tests/it.rs", "#[test]\nfn one() {}\n"),
        ],
    );
    let named = |file: &str| {
        let output = rasp(&root, &["lint", file]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        stderr.contains("clippy could not lint Cargo.toml") && output.status.code() == Some(2)
    };
    assert!(named("src/cli.rs"));
    assert!(!named("src/shared.rs"));
    assert!(!named("src/main.rs"));
    std::fs::write(
        root.join("src/lib.rs"),
        "pub mod shared;\npub fn two(x: i32) -> bool {\n    x == x\n}\n",
    )
    .unwrap();
    assert!(named("tests/it.rs"));
    assert!(!named("src/lib.rs"));
}

#[test]
fn lint_names_a_workspace_that_cargo_cannot_read_once() {
    let Some(_) = cargo() else {
        return;
    };
    let (_dir, root) = project_with("unread", SPLIT_FILES);
    std::fs::write(root.join("Cargo.lock"), "broken = [\n").unwrap();
    std::fs::create_dir_all(root.join("crates")).unwrap();
    for name in ["alpha", "beta"] {
        std::fs::rename(root.join(name), root.join("crates").join(name)).unwrap();
    }
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        manifest
            .replace("\"alpha\"", "\"crates/alpha\"")
            .replace("\"beta\"", "\"crates/beta\""),
    )
    .unwrap();
    let output = rasp(&root, &["lint", "."]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(stderr.matches("could not lint").count(), 1, "{stderr}");
    assert!(
        stderr.contains("clippy could not lint Cargo.toml"),
        "{stderr}"
    );
}

#[test]
fn lint_names_the_crate_a_build_script_stops_beside_an_error_in_another() {
    let Some(_) = cargo() else {
        return;
    };
    let (_dir, root) = project_with("beside", SPLIT_FILES);
    std::fs::write(
        root.join("alpha/build.rs"),
        "fn main() { panic!(\"no\") }\n",
    )
    .unwrap();
    std::fs::write(
        root.join("beta/src/lib.rs"),
        "pub fn two(x: i32) -> bool {\n    x == x\n}\npub fn three() -> i32 {\n    return 1;\n}\n",
    )
    .unwrap();
    let output = rasp(&root, &["lint", "--output-format", "json", "."]);
    let printed = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    assert!(
        printed.contains("clippy/eq_op")
            && printed.contains("\"complete\": false")
            && printed.contains("clippy could not lint alpha/Cargo.toml")
            && !printed.contains("clippy could not lint beta/Cargo.toml"),
        "{printed}"
    );
    drop(rasp(&root, &["lint", "--fix", "."]));
    let fixed = std::fs::read_to_string(root.join("beta/src/lib.rs")).unwrap();
    assert!(!fixed.contains("return 1;"), "{fixed}");
}

#[test]
fn lint_says_when_a_crate_waits_for_one_that_does_not_compile() {
    let Some(_) = cargo() else {
        return;
    };
    let (_dir, root) = project_with("waits", SPLIT_FILES);
    let manifest = std::fs::read_to_string(root.join("beta/Cargo.toml")).unwrap();
    std::fs::write(
        root.join("beta/Cargo.toml"),
        manifest + "\n[dependencies]\nalpha = { path = \"../alpha\" }\n",
    )
    .unwrap();
    let alpha = "pub mod other;\npub fn one() -> i32 {\n    \"no\"\n}\n";
    std::fs::write(root.join("alpha/src/lib.rs"), alpha).unwrap();
    std::fs::write(root.join("alpha/src/other.rs"), "").unwrap();
    for (file, named) in [
        ("beta/src/lib.rs", "clippy could not lint beta/Cargo.toml"),
        (
            "alpha/src/other.rs",
            "clippy could not lint alpha/Cargo.toml",
        ),
    ] {
        let output = rasp(&root, &["lint", file]);
        let printed = String::from_utf8_lossy(&output.stdout).into_owned()
            + &String::from_utf8_lossy(&output.stderr);
        assert!(
            printed.contains("incomplete") && printed.contains(named),
            "{printed}"
        );
    }
    let output = rasp(&root, &["lint", "alpha/src/lib.rs"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stderr.contains("could not lint"), "{stderr}");
}

#[test]
fn lint_shows_a_finding_in_a_macro_from_elsewhere_where_the_macro_is_used() {
    let Some(cargo) = cargo() else {
        return;
    };
    let manifest = |name: &str, more: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{more}")
    };
    let user = manifest(
        "user",
        "\n[dependencies]\nnear = { path = \"near\" }\nother = { path = \"../other\" }\n\n[workspace]\nmembers = [\"near\"]\n",
    );
    let near = manifest("near", "");
    let other = manifest("other", "\n[workspace]\n");
    let code = "#[macro_export]\nmacro_rules! same {\n    ($left:expr, $right:expr) => {\n        match (&$left, &$right) {\n            (left, right) => **left == **right,\n        }\n    };\n}\n";
    let (_dir, root) = project_with(
        "macros from elsewhere",
        &[
            ("user/Cargo.toml", &user),
            (
                "user/src/lib.rs",
                "pub fn check(name: &str) {\n    assert_eq!(format!(\"{name}!\"), format!(\"one\"));\n}\n\npub fn é(name: &str) -> bool {\n    /* é */ other::same!(name, format!(\"two\"))\n}\n\npub fn near(name: &str) -> bool {\n    near::same!(name, format!(\"three\"))\n}\n",
            ),
            ("other/Cargo.toml", &other),
            ("other/src/lib.rs", code),
            ("user/near/Cargo.toml", &near),
            ("user/near/src/lib.rs", code),
        ],
    );
    let user = root.join("user");
    let shown = official(&cargo, &user, &["clippy", "--quiet"]);
    let shown = String::from_utf8_lossy(&shown.stderr).replace('\\', "/");
    let places: BTreeSet<String> = shown
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix("--> "))
        .map(|place| format!("user/{place}"))
        .collect();
    let expected = [
        "user/src/lib.rs:10:5",
        "user/src/lib.rs:2:5",
        "user/src/lib.rs:6:13",
    ];
    assert_eq!(places, expected.map(str::to_owned).into(), "{shown}");
    let found: BTreeSet<String> = rasp_findings(&user)
        .into_iter()
        .map(|(path, line, column, _)| format!("{path}:{line}:{column}"))
        .collect();
    assert_eq!(found, places, "{shown}");
}

#[test]
fn lint_reports_an_error_in_a_macro_from_elsewhere_whose_text_holds_an_arrow() {
    if cargo().is_none() {
        return;
    }
    let (_dir, root) = project_with(
        "arrow",
        &[
            (
                "user/Cargo.toml",
                "[package]\nname = \"user\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nother = { path = \"../other\" }\n\n[workspace]\n",
            ),
            ("user/src/lib.rs", "other::page!();\n"),
            (
                "other/Cargo.toml",
                "[package]\nname = \"other\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n",
            ),
            (
                "other/src/lib.rs",
                "#[macro_export]\nmacro_rules! page {\n    () => {\n        compile_error!(\"bad template\\n --> page.html:3:1\");\n    };\n}\n",
            ),
        ],
    );
    let output = rasp(&root.join("user"), &["lint", "--output-format", "json"]);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let found = report["diagnostics"].as_array().unwrap();
    assert_eq!(found.len(), 1, "{report}");
    assert_eq!(found[0]["path"], "user/src/lib.rs", "{report}");
    assert_eq!(output.status.code(), Some(1), "{report}");
}
