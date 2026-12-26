use std::path::{Path, PathBuf};
use std::process::Command;

const LIBRARY: &str = "pub fn size(name: &String) -> usize {\n    name.len()\n}\n";

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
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
    (dir, root)
}

fn lint(root: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    lint_with(root, args, &[])
}

fn lint_with(root: &Path, args: &[&str], env: &[(&str, &str)]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("lint")
        .args(args)
        .envs(env.iter().copied())
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("CARGO_TERM_COLOR", "always")
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).replace('\\', "/"),
        String::from_utf8_lossy(&output.stderr).replace('\\', "/"),
    )
}

fn has_clippy() -> bool {
    let found = Command::new("cargo")
        .args(["clippy", "--version"])
        .output()
        .is_ok_and(|output| output.status.success());
    assert!(
        found || std::env::var_os("CI").is_none(),
        "cargo clippy must be installed in CI"
    );
    found
}

#[test]
fn a_cargo_workspace_that_cannot_load_keeps_the_findings_of_the_others() {
    if !has_clippy() {
        return;
    }
    let good =
        "[package]\nname = \"good\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n";
    let (_dir, root) = project(&[
        ("a/Cargo.toml", "[package]\nname = \n"),
        ("a/src/lib.rs", LIBRARY),
        ("b/Cargo.toml", good),
        ("b/src/lib.rs", LIBRARY),
    ]);
    let (code, stdout, stderr) = lint(&root, &["--output-format", "concise", "."]);
    assert_eq!(code, Some(2), "{stdout}{stderr}");
    assert!(
        stdout.contains("b/src/lib.rs:1:19: warning [clippy/ptr_arg]"),
        "{stdout}{stderr}"
    );
    assert!(
        stderr.contains("rasp: clippy could not lint a/Cargo.toml: ")
            && stderr.contains(" at a/Cargo.toml:2:"),
        "{stdout}{stderr}"
    );
    assert!(stdout.contains("incomplete"), "{stdout}{stderr}");
}

#[test]
fn a_broken_workspace_manifest_is_reported_once_with_its_place() {
    if !has_clippy() {
        return;
    }
    let member = |name: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n")
    };
    let (_dir, root) = project(&[
        ("Cargo.toml", "[workspace]\nmembers = [\"a\", \"b\"\n"),
        ("a/Cargo.toml", &member("a")),
        ("a/src/lib.rs", LIBRARY),
        ("b/Cargo.toml", &member("b")),
        ("b/src/lib.rs", LIBRARY),
    ]);
    let (_, stdout, stderr) = lint(&root, &["."]);
    assert_eq!(stderr.matches("could not lint").count(), 1, "{stderr}");
    assert!(stderr.contains(" at Cargo.toml:"), "{stderr}");
    assert!(stdout.contains("incomplete"), "{stdout}{stderr}");
}

#[test]
fn each_broken_manifest_is_reported_even_when_the_reason_is_the_same() {
    if !has_clippy() {
        return;
    }
    let lost = "[package]\nname = \"x\"\nversion = \"0.1.0\"\nedition = \"2024\"\nworkspace = \"../none\"\n";
    let no_name = "[package]\nversion = \"0.1.0\"\n";
    let good =
        "[package]\nname = \"good\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n";
    let (_dir, root) = project(&[
        ("a/Cargo.toml", lost),
        ("a/src/lib.rs", LIBRARY),
        ("b c/Cargo.toml", lost),
        ("b c/src/lib.rs", LIBRARY),
        ("d/Cargo.toml", no_name),
        ("d/src/lib.rs", LIBRARY),
        ("e/Cargo.toml", no_name),
        ("e/src/lib.rs", LIBRARY),
        ("good/Cargo.toml", good),
        ("good/src/lib.rs", LIBRARY),
    ]);
    let (_, stdout, stderr) = lint(&root, &["--output-format", "concise", "."]);
    for name in ["a", "b c", "d", "e"] {
        let told = format!("clippy could not lint {name}/Cargo.toml: ");
        assert_eq!(stderr.matches(&told).count(), 1, "{name}: {stderr}");
    }
    assert_eq!(stderr.matches("could not lint").count(), 4, "{stderr}");
    assert!(
        stdout.contains("good/src/lib.rs:1:19: warning [clippy/ptr_arg]"),
        "{stdout}{stderr}"
    );
}

#[test]
fn a_broken_manifest_beside_the_current_folder_has_a_plain_path() {
    if !has_clippy() {
        return;
    }
    let (_dir, root) = project(&[
        ("a/Cargo.toml", "[package]\nname = \n"),
        ("a/src/lib.rs", LIBRARY),
        ("sub/x.txt", ""),
    ]);
    let (_, stdout, stderr) = lint(&root.join("sub"), &["../a"]);
    assert!(
        stderr.contains("clippy could not lint ") && !stderr.contains("sub/../"),
        "{stdout}{stderr}"
    );
}

