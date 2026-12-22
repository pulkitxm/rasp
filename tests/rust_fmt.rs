use std::path::{Path, PathBuf};
use std::process::Command;

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    (dir, root)
}

fn fmt(root: &Path, args: &[&str]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("fmt")
        .args(args)
        .current_dir(root)
        .env("PATH", "")
        .env("HOME", root.join("home"))
        .env("USERPROFILE", root.join("home"))
        .env("RASP_CACHE_DIR", root.join("cache"))
        .env("NO_COLOR", "1")
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("RUSTUP_TOOLCHAIN")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let printed = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.code(), printed)
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap()
}

#[test]
fn rust_is_formatted_without_a_toolchain() {
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"app\"]\n\n[workspace.package]\nedition = \"2024\"\n",
        ),
        (
            "app/Cargo.toml",
            "[package]\nname = \"app\"\nedition.workspace = true\n",
        ),
        ("rustfmt.toml", "max_width = 40\n"),
        (
            "app/src/lib.rs",
            "use b::{Zed, aim};\nasync fn first(name:&str,other:&str)->usize{name.len()+other.len()}\n",
        ),
    ]);
    let (code, printed) = fmt(&root, &["app/src/lib.rs"]);
    assert_eq!(code, Some(0), "{printed}");
    assert_eq!(
        read(&root, "app/src/lib.rs"),
        "use b::{Zed, aim};\nasync fn first(\n    name: &str,\n    other: &str,\n) -> usize {\n    name.len() + other.len()\n}\n"
    );
    let (code, printed) = fmt(&root, &["app/src/lib.rs", "--check"]);
    assert_eq!(code, Some(0), "{printed}");
}

#[test]
fn a_changed_rustfmt_toml_is_not_served_from_the_cache() {
    let (_dir, root) = project(&[("lib.rs", "fn main() {\n    let a = 1;\n}\n")]);
    assert_eq!(fmt(&root, &["--check", "lib.rs"]).0, Some(0));
    std::fs::write(root.join("rustfmt.toml"), "tab_spaces = 2\n").unwrap();
    assert_eq!(fmt(&root, &["lib.rs"]).0, Some(0));
    assert_eq!(read(&root, "lib.rs"), "fn main() {\n  let a = 1;\n}\n");
}

#[test]
fn a_file_that_cannot_be_formatted_is_left_as_it_was() {
    let broken = "fn main() {\n    let = 1;\n}\n";
    let damaged = "unsafe mod  inner;\n";
    let (_dir, root) = project(&[("broken.rs", broken), ("damaged.rs", damaged)]);
    let (code, printed) = fmt(&root, &["broken.rs", "damaged.rs"]);
    assert_eq!(code, Some(2), "{printed}");
    assert!(
        printed.contains("broken.rs  2:9: expected pattern, found `=`"),
        "{printed}"
    );
    assert!(
        printed.contains("damaged.rs  formatting would change the meaning of the code at `unsafe`"),
        "{printed}"
    );
    assert_eq!(read(&root, "broken.rs"), broken);
    assert_eq!(read(&root, "damaged.rs"), damaged);
}

const IMPORTS: &str = "use a::b;\nuse a::c;\n";

#[test]
fn unstable_options_apply_when_the_project_uses_nightly() {
    let config = "imports_granularity = \"Crate\"\n";
    for (name, text, expected) in [
        ("rust-toolchain", "stable\n", IMPORTS),
        ("rust-toolchain", "nightly-2026-09-25\n", "use a::{b, c};\n"),
        (
            "rust-toolchain.toml",
            "[toolchain]\nchannel = \"nightly\"\n",
            "use a::{b, c};\n",
        ),
    ] {
        let (_dir, root) = project(&[
            ("rustfmt.toml", config),
            (name, text),
            ("src/a.rs", IMPORTS),
        ]);
        let (code, printed) = fmt(&root, &["src/a.rs"]);
        assert_eq!(code, Some(0), "{printed}");
        assert_eq!(read(&root, "src/a.rs"), expected, "{name}: {text}");
    }
}

