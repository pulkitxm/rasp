use std::path::{Path, PathBuf};
use std::process::Command;

struct Run {
    code: Option<i32>,
    text: String,
}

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

fn fmt(root: &Path, args: &[&str]) -> Run {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("fmt")
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    Run {
        code: output.status.code(),
        text: String::from_utf8_lossy(&output.stdout).into_owned()
            + &String::from_utf8_lossy(&output.stderr),
    }
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap()
}

fn becomes(files: &[(&str, &str)], wanted: &[(&str, &str)]) {
    let (_dir, root) = project(files);
    let run = fmt(&root, &[]);
    assert_eq!(run.code, Some(0), "{}", run.text);
    for (rel, text) in wanted {
        assert_eq!(read(&root, rel), *text, "{rel}: {}", run.text);
    }
    let again = fmt(&root, &["--check"]);
    assert_eq!(again.code, Some(0), "{}", again.text);
}

#[test]
fn a_comment_after_a_namespace_is_not_replaced() {
    let kept = "namespace a {\nint b;\nint c;\nint d;\n} // TODO: remove this after the move\n";
    becomes(
        &[
            ("kept.cpp", kept),
            (
                "label.cpp",
                "namespace a {\nint b;\nint c;\nint d;\n} // namespace old\n",
            ),
        ],
        &[
            ("kept.cpp", kept),
            (
                "label.cpp",
                "namespace a {\nint b;\nint c;\nint d;\n} // namespace a\n",
            ),
        ],
    );
}

#[test]
fn line_ends_marks_and_letters_survive() {
    becomes(
        &[
            ("crlf.c", "int   a;\r\nint b;\r\n"),
            ("bom.c", "\u{feff}int   a;\n"),
            ("open.c", "int   a;"),
            ("empty.c", ""),
            (
                "words.c",
                "char *a   = \"\u{4e2d}\u{6587} \u{e9}\"; // \u{1f600}\n",
            ),
        ],
        &[
            ("crlf.c", "int a;\r\nint b;\r\n"),
            ("bom.c", "\u{feff}int a;\n"),
            ("open.c", "int a;"),
            ("empty.c", ""),
            (
                "words.c",
                "char *a = \"\u{4e2d}\u{6587} \u{e9}\"; // \u{1f600}\n",
            ),
        ],
    );
}

#[test]
fn every_folder_uses_its_own_style() {
    let code = "void f() {\n  a();\n  b();\n}\n";
    let four = "void f() {\n    a();\n    b();\n}\n";
    becomes(
        &[
            (".clang-format", "BasedOnStyle: LLVM\n"),
            ("a.c", code),
            (
                "with space/.clang-format",
                "BasedOnStyle: LLVM\nIndentWidth: 4\n",
            ),
            ("with space/a b.c", code),
            ("with space/off/.clang-format", "DisableFormat: true\n"),
            ("with space/off/a.c", "int   a;\n"),
            (".clang-format-ignore", "ignored.c\n"),
            ("ignored.c", "int   a;\n"),
        ],
        &[
            ("a.c", code),
            ("with space/a b.c", four),
            ("with space/off/a.c", "int   a;\n"),
            ("ignored.c", "int   a;\n"),
        ],
    );
}

#[test]
fn a_file_that_cannot_be_formatted_does_not_stop_the_others() {
    let deep = "namespace a {".repeat(200_000);
    let changed = "int a = b <<< c;\n";
    let (_dir, root) = project(&[
        ("deep.cpp", &deep),
        ("changed.cpp", changed),
        ("other.cpp", "int   a;\n"),
    ]);
    let run = fmt(&root, &[]);
    assert_eq!(run.code, Some(2), "{}", run.text);
    assert!(run.text.contains("nested this deep"), "{}", run.text);
    assert!(run.text.contains("would change the code"), "{}", run.text);
    assert_eq!(read(&root, "deep.cpp"), deep);
    assert_eq!(read(&root, "changed.cpp"), changed);
    assert_eq!(read(&root, "other.cpp"), "int a;\n");
}

#[cfg(unix)]
#[test]
fn links_and_modes_survive() {
    use std::os::unix::fs::PermissionsExt as _;
    let (_dir, root) = project(&[("a.c", "int   a;\n"), ("b.c", "int   b;\n")]);
    std::os::unix::fs::symlink("a.c", root.join("link.c")).unwrap();
    let mode = std::fs::Permissions::from_mode(0o750);
    std::fs::set_permissions(root.join("b.c"), mode).unwrap();
    let run = fmt(&root, &[]);
    assert_eq!(run.code, Some(0), "{}", run.text);
    assert_eq!(
        std::fs::read_link(root.join("link.c")).unwrap(),
        Path::new("a.c")
    );
    assert_eq!(read(&root, "a.c"), "int a;\n");
    let mode = std::fs::metadata(root.join("b.c")).unwrap().permissions();
    assert_eq!(mode.mode() & 0o777, 0o750);
}

#[test]
fn a_file_past_a_limit_fails_the_run_after_the_other_files() {
    let long = "int  a = b(c, d) + 1;\n".repeat(400_000);
    for (limits, reason) in [
        ("timeout = 1\nmemory = 0\n", "timed out after 1s"),
        ("memory = 16\n", "used more than 16 MiB of memory"),
    ] {
        let limits = format!("[limits]\n{limits}");
        let (_dir, root) = project(&[
            ("rasp.toml", &limits),
            ("long.c", &long),
            ("other.c", "int   a;\n"),
        ]);
        let failed = format!("long.c  the C formatter {reason}");
        let run = fmt(&root, &[]);
        assert_eq!(run.code, Some(2), "{}", run.text);
        assert!(run.text.contains(&failed), "{}", run.text);
        assert_eq!(read(&root, "other.c"), "int a;\n");
        assert_eq!(read(&root, "long.c"), long);
        let check = fmt(&root, &["--check"]);
        assert_eq!(check.code, Some(2), "{}", check.text);
        assert!(check.text.contains(&failed), "{}", check.text);
    }
}

#[test]
fn a_dockerfile_named_like_a_c_file_is_left_alone() {
    let image = "FROM alpine\nRUN  echo   a\n";
    let (_dir, root) = project(&[("Dockerfile.c", image), ("b.c", "int  b;\n")]);
    let run = fmt(&root, &[]);
    assert_eq!(run.code, Some(0), "{}", run.text);
    assert!(
        run.text.contains("Dockerfile.c is a Dockerfile"),
        "{}",
        run.text
    );
    assert_eq!(read(&root, "Dockerfile.c"), image);
    assert_eq!(read(&root, "b.c"), "int b;\n");
}