#[test]
fn a_workspace_that_lists_a_missing_member_is_reported_once() {
    if !has_clippy() {
        return;
    }
    let member = |name: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n")
    };
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"a\", \"b\", \"gone\"]\nresolver = \"3\"\n",
        ),
        ("a/Cargo.toml", &member("a")),
        ("a/src/lib.rs", LIBRARY),
        ("b/Cargo.toml", &member("b")),
        ("b/src/lib.rs", LIBRARY),
    ]);
    let (_, _, stderr) = lint(&root, &["."]);
    assert_eq!(stderr.matches("could not lint").count(), 1, "{stderr}");
    assert!(
        stderr.contains("clippy could not lint Cargo.toml: "),
        "{stderr}"
    );
}

#[test]
fn a_crate_that_waits_for_one_with_a_compile_error_is_not_clean() {
    if !has_clippy() {
        return;
    }
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"apart\", \"good\", \"stuck\"]\nresolver = \"3\"\n",
        ),
        (
            "apart/Cargo.toml",
            "[package]\nname = \"apart\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        ("apart/src/lib.rs", LIBRARY),
        (
            "good/Cargo.toml",
            "[package]\nname = \"good\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nstuck = { path = \"../stuck\" }\n",
        ),
        ("good/build.rs", "fn main() {}\n"),
        ("good/src/lib.rs", LIBRARY),
        (
            "stuck/Cargo.toml",
            "[package]\nname = \"stuck\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        (
            "stuck/src/lib.rs",
            "pub fn one() -> i32 {\n    \"one\"\n}\n",
        ),
    ]);
    let (_, stdout, stderr) = lint(&root, &["good/src/lib.rs"]);
    assert!(
        stderr.contains(
            "clippy could not lint good/Cargo.toml: stuck/src/lib.rs:2:5 has an error that stops it: mismatched types"
        ),
        "{stdout}{stderr}"
    );
    let (code, stdout, stderr) = lint(&root, &["."]);
    assert_eq!(code, Some(1), "{stdout}{stderr}");
    assert!(stdout.contains("rustc/E0308"), "{stdout}{stderr}");
    assert!(
        stdout.contains("Skipped 1 file: 1 not reached, because clippy stopped at an error before"),
        "{stdout}{stderr}"
    );
    let (_, stdout, stderr) = lint(&root, &["--output-format", "concise", "apart"]);
    assert!(!stderr.contains("could not lint"), "{stdout}{stderr}");
    assert!(stdout.contains("clippy/ptr_arg"), "{stdout}{stderr}");
}

#[test]
fn a_file_beside_one_that_does_not_compile_is_not_clean() {
    if !has_clippy() {
        return;
    }
    let wrong = "pub fn one() -> i32 {\n    \"one\"\n}\n";
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[package]\nname = \"both\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        (
            "src/main.rs",
            "mod other;\n\nfn main() {\n    _ = other::one();\n}\n",
        ),
        ("src/other.rs", wrong),
    ]);
    let (_, stdout, stderr) = lint(&root, &["src/main.rs"]);
    assert!(
        stderr.contains("could not lint Cargo.toml: src/other.rs:2:5 has an error that stops it: mismatched types"),
        "{stdout}{stderr}"
    );
    let (_, stdout, stderr) = lint(&root, &["."]);
    assert!(!stderr.contains("could not lint"), "{stdout}{stderr}");
}

#[test]
fn a_test_that_waits_for_a_dev_dependency_with_a_compile_error_is_not_clean() {
    if !has_clippy() {
        return;
    }
    let member = |name: &str, more: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{more}")
    };
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"dev\", \"feat\", \"free\", \"p\"]\nresolver = \"3\"\n",
        ),
        (
            "dev/Cargo.toml",
            &member("dev", "\n[dev-dependencies]\np = { path = \"../p\" }\n"),
        ),
        ("dev/src/lib.rs", "pub fn a() {}\n"),
        ("dev/tests/t.rs", "#[test]\nfn t() {\n    p::one();\n}\n"),
        (
            "free/Cargo.toml",
            &member(
                "free",
                "\n[dependencies]\np = { path = \"../p\", optional = true }\n",
            ),
        ),
        ("free/src/lib.rs", "pub fn a() {}\n"),
        ("scripts/loose.rs", "fn main() {}\n"),
        (
            "feat/Cargo.toml",
            &member(
                "feat",
                "\n[features]\nz = []\n\n[[bin]]\nname = \"feat\"\nrequired-features = [\"z\"]\n",
            ),
        ),
        ("feat/src/main.rs", "fn main() {}\n"),
        ("p/Cargo.toml", &member("p", "")),
        ("p/src/lib.rs", "pub fn one() -> i32 {\n    \"one\"\n}\n"),
    ]);
    let (_, stdout, stderr) = lint(&root, &["dev"]);
    assert!(
        stderr.contains(
            "could not lint dev/Cargo.toml: p/src/lib.rs:2:5 has an error that stops it: mismatched types"
        ),
        "{stdout}{stderr}"
    );
    for path in ["free", "scripts", "feat"] {
        let (_, stdout, stderr) = lint(&root, &[path]);
        assert!(
            !stderr.contains("could not lint"),
            "{path}: {stdout}{stderr}"
        );
    }
}

