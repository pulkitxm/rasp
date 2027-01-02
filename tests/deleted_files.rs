use std::path::Path;
use std::process::Command;

fn git(root: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .current_dir(root)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

fn write(root: &Path, name: &str, text: &str) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn repository(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q"]);
    for (name, text) in files {
        write(dir.path(), name, text);
    }
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-qm", "first"]);
    dir
}

fn lint(root: &Path, args: &[&str]) -> (Option<i32>, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(["lint", "--output-format", "concise"])
        .args(args)
        .current_dir(root)
        .env_remove("GITHUB_ACTIONS")
        .env("RASP_NO_CACHE", "1");
    if let Ok(go) = std::env::var("RASP_PARITY_GO") {
        _ = command.env("RASP_GO", go);
    }
    let output = command.output().unwrap();
    let said = [output.stdout, output.stderr].concat();
    (output.status.code(), String::from_utf8(said).unwrap())
}

const WORKSPACE: &str = "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\", \"c\"]\n";

fn package(name: &str, rest: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n{rest}")
}

fn crates() -> tempfile::TempDir {
    let uses = "\n[dependencies]\na = { path = \"../a\" }\n";
    let dir = repository(&[
        (".gitignore", "target\n"),
        ("Cargo.toml", WORKSPACE),
        ("a/Cargo.toml", &package("a", "")),
        (
            "a/src/lib.rs",
            "pub mod cup;\npub fn same(a: u8) -> bool { a == a }\n",
        ),
        ("a/src/cup.rs", "pub fn cups() -> u8 { 1 }\n"),
        ("b/Cargo.toml", &package("b", uses)),
        ("b/src/lib.rs", "pub fn tea() -> u8 { a::cup::cups() }\n"),
        ("c/Cargo.toml", &package("c", "")),
        ("c/src/lib.rs", "pub fn pot() {}\n"),
    ]);
    let root = dir.path();
    let lock = Command::new("cargo")
        .args(["generate-lockfile", "--offline"])
        .current_dir(root)
        .status();
    assert!(lock.unwrap().success());
    git(root, &["add", "-f", "Cargo.lock"]);
    git(root, &["commit", "-qm", "lock"]);
    dir
}

fn assert_told(root: &Path, error: &str) {
    git(root, &["add", "-A"]);
    for args in [["--staged"].as_slice(), &["--changed", "HEAD"]] {
        let (code, said) = lint(root, args);
        assert!(said.contains(error), "{args:?}: {said}");
        assert!(matches!(code, Some(1 | 2)), "{args:?}: {code:?} {said}");
        assert!(!said.contains("eq_op"), "{args:?}: {said}");
    }
}

#[test]
fn a_rust_file_that_is_only_deleted_is_linted_by_its_crate() {
    let dir = crates();
    let root = dir.path();
    git(root, &["rm", "-q", "a/src/cup.rs"]);
    assert_told(root, "E0583");
    write(root, "c/src/lib.rs", "pub fn cup() {}\n");
    assert_told(root, "E0583");
}

#[test]
fn a_dependency_that_is_taken_out_is_missed_by_its_crate() {
    let dir = crates();
    let root = dir.path();
    write(root, "b/Cargo.toml", &package("b", ""));
    assert_told(root, "cargo/lockfile");
    let update = ["update", "--workspace", "--offline"];
    let updated = Command::new("cargo")
        .args(update)
        .current_dir(root)
        .status();
    assert!(updated.unwrap().success());
    assert_told(root, "E0433");
}

#[test]
fn a_deleted_file_that_nobody_misses_changes_nothing() {
    let dir = crates();
    let root = dir.path();
    write(root, "a/src/old.rs", "pub fn old() {}\n");
    write(root, "notes.txt", "tea\n");
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "more"]);
    git(root, &["rm", "-q", "a/src/old.rs", "notes.txt"]);
    for args in [["--staged"].as_slice(), &["--changed", "HEAD"]] {
        let (code, said) = lint(root, args);
        assert_eq!(code, Some(0), "{args:?}: {said}");
        assert!(!said.contains("eq_op"), "{args:?}: {said}");
    }
    git(root, &["rm", "-q", "a/src/cup.rs"]);
    let (code, said) = lint(root, &["--staged", "c"]);
    assert_eq!(code, Some(0), "{said}");
}

#[test]
fn a_go_file_that_is_only_deleted_is_missed_by_its_module() {
    if std::env::var_os("RASP_PARITY_GO").is_none() {
        return;
    }
    let dir = repository(&[
        ("go/go.mod", "module shop.example/tea\n\ngo 1.21\n"),
        (
            "go/a/a.go",
            "package a\n\n// F is.\nfunc F() int { return 1 }\n",
        ),
        (
            "go/a/h.go",
            "package a\n\n// H is.\nfunc H() int { return 1 }\n",
        ),
        (
            "go/b/b.go",
            "package b\n\nimport \"shop.example/tea/a\"\n\n// G is.\nfunc G() int { return a.H() }\n",
        ),
    ]);
    let root = dir.path();
    git(root, &["rm", "-q", "go/a/h.go"]);
    assert_told(root, "undefined: a.H");
}

#[test]
fn a_change_that_breaks_another_module_of_a_go_workspace_is_told() {
    if std::env::var_os("RASP_PARITY_GO").is_none() {
        return;
    }
    let dir = repository(&[
        ("m/go.mod", "module shop.example/m\n\ngo 1.21\n"),
        ("n/go.mod", "module shop.example/n\n\ngo 1.21\n"),
        ("go.work", "go 1.21\n\nuse (\n\t./m\n\t./n\n)\n"),
        (
            "m/a/a.go",
            "package a\n\n// F is.\nfunc F() int { return 1 }\n",
        ),
        (
            "n/n.go",
            "package n\n\nimport \"shop.example/m/a\"\n\n// G is.\nfunc G() int { return a.F() }\n",
        ),
    ]);
    let root = dir.path();
    write(
        root,
        "m/a/a.go",
        "package a\n\n// F is.\nfunc F() int { return 2 }\n",
    );
    let (code, said) = lint(root, &["--changed", "HEAD"]);
    assert_eq!(code, Some(0), "{said}");
    write(
        root,
        "m/a/a.go",
        "package a\n\n// F is.\nfunc F() string { return \"\" }\n",
    );
    for args in [["--changed", "HEAD"].as_slice(), &["--staged"]] {
        git(root, &["add", "-A"]);
        let (code, said) = lint(root, args);
        assert_eq!(code, Some(1), "{args:?}: {said}");
        assert!(said.contains("n/n.go:6"), "{args:?}: {said}");
    }
}
