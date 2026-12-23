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
    fmt_with_path(root, empty.path(), args)
}

fn fmt_with_path(root: &Path, path: &Path, args: &[&str]) -> Output {
    let home = tempfile::tempdir().unwrap();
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
        .env("PATH", path)
        .env("HOME", home.path())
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

#[test]
fn files_the_tool_would_leave_alone_need_no_toolchain() {
    let dir = project(&[]);
    let write = |name: &str, text: &[u8]| {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("rustfmt.toml", b"ignore = [\"gen\"]\n");
    write("gen/a.rs", b"fn  a( ){}\n");
    write("off/rustfmt.toml", b"disable_all_formatting = true\n");
    write("off/a.rs", b"fn  a( ){}\n");
    write(
        ".rubocop.yml",
        b"inherit_from: shared.yml\nAllCops:\n  Exclude:\n    - \"ex/**/*\"\n    - db/*schema.rb\n",
    );
    write(
        "shared.yml",
        b"AllCops:\n  Exclude:\n    - gem/**/*\n    - kept/*.rb\n",
    );
    write("app/.rubocop.yml", b"inherit_from: ../shared.yml\n");
    write("app/gem/a.rb", b"x  =  1\n");
    write("ex/deep/a.rb", b"x  =  1\n");
    write("db/schema.rb", b"x  =  1\n");
    write("bin.rs", b"\x00\x01");
    write("latin.dart", b"\xff\xfex = 1\n");
    write("README.ru", b"text\n");
    let output = fmt_without_toolchains(dir.path(), &["--check", "."]);
    let printed = printed(&output);
    assert_eq!(output.status.code(), Some(0), "{printed}");
    assert!(!printed.contains("is not installed"), "{printed}");
    assert!(printed.contains("bin.rs contains a NUL byte"), "{printed}");
    assert!(
        printed.contains("latin.dart could not be read"),
        "{printed}"
    );

    write("db/other.rb", b"x  =  1\n");
    write("off.rs", b"fn  a( ){}\n");
    write("kept/a.rb", b"x  =  1\n");
    write("config.ru", b"run  App\n");
    let output = fmt_without_toolchains(dir.path(), &["--check", "."]);
    let printed = self::printed(&output);
    assert_eq!(output.status.code(), Some(2), "{printed}");
    assert!(printed.contains("failed db/other.rb  "), "{printed}");
    assert!(printed.contains("failed off.rs  "), "{printed}");
    assert!(printed.contains("failed kept/a.rb  "), "{printed}");
    assert!(printed.contains("failed config.ru  "), "{printed}");
    assert_eq!(printed.matches("is not installed").count(), 4, "{printed}");
}

#[test]
fn a_file_given_on_stdin_needs_its_toolchain() {
    let dir = project(&[]);
    let output = fmt_without_toolchains(dir.path(), &["--stdin-filepath", "a.dart"]);
    let printed = printed(&output);
    assert_eq!(output.status.code(), Some(2), "{printed}");
    assert!(
        printed.contains("the Dart SDK is not installed; install it or set RASP_DART"),
        "{printed}"
    );
}

#[cfg(unix)]
#[test]
fn a_staged_file_that_is_gone_is_named_without_its_toolchain() {
    let dir = project(&[("a.dart", "void  main( ){}\n")]);
    let git = |args: &[&str]| {
        let status = Command::new("git")
            .args(args)
            .current_dir(dir.path())
            .status()
            .unwrap();
        assert!(status.success(), "{args:?}");
    };
    git(&["add", "a.dart"]);
    std::fs::remove_file(dir.path().join("a.dart")).unwrap();
    let bin = tempfile::tempdir().unwrap();
    let found = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|folder| folder.join("git"))
        .find(|git| git.is_file())
        .unwrap();
    std::os::unix::fs::symlink(found, bin.path().join("git")).unwrap();
    let output = fmt_with_path(dir.path(), bin.path(), &["--check", "--staged"]);
    let printed = printed(&output);
    assert!(
        printed.contains("skipped a.dart: it is staged but not on disk"),
        "{printed}"
    );
}