#[test]
fn an_error_in_a_module_outside_the_package_is_a_finding() {
    if !has_clippy() {
        return;
    }
    let member = |name: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n")
    };
    let shared = "#[path = \"../../shared/s.rs\"]\npub mod s;\n";
    let (_dir, root) = project(&[
        ("Cargo.toml", "[workspace]\nmembers = [\"p\", \"r\"]\n"),
        ("p/Cargo.toml", &member("p")),
        ("p/src/lib.rs", shared),
        ("r/Cargo.toml", &member("r")),
        ("r/src/lib.rs", shared),
        ("shared/s.rs", "pub fn one() -> i32 {\n    \"one\"\n}\n"),
    ]);
    let (code, stdout, stderr) = lint(&root, &["--output-format", "concise", "."]);
    assert_eq!(code, Some(1), "{stdout}{stderr}");
    assert_eq!(
        stdout.matches("shared/s.rs:2:5: error").count(),
        1,
        "{stdout}{stderr}"
    );
    assert!(!stderr.contains("could not lint"), "{stdout}{stderr}");
}

#[test]
fn a_crate_that_cannot_build_is_reported_next_to_the_findings_of_the_others() {
    if !has_clippy() {
        return;
    }
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"good\", \"stuck\"]\nresolver = \"3\"\n",
        ),
        (
            "good/Cargo.toml",
            "[package]\nname = \"good\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        ("good/src/lib.rs", LIBRARY),
        (
            "stuck/Cargo.toml",
            "[package]\nname = \"stuck\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        (
            "stuck/build.rs",
            "fn main() {\n    std::process::exit(3);\n}\n",
        ),
        ("stuck/src/lib.rs", LIBRARY),
    ]);
    let (code, stdout, stderr) = lint(&root, &["--output-format", "concise", "."]);
    assert_eq!(code, Some(2), "{stdout}{stderr}");
    assert!(
        stdout.contains("good/src/lib.rs:1:19: warning [clippy/ptr_arg]"),
        "{stdout}{stderr}"
    );
    assert!(!stdout.contains("stuck/src/lib.rs"), "{stdout}");
    assert!(
        stderr.contains("rasp: clippy could not lint stuck/Cargo.toml: failed to run custom build command for `stuck v0.1.0"),
        "{stdout}{stderr}"
    );
}

#[test]
fn a_crate_with_a_compile_error_is_only_a_finding() {
    if !has_clippy() {
        return;
    }
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[package]\nname = \"wrong\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        ("src/lib.rs", "pub fn one() -> i32 {\n    \"one\"\n}\n"),
    ]);
    let (code, stdout, stderr) = lint(&root, &["--output-format", "concise", "."]);
    assert_eq!(code, Some(1), "{stdout}{stderr}");
    assert!(stdout.contains("[rustc/E0308]"), "{stdout}{stderr}");
    assert!(!stderr.contains("could not lint"), "{stdout}{stderr}");
}

#[test]
fn a_php_project_with_a_broken_mago_config_keeps_the_findings_of_the_others() {
    if std::env::var_os("RASP_PARITY_MAGO").is_none() {
        assert!(
            std::env::var_os("CI").is_none(),
            "RASP_PARITY_MAGO must point at the official mago binary in CI"
        );
        return;
    }
    let text = "<?php\n\neval('x');\n";
    let (_dir, root) = project(&[
        ("a/mago.toml", "no-such-key = [\n"),
        ("a/index.php", text),
        ("b/mago.toml", ""),
        ("b/index.php", text),
    ]);
    let (code, stdout, stderr) = lint(&root, &["--output-format", "concise", "."]);
    assert_eq!(code, Some(2), "{stdout}{stderr}");
    assert!(
        stdout.contains("b/index.php:3:1: error [mago/no-eval]"),
        "{stdout}{stderr}"
    );
    assert!(
        stderr.contains("rasp: mago could not lint a: "),
        "{stdout}{stderr}"
    );
}

#[test]
fn a_php_project_with_a_broken_mago_config_keeps_the_fixes_of_the_others() {
    if std::env::var_os("RASP_PARITY_MAGO").is_none() {
        assert!(
            std::env::var_os("CI").is_none(),
            "RASP_PARITY_MAGO must point at the official mago binary in CI"
        );
        return;
    }
    let text = "<?php\n\n$a = array(1);\n";
    let (_dir, root) = project(&[
        ("a/mago.toml", "no-such-key = [\n"),
        ("a/index.php", text),
        ("b/mago.toml", ""),
        ("b/index.php", text),
    ]);
    let (code, stdout, stderr) = lint(&root, &["--fix", "."]);
    let read = |name: &str| std::fs::read_to_string(root.join(name)).unwrap();
    assert_eq!(read("a/index.php"), text, "{stdout}{stderr}");
    assert_eq!(
        read("b/index.php"),
        "<?php\n\n$a = [1];\n",
        "{stdout}{stderr}"
    );
    assert_ne!(code, Some(0), "{stdout}{stderr}");
}