#[test]
fn nightly_projects_can_leave_files_out() {
    let text = "fn  main( ) { }\n";
    let generated = "// @generated\nfn  main( ) { }\n";
    let (_dir, root) = project(&[
        ("rust-toolchain", "nightly\n"),
        (
            "rustfmt.toml",
            "ignore = [\"vendor\", \"/src/table.rs\"]\nformat_generated_files = false\n",
        ),
        ("vendor/lib.rs", text),
        ("src/table.rs", text),
        ("src/generated.rs", generated),
        ("src/lib.rs", text),
    ]);
    let (code, printed) = fmt(
        &root,
        &[
            "vendor/lib.rs",
            "src/table.rs",
            "src/generated.rs",
            "src/lib.rs",
        ],
    );
    assert_eq!(code, Some(0), "{printed}");
    assert_eq!(read(&root, "vendor/lib.rs"), text);
    assert_eq!(read(&root, "src/table.rs"), text);
    assert_eq!(read(&root, "src/generated.rs"), generated);
    assert_eq!(read(&root, "src/lib.rs"), "fn main() {}\n");
}

#[test]
fn a_config_that_cannot_be_used_is_named() {
    let (_dir, root) = project(&[
        ("rustfmt.toml", "max_width = \"wide\"\n"),
        ("a.rs", "fn  main( ) { }\n"),
    ]);
    let (code, printed) = fmt(&root, &["a.rs"]);
    assert_eq!(code, Some(2), "{printed}");
    assert!(
        printed.contains("rustfmt.toml") && printed.contains("max_width"),
        "{printed}"
    );
    std::fs::write(root.join("rust-toolchain"), "nightly\n").unwrap();
    std::fs::write(root.join("rustfmt.toml"), "required_version = \"1.4.0\"\n").unwrap();
    let (code, printed) = fmt(&root, &["a.rs"]);
    assert_eq!(code, Some(2), "{printed}");
    assert!(printed.contains("asks for rustfmt 1.4.0"), "{printed}");
    assert_eq!(read(&root, "a.rs"), "fn  main( ) { }\n");
}

#[cfg(unix)]
#[test]
fn files_left_out_stay_out_when_reached_through_a_link() {
    let text = "fn  main( ) { }\n";
    let (_dir, root) = project(&[
        ("real/rustfmt.toml", "ignore = [\"vendor\"]\n"),
        ("real/vendor/lib.rs", text),
    ]);
    let link = root.join("link");
    std::os::unix::fs::symlink(root.join("real"), &link).unwrap();
    let file = link.join("vendor/lib.rs");
    let (code, printed) = fmt(&root, &[file.to_str().unwrap()]);
    assert_eq!(code, Some(0), "{printed}");
    assert_eq!(read(&root, "real/vendor/lib.rs"), text);
}

#[test]
fn a_file_below_a_manifest_with_only_a_workspace_uses_the_shared_edition() {
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = []\n\n[workspace.package]\nedition = \"2024\"\n",
        ),
        ("build/tool.rs", "async fn  run() {}\n"),
    ]);
    let (code, printed) = fmt(&root, &["build/tool.rs"]);
    assert_eq!(code, Some(0), "{printed}");
    assert_eq!(read(&root, "build/tool.rs"), "async fn run() {}\n");
}

#[test]
fn the_toolchain_variable_wins_over_the_toolchain_file_and_the_cache() {
    let (_dir, root) = project(&[
        ("rustfmt.toml", "imports_granularity = \"Crate\"\n"),
        ("rust-toolchain", "nightly\n"),
        ("src/a.rs", IMPORTS),
    ]);
    let run = |toolchain: &str| {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", "--check", "src/a.rs"])
            .current_dir(&root)
            .env("RUSTUP_TOOLCHAIN", toolchain)
            .env("RASP_CACHE_DIR", root.join("cache"))
            .output()
            .unwrap();
        output.status.code()
    };
    assert_eq!(run("stable"), Some(0));
    assert_eq!(run("nightly-2026-09-25"), Some(1));
    assert_eq!(run("stable"), Some(0));
}
