use std::path::Path;
use std::process::{Command, Output};

const FILES: &[(&str, &str)] = &[
    ("a.rs", "fn  a( ){}\n"),
    ("a.dart", "void  main( ){}\n"),
    ("a.swift", "func  a( ){}\n"),
    ("a.kt", "fun  a( ){}\n"),
    ("a.rb", "x  =  1\n"),
    ("b.rs", "fn  b( ){}\n"),
    ("page.css", "a{color:red}\n"),
];

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    _ = Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .status()
        .unwrap();
    for (name, text) in files {
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    dir
}

fn fmt_without_toolchains(root: &Path, args: &[&str]) -> Output {
    let empty = tempfile::tempdir().unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    for name in [
        "RASP_RUSTFMT",
        "RASP_RUSTUP",
        "RASP_DART",
        "RASP_SWIFT_FORMAT",
        "RASP_JAVA",
        "JAVA_HOME",
        "RASP_RUBOCOP",
        "GITHUB_ACTIONS",
    ] {
        _ = command.env_remove(name);
    }
    command
        .arg("fmt")
        .args(args)
        .current_dir(root)
        .env("PATH", empty.path())
        .env("HOME", empty.path())
        .env("NO_COLOR", "1")
        .output()
        .unwrap()
}

fn printed(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[test]
fn fmt_says_which_files_it_cannot_format_without_their_toolchain() {
    let dir = project(FILES);
    let output = fmt_without_toolchains(dir.path(), &["."]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    for warning in [
        "warning: rustfmt is not installed, so Rust files were not formatted; run `rustup component add rustfmt` or set RASP_RUSTFMT\n",
        "warning: the Dart SDK is not installed, so Dart files were not formatted; install it or set RASP_DART\n",
        "warning: swift-format is not installed, so Swift files were not formatted; install a Swift toolchain or set RASP_SWIFT_FORMAT\n",
        "warning: Java is not installed, so Kotlin files were not formatted; install a JDK or set JAVA_HOME or RASP_JAVA\n",
        "warning: RuboCop is not installed, so Ruby files were not formatted; run `gem install rubocop`\n",
    ] {
        assert!(stderr.contains(warning), "{warning}{stderr}");
    }
    assert_eq!(stderr.matches("is not installed").count(), 5, "{stderr}");
    assert_eq!(output.status.code(), Some(0), "{stderr}");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("page.css")).unwrap(),
        "a {\n  color: red;\n}\n"
    );
}

#[test]
fn fmt_fails_when_it_cannot_check_a_file_and_names_it() {
    let dir = project(FILES);
    for flag in ["--check", "--diff", "--list-different"] {
        let output = fmt_without_toolchains(dir.path(), &[flag, "a.dart"]);
        let printed = printed(&output);
        assert_eq!(output.status.code(), Some(2), "{flag} {printed}");
        assert!(printed.contains("a.dart"), "{flag} {printed}");
        assert!(
            printed.contains("the Dart SDK is not installed; install it or set RASP_DART"),
            "{flag} {printed}"
        );
        assert_eq!(printed.matches("is not installed").count(), 1, "{printed}");
    }
    let output = fmt_without_toolchains(dir.path(), &["--check", "."]);
    let printed = printed(&output);
    assert_eq!(output.status.code(), Some(2), "{printed}");
    for name in ["a.rs", "b.rs", "a.dart", "a.swift", "a.kt", "a.rb"] {
        assert!(
            printed.contains(&format!("failed {name}  ")),
            "{name} {printed}"
        );
    }
    assert!(!printed.contains("failed page.css"), "{printed}");
    for (name, text) in FILES {
        assert_eq!(
            std::fs::read_to_string(dir.path().join(name)).unwrap(),
            *text
        );
    }
}

#[test]
fn files_left_out_of_fmt_need_no_toolchain() {
    let dir = project(FILES);
    std::fs::write(
        dir.path().join("rasp.toml"),
        "[files]\nexclude = [\"*.rs\", \"*.dart\", \"*.swift\", \"*.kt\", \"*.rb\"]\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("page.css"), "a {\n  color: red;\n}\n").unwrap();
    let output = fmt_without_toolchains(dir.path(), &["--check", "."]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{stderr}");
    assert!(!stderr.contains("is not installed"), "{stderr}");
}

#[test]
fn fmt_does_not_ask_for_a_toolchain_a_project_would_not_use() {
    let dir = project(&[("page.css", "a {\n  color: red;\n}\n")]);
    let output = fmt_without_toolchains(dir.path(), &["--check", "."]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stderr.contains("is not installed"), "{stderr}");
    assert_eq!(output.status.code(), Some(0), "{stderr}");

    let dir = project(&[(".swiftformat", ""), ("a.swift", "func  a( ){}\n")]);
    let output = fmt_without_toolchains(dir.path(), &["--check", "."]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stderr.contains("is not installed"), "{stderr}");
    assert!(stderr.contains(".swiftformat configures"), "{stderr}");
    assert_eq!(output.status.code(), Some(0), "{stderr}");
}