#[test]
fn a_file_that_waits_for_the_library_of_its_package_is_not_clean() {
    if !has_clippy() {
        return;
    }
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[package]\nname = \"own\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        (
            "src/lib.rs",
            "pub mod part;\n\npub fn same(x: u8) -> bool {\n    x == x\n}\n",
        ),
        ("src/part.rs", "pub fn part() {}\n"),
        (
            "tests/t.rs",
            "#[test]\nfn t() {\n    let _: i32 = \"s\";\n}\n",
        ),
    ]);
    let (_, stdout, stderr) = lint(&root, &["tests/t.rs"]);
    assert!(
        stderr.contains("could not lint Cargo.toml: src/lib.rs:4:5 has an error that stops it: equal expressions"),
        "{stdout}{stderr}"
    );
    std::fs::write(root.join("src/lib.rs"), "pub mod part;\n").unwrap();
    for path in ["src/lib.rs", "src/part.rs"] {
        let (code, stdout, stderr) = lint(&root, &[path]);
        assert_eq!(code, Some(0), "{path}: {stdout}{stderr}");
        assert!(
            !stderr.contains("could not lint"),
            "{path}: {stdout}{stderr}"
        );
    }
}

#[test]
fn a_crate_is_not_blamed_on_an_error_that_does_not_stop_it() {
    if !has_clippy() {
        return;
    }
    let member = |name: &str, more: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{more}")
    };
    let wrong = "pub fn one() -> i32 {\n    \"one\"\n}\n";
    let on =
        |table: &str, name: &str| format!("\n[{table}]\n{name} = {{ path = \"../{name}\" }}\n");
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"a\", \"bad\", \"c\", \"tool\", \"user\"]\nresolver = \"3\"\n",
        ),
        (
            "a/Cargo.toml",
            &member(
                "a",
                &(on("dependencies", "c")
                    + &on("target.'cfg(any(unix, windows))'.dev-dependencies", "bad")),
            ),
        ),
        ("a/src/lib.rs", "pub fn a() {}\n"),
        ("a/tests/t.rs", "#[test]\nfn t() {\n    bad::one();\n}\n"),
        ("bad/Cargo.toml", &member("bad", "")),
        ("bad/src/lib.rs", wrong),
        ("c/Cargo.toml", &member("c", "")),
        ("c/src/lib.rs", "pub fn c() {}\n"),
        (
            "c/tests/t.rs",
            "#[test]\nfn t() {\n    let _: i32 = \"s\";\n}\n",
        ),
        ("tool/Cargo.toml", &member("tool", "")),
        ("tool/src/main.rs", "fn main() {}\n"),
        (
            "user/Cargo.toml",
            &member("user", &on("dependencies", "tool")),
        ),
        ("user/src/lib.rs", "pub fn user() {}\n"),
    ]);
    let (_, stdout, stderr) = lint(&root, &["a"]);
    assert!(
        stderr.contains("could not lint a/Cargo.toml: bad/src/lib.rs:2:5 has an error that stops it: mismatched types"),
        "{stdout}{stderr}"
    );
    let (code, stdout, stderr) = lint(&root, &["user"]);
    assert_eq!(code, Some(0), "{stdout}{stderr}");
    assert!(!stderr.contains("could not lint"), "{stdout}{stderr}");
}

#[test]
fn a_module_shared_by_two_workspaces_is_reported_once_and_left_by_a_fix() {
    if !has_clippy() {
        return;
    }
    let member = |name: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n")
    };
    let shared = "#[path = \"../../shared/s.rs\"]\npub mod s;\n";
    let (_dir, root) = project(&[
        ("p/Cargo.toml", &member("p")),
        ("p/src/lib.rs", shared),
        ("q/Cargo.toml", &member("q")),
        ("q/src/lib.rs", shared),
        ("shared/s.rs", "pub fn one() -> i32 {\n    return 1;\n}\n"),
    ]);
    let (_, stdout, stderr) = lint(&root, &["--output-format", "concise", "."]);
    assert_eq!(
        stdout.matches("clippy/needless_return").count(),
        1,
        "{stdout}{stderr}"
    );
    drop(lint(&root, &["--fix", "."]));
    assert_eq!(
        std::fs::read_to_string(root.join("shared/s.rs")).unwrap(),
        "pub fn one() -> i32 {\n    return 1;\n}\n"
    );
}

#[test]
fn a_healthy_file_beside_a_target_that_fails_is_clean() {
    if !has_clippy() {
        return;
    }
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[package]\nname = \"own\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[[test]]\nname = \"off\"\ntest = false\n",
        ),
        ("benches/speed.rs", "fn main() {}\n"),
        ("examples/show.rs", "fn main() {}\n"),
        ("src/lib.rs", "pub mod part;\n\n#[cfg(test)]\nmod wrong;\n"),
        ("src/loose.rs", "pub fn loose() {}\n"),
        ("src/main.rs", "fn main() {\n    let _: i32 = \"s\";\n}\n"),
        ("src/part.rs", "pub fn part() {}\n"),
        ("src/wrong.rs", "pub fn one() -> i32 {\n    \"one\"\n}\n"),
        ("tests/off.rs", "fn main() {}\n"),
        ("tests/ui/case.rs", "fn main() {}\n"),
        (
            "tests/on.rs",
            "#[test]\nfn on() {\n    let _: i32 = \"s\";\n}\n",
        ),
    ]);
    for path in ["benches/speed.rs", "examples/show.rs"] {
        let (code, stdout, stderr) = lint(&root, &[path]);
        assert_eq!(code, Some(0), "{path}: {stdout}{stderr}");
        assert!(
            !stderr.contains("could not lint"),
            "{path}: {stdout}{stderr}"
        );
    }
    for (path, broken) in [
        ("src/loose.rs", ["src/main.rs", "src/wrong.rs"]),
        ("src/part.rs", ["src/wrong.rs"; 2]),
        ("tests/off.rs", ["tests/on.rs"; 2]),
        ("tests/ui/case.rs", ["tests/on.rs"; 2]),
    ] {
        let (code, stdout, stderr) = lint(&root, &[path]);
        assert_eq!(code, Some(2), "{path}: {stdout}{stderr}");
        assert!(
            broken
                .iter()
                .any(|file| stderr.contains(&format!("could not lint Cargo.toml: {file}:")))
                && stderr.contains("mismatched types"),
            "{path}: {stdout}{stderr}"
        );
    }
}

#[test]
fn a_module_beside_a_denied_lint_is_clean_and_a_bin_that_waits_is_not() {
    if !has_clippy() {
        return;
    }
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[package]\nname = \"own\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[features]\ndefault = [\"full\"]\nfull = [\"tool\"]\ntool = []\n\n[[bin]]\nname = \"own\"\nrequired-features = [\"tool\"]\n",
        ),
        (
            "examples/shown.rs",
            "fn main() {\n    let x = 1;\n    _ = x == x;\n}\n",
        ),
        (
            "src/lib.rs",
            "pub mod part;\n\npub fn same(x: u8) -> bool {\n    x == x\n}\n",
        ),
        ("src/main.rs", "fn main() {}\n"),
        ("src/part.rs", "pub fn part() {}\n"),
    ]);
    let (code, stdout, stderr) = lint(&root, &["src/part.rs"]);
    assert_eq!(code, Some(0), "{stdout}{stderr}");
    for paths in [&["src/main.rs"][..], &["src/main.rs", "examples/shown.rs"]] {
        let (_, stdout, stderr) = lint(&root, paths);
        assert!(
            stderr.contains("could not lint Cargo.toml: src/lib.rs:4:5 has an error that stops it: equal expressions"),
            "{stdout}{stderr}"
        );
    }
}

#[test]
fn a_module_with_a_dash_in_its_name_beside_a_compile_error_is_not_clean() {
    if !has_clippy() {
        return;
    }
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[package]\nname = \"own\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        (
            "src/lib.rs",
            "#[path = \"my-mod.rs\"]\nmod my_mod;\nmod partial;\n\npub fn one() -> i32 {\n    \"one\"\n}\n",
        ),
        ("src/my-mod.rs", "pub fn a() {}\n"),
        ("src/part.rs", "pub fn a() {}\n"),
        ("src/partial.rs", "pub fn a() {}\n"),
    ]);
    for path in ["src/my-mod.rs", "src/partial.rs"] {
        let (_, stdout, stderr) = lint(&root, &[path]);
        assert!(
            stderr.contains("could not lint Cargo.toml: src/lib.rs:6:5 has an error that stops it: mismatched types"),
            "{path}: {stdout}{stderr}"
        );
    }
    let (code, stdout, stderr) = lint(&root, &["src/part.rs"]);
    assert_eq!(code, Some(2), "{stdout}{stderr}");
}

#[test]
fn the_reason_is_the_same_when_cargo_is_set_to_colors_and_details() {
    if !has_clippy() {
        return;
    }
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"good\", \"stuck\"]\nresolver = \"3\"\n",
        ),
        (
            "good/Cargo.toml",
            "[package]\nname = \"good\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        ("good/src/lib.rs", LIBRARY),
        (
            "stuck/Cargo.toml",
            "[package]\nname = \"stuck\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        (
            "stuck/build.rs",
            "fn main() {\n    std::process::exit(3);\n}\n",
        ),
        ("stuck/src/lib.rs", LIBRARY),
        ("wrong/Cargo.toml", "[package]\nname = \n"),
        ("wrong/src/lib.rs", LIBRARY),
    ]);
    let (code, _, stderr) = lint_with(
        &root,
        &["--output-format", "concise", "."],
        &[
            ("CARGO_TERM_COLOR", "always"),
            ("CARGO_TERM_PROGRESS_WHEN", "always"),
            ("CARGO_TERM_PROGRESS_WIDTH", "80"),
            ("CARGO_TERM_VERBOSE", "true"),
        ],
    );
    assert_eq!(code, Some(2), "{stderr}");
    assert!(
        stderr.contains("clippy could not lint stuck/Cargo.toml: failed to run custom build command for `stuck v0.1.0"),
        "{stderr}"
    );
    assert!(
        stderr.contains("clippy could not lint wrong/Cargo.toml: error: "),
        "{stderr}"
    );
    assert!(!stderr.contains('\u{1b}'), "{stderr}");
}

#[cfg(unix)]
#[test]
fn an_error_line_of_a_compiler_wrapper_does_not_make_the_run_incomplete() {
    if !has_clippy() {
        return;
    }
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[package]\nname = \"wrong\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        ("src/lib.rs", "pub fn size() -> usize {\n    \"text\"\n}\n"),
    ]);
    let wrapper = wrapper(
        &root,
        "\"$@\" && exit 0\necho \"error: process didn't exit successfully: \\`$1\\` (exit status: 1)\" >&2\nexit 1",
    );
    let args = ["--output-format", "concise", "src/lib.rs"];
    let (plain, _, without) = lint(&root, &args);
    let (code, stdout, stderr) = lint_with(&root, &args, &[("RUSTC_WRAPPER", &wrapper)]);
    assert_eq!(code, Some(1), "{stdout}{stderr}");
    assert_eq!(code, plain, "{stdout}{stderr}{without}");
    assert!(stdout.contains("[rustc/E0308]"), "{stdout}{stderr}");
    assert!(!stderr.contains("could not lint"), "{stderr}");
}

#[cfg(unix)]
fn wrapper(root: &Path, body: &str) -> String {
    use std::os::unix::fs::PermissionsExt as _;

    let path = root.join("wrapper.txt");
    std::fs::write(&path, format!("#!/bin/sh\n{body}\nexec \"$@\"\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path.display().to_string()
}

#[cfg(unix)]
fn wrapper_that_kills(root: &Path, crates: &[&str], line: &str) -> String {
    let cases: Vec<String> = crates
        .iter()
        .map(|name| format!("*\"--crate-name {name} \"*) {line}exit 1 ;; "))
        .collect();
    wrapper(root, &format!("case \"$*\" in {}esac", cases.concat()))
}

#[cfg(unix)]
#[test]
fn targets_whose_compiler_was_killed_are_named_beside_one_with_an_error() {
    if !has_clippy() {
        return;
    }
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[package]\nname = \"both\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        ("src/lib.rs", "pub fn one() -> usize {\n    1\n}\n"),
        (
            "tests/alpha.rs",
            "#[test]\nfn a() {\n    let _x: usize = \"t\";\n}\n",
        ),
        (
            "tests/beta.rs",
            "#[test]\nfn b() {\n    assert!(both::one() == 1);\n}\n",
        ),
        (
            "tests/delta.rs",
            "#[test]\nfn d() {\n    assert!(both::one() == 1);\n}\n",
        ),
    ]);
    let named = "clippy could not lint Cargo.toml: error: could not compile `both` (test \"beta\"), `both` (test \"delta\")\n";
    for line in [
        "",
        "echo \"error: process didn't exit successfully: \\`$1\\`\" >&2; ",
    ] {
        let wrapper = wrapper_that_kills(&root, &["beta", "delta"], line);
        let run = |path: &str| {
            drop(std::fs::remove_dir_all(root.join("target")));
            std::fs::create_dir_all(root.join("target")).unwrap();
            lint_with(
                &root,
                &["--no-cache", "--output-format", "concise", path],
                &[("RUSTC_WRAPPER", &wrapper)],
            )
        };
        let (code, stdout, stderr) = run(".");
        assert_eq!(code, Some(2), "{stdout}{stderr}");
        assert!(
            stdout.contains("tests/alpha.rs:3:21: error [rustc/E0308]"),
            "{stdout}"
        );
        assert!(stdout.contains("incomplete"), "{stdout}{stderr}");
        assert!(stderr.contains(named), "{stdout}{stderr}");
        for path in ["src/lib.rs", "tests/beta.rs", "tests/delta.rs"] {
            let (code, stdout, stderr) = run(path);
            assert_eq!(code, Some(2), "{path}: {stdout}{stderr}");
            assert!(stderr.contains(named), "{path}: {stdout}{stderr}");
        }
    }
}

#[cfg(unix)]
#[test]
fn a_killed_compiler_does_not_hide_what_a_compile_error_stopped() {
    if !has_clippy() {
        return;
    }
    let package = |name: &str, rest: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{rest}")
    };
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"base\", \"beta\", \"user\"]\nresolver = \"3\"\n",
        ),
        ("base/Cargo.toml", &package("base", "")),
        (
            "base/src/lib.rs",
            "pub fn size() -> usize {\n    \"text\"\n}\n",
        ),
        ("beta/Cargo.toml", &package("beta", "")),
        ("beta/src/lib.rs", LIBRARY),
        (
            "user/Cargo.toml",
            &package("user", "\n[dependencies]\nbase = { path = \"../base\" }\n"),
        ),
        (
            "user/src/lib.rs",
            "pub fn size() -> usize {\n    base::size()\n}\n",
        ),
        ("target/.keep", ""),
    ]);
    let wrapper = wrapper_that_kills(&root, &["beta"], "");
    let (code, stdout, stderr) = lint_with(
        &root,
        &["--no-cache", "--output-format", "concise", "."],
        &[("RUSTC_WRAPPER", &wrapper)],
    );
    assert_eq!(code, Some(2), "{stdout}{stderr}");
    assert!(
        stdout.contains("base/src/lib.rs:2:5: error [rustc/E0308]")
            && stdout.contains("2 not reached, because clippy stopped at an error before"),
        "{stdout}{stderr}"
    );
    assert!(
        stderr.contains(
            "clippy could not lint beta/Cargo.toml: error: could not compile `beta` (lib test), `beta` (lib)\n"
        ),
        "{stdout}{stderr}"
    );
    assert_eq!(stderr.matches("beta/Cargo.toml").count(), 1, "{stderr}");
}

#[cfg(unix)]
#[test]
fn one_killed_compile_of_a_source_with_two_is_never_a_clean_run() {
    if !has_clippy() {
        return;
    }
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[package]\nname = \"twice\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[lib]\npath = \"src/lib.rs\"\n",
        ),
        (
            "src/lib.rs",
            "mod part;\n\npub fn part() -> usize {\n    part::size()\n}\n",
        ),
        ("src/part.rs", "pub fn size() -> usize {\n    1\n}\n"),
    ]);
    for (sign, named) in [
        (" --test ", "`twice` (lib test)"),
        (" --crate-type lib ", "`twice` (lib)"),
        (" --crate-name twice ", "`twice` (lib test), `twice` (lib)"),
    ] {
        let wrapper = wrapper(
            &root,
            &format!(
                "case \" $* \" in *\"--crate-name twice \"*) case \" $* \" in *\"{sign}\"*) kill -9 $$ ;; esac ;; esac"
            ),
        );
        for path in [".", "src/lib.rs", "src/part.rs"] {
            drop(std::fs::remove_dir_all(root.join("target")));
            std::fs::create_dir_all(root.join("target")).unwrap();
            let (_, stdout, stderr) = lint_with(
                &root,
                &["--no-cache", "--output-format", "concise", path],
                &[("RUSTC_WRAPPER", &wrapper)],
            );
            assert!(
                stderr.contains(&format!(
                    "clippy could not lint Cargo.toml: error: could not compile {named}\n"
                )),
                "{sign} {path}: {stdout}{stderr}"
            );
            assert!(stdout.contains("incomplete"), "{sign} {path}: {stdout}");
        }
    }
}

#[cfg(unix)]
#[test]
fn a_compiler_killed_after_it_reported_an_error_is_named() {
    if !has_clippy() {
        return;
    }
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[package]\nname = \"early\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        (
            "src/lib.rs",
            "pub mod other;\n\npub fn same(x: u8) -> bool {\n    x == x\n}\n",
        ),
        ("src/other.rs", "pub fn other() {}\n"),
        ("target/.keep", ""),
    ]);
    let wrapper = wrapper(
        &root,
        "case \"$*\" in *\"--crate-name early \"*) \"$@\"; kill -9 $$ ;; esac",
    );
    for path in [".", "src/lib.rs", "src/other.rs"] {
        let (_, stdout, stderr) = lint_with(
            &root,
            &["--no-cache", "--output-format", "concise", path],
            &[("RUSTC_WRAPPER", &wrapper)],
        );
        assert!(
            stderr.contains("could not compile `early` (lib"),
            "{path}: {stdout}{stderr}"
        );
        assert!(stdout.contains("incomplete"), "{path}: {stdout}");
    }
}

#[cfg(unix)]
#[test]
fn a_killed_target_whose_source_is_outside_its_package_is_named() {
    if !has_clippy() {
        return;
    }
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"far\", \"wrong\"]\nresolver = \"3\"\n",
        ),
        (
            "far/Cargo.toml",
            "[package]\nname = \"far\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[lib]\npath = \"../shared/far.rs\"\n",
        ),
        ("shared/far.rs", LIBRARY),
        (
            "wrong/Cargo.toml",
            "[package]\nname = \"wrong\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        (
            "wrong/src/lib.rs",
            "pub fn size() -> usize {\n    \"text\"\n}\n",
        ),
        ("target/.keep", ""),
    ]);
    let wrapper = wrapper(
        &root,
        "case \"$*\" in *\"--crate-name far \"*) kill -9 $$ ;; esac",
    );
    let (_, stdout, stderr) = lint_with(
        &root,
        &["--no-cache", "--output-format", "concise", "."],
        &[("RUSTC_WRAPPER", &wrapper)],
    );
    assert!(
        stderr.contains("could not compile `far` (lib"),
        "{stdout}{stderr}"
    );
}

#[test]
fn a_color_setting_that_cargo_refuses_does_not_hide_a_file_that_waits() {
    if !has_clippy() {
        return;
    }
    let package = |name: &str, rest: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{rest}")
    };
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"base\", \"user\"]\nresolver = \"3\"\n",
        ),
        ("base/Cargo.toml", &package("base", "")),
        (
            "base/src/lib.rs",
            "pub fn size() -> usize {\n    \"text\"\n}\n",
        ),
        (
            "user/Cargo.toml",
            &package("user", "\n[dependencies]\nbase = { path = \"../base\" }\n"),
        ),
        (
            "user/src/lib.rs",
            "pub fn size() -> usize {\n    base::size()\n}\n",
        ),
    ]);
    let (code, stdout, stderr) = lint_with(
        &root,
        &["--output-format", "concise", "user/src/lib.rs"],
        &[("CARGO_TERM_COLOR", "sometimes")],
    );
    assert_eq!(code, Some(2), "{stdout}{stderr}");
    assert!(
        stderr.contains(
            "clippy could not lint user/Cargo.toml: base/src/lib.rs:2:5 has an error that stops it: mismatched types"
        ),
        "{stderr}"
    );
}

#[cfg(unix)]
#[test]
fn a_killed_compile_that_reads_a_file_of_another_target_is_named() {
    if !has_clippy() {
        return;
    }
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[package]\nname = \"shares\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        ("src/lib.rs", "pub fn one() -> usize {\n    1\n}\n"),
        ("tests/common.rs", "pub fn common() {}\n"),
        (
            "tests/beta.rs",
            "mod common;\n\n#[test]\nfn b() {\n    common::common();\n}\n",
        ),
        ("target/.keep", ""),
    ]);
    let wrapper = wrapper_that_kills(&root, &["beta"], "");
    let (code, stdout, stderr) = lint_with(
        &root,
        &[
            "--no-cache",
            "--output-format",
            "concise",
            "tests/common.rs",
        ],
        &[("RUSTC_WRAPPER", &wrapper)],
    );
    assert_eq!(code, Some(2), "{stdout}{stderr}");
    assert!(
        stderr.contains("could not compile `shares` (test \"beta\")\n"),
        "{stdout}{stderr}"
    );
}

#[cfg(unix)]
#[test]
fn an_error_outside_the_workspace_is_still_the_reason_beside_a_killed_compile() {
    if !has_clippy() {
        return;
    }
    let package = |name: &str, needs: &str| {
        let needs = if needs.is_empty() {
            String::new()
        } else {
            format!("\n[dependencies]\n{needs} = {{ path = \"../{needs}\" }}\n")
        };
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{needs}")
    };
    let calls = |name: &str| format!("pub fn size() -> usize {{\n    {name}::size()\n}}\n");
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"two\", \"user\"]\nexclude = [\"near\", \"wrong\"]\nresolver = \"3\"\n",
        ),
        ("near/Cargo.toml", &package("near", "wrong")),
        ("near/src/lib.rs", &calls("wrong")),
        ("two/Cargo.toml", &package("two", "")),
        ("two/src/lib.rs", LIBRARY),
        ("user/Cargo.toml", &package("user", "near")),
        ("user/src/lib.rs", &calls("near")),
        ("wrong/Cargo.toml", &package("wrong", "")),
        (
            "wrong/src/lib.rs",
            "pub fn size() -> usize {\n    \"text\"\n}\n",
        ),
        ("target/.keep", ""),
    ]);
    let wrapper = wrapper_that_kills(&root, &["two"], "");
    let (_, stdout, stderr) = lint_with(
        &root,
        &[
            "--no-cache",
            "--output-format",
            "concise",
            "user/src/lib.rs",
        ],
        &[("RUSTC_WRAPPER", &wrapper)],
    );
    for reason in [
        "clippy could not lint user/Cargo.toml: wrong/src/lib.rs:2:5 has an error that stops it: mismatched types\n",
        "clippy could not lint two/Cargo.toml: error: could not compile `two` (lib",
    ] {
        assert!(stderr.contains(reason), "{stdout}{stderr}");
    }
}

#[cfg(unix)]
#[test]
fn an_error_that_no_path_dependency_leads_to_is_still_the_reason_beside_a_killed_compile() {
    if !has_clippy() {
        return;
    }
    let package = |name: &str, needs: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{needs}")
    };
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"base\", \"two\", \"user\"]\nexclude = [\"mid\"]\nresolver = \"3\"\n",
        ),
        ("base/Cargo.toml", &package("base", "")),
        (
            "base/src/lib.rs",
            "pub fn size() -> usize {\n    \"text\"\n}\n",
        ),
        (
            "mid/Cargo.toml",
            &package("mid", "\n[dependencies]\nbase = { path = \"../base\" }\n"),
        ),
        (
            "mid/src/lib.rs",
            "pub fn size() -> usize {\n    base::size()\n}\n",
        ),
        ("two/Cargo.toml", &package("two", "")),
        ("two/src/lib.rs", LIBRARY),
        (
            "user/Cargo.toml",
            &package("user", "\n[dependencies]\nmid = { path = \"../mid\" }\n"),
        ),
        (
            "user/src/lib.rs",
            "pub fn size() -> usize {\n    mid::size()\n}\n",
        ),
        ("target/.keep", ""),
    ]);
    let wrapper = wrapper_that_kills(&root, &["two"], "");
    let (_, stdout, stderr) = lint_with(
        &root,
        &["--no-cache", "--output-format", "concise", "."],
        &[("RUSTC_WRAPPER", &wrapper)],
    );
    assert!(
        stdout.contains("base/src/lib.rs:2:5: error [rustc/E0308]")
            && stdout.contains("3 not reached, because clippy stopped at an error before"),
        "{stdout}{stderr}"
    );
    assert!(
        stderr
            .contains("clippy could not lint two/Cargo.toml: error: could not compile `two` (lib"),
        "{stdout}{stderr}"
    );
    assert_eq!(
        stderr.matches("two/Cargo.toml").count(),
        1,
        "{stdout}{stderr}"
    );
}
