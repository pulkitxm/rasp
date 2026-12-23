use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

const NAMES: [&str; 4] = ["-x", "@x", "!x", "~x"];

fn official(var: &str) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(var) {
        return Some(PathBuf::from(path));
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "{var} must point at the official tool in CI"
    );
    None
}

fn project(extension: &str, text: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    _ = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&root)
        .status()
        .unwrap();
    for name in NAMES.iter().chain(&["plain"]) {
        std::fs::write(root.join(format!("{name}.{extension}")), text).unwrap();
    }
    (dir, root)
}

fn rasp(root: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command.args(args).current_dir(root).env("NO_COLOR", "1");
    if let Some(rubocop) = std::env::var_os("RASP_PARITY_RUBOCOP") {
        _ = command.env("RASP_RUBOCOP", rubocop);
    }
    let output = command.output().unwrap();
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).replace('\\', "/"),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn each_name_has_the_findings_of_the_plain_one(extension: &str, text: &str, rule: &str) {
    let (_dir, root) = project(extension, text);
    let (code, stdout, stderr) = rasp(&root, &["lint", "--output-format", "concise", "."]);
    assert!(matches!(code, Some(0 | 1)), "{stdout}{stderr}");
    assert!(!stderr.contains("could not"), "{stdout}{stderr}");
    let of = |name: &str| -> BTreeSet<String> {
        stdout
            .lines()
            .filter_map(|line| line.strip_prefix(&format!("{name}.{extension}:")))
            .filter(|line| !line.to_lowercase().contains("filename]"))
            .map(str::to_owned)
            .collect()
    };
    let plain = of("plain");
    assert!(
        plain.iter().any(|line| line.contains(rule)),
        "{stdout}{stderr}"
    );
    for name in NAMES {
        assert_eq!(of(name), plain, "{name}: {stdout}{stderr}");
    }
}

fn each_name_is_formatted_like_the_plain_one(extension: &str, text: &str) {
    let (_dir, root) = project(extension, text);
    let (code, stdout, stderr) = rasp(&root, &["fmt", "."]);
    assert_eq!(code, Some(0), "{stdout}{stderr}");
    let read = |name: &str| std::fs::read_to_string(root.join(format!("{name}.{extension}")));
    let plain = read("plain").unwrap();
    assert_ne!(plain, text);
    for name in NAMES {
        assert_eq!(read(name).unwrap(), plain, "{name}");
    }
}

fn each_name_is_fixed_like_the_plain_one(extension: &str, text: &str) {
    let (_dir, root) = project(extension, text);
    let (code, stdout, stderr) = rasp(&root, &["lint", "--fix", "."]);
    assert!(matches!(code, Some(0 | 1)), "{stdout}{stderr}");
    assert!(!stderr.contains("could not"), "{stdout}{stderr}");
    let read = |name: &str| std::fs::read_to_string(root.join(format!("{name}.{extension}")));
    let plain = read("plain").unwrap();
    assert_ne!(plain, text, "{stdout}{stderr}");
    for name in NAMES {
        assert_eq!(read(name).unwrap(), plain, "{name}: {stdout}{stderr}");
    }
}

#[test]
fn swift_files() {
    if official("RASP_PARITY_SWIFTLINT").is_none() {
        return;
    }
    let text = "let a: Int? = nil\nlet b = a as! Int;\n";
    each_name_has_the_findings_of_the_plain_one("swift", text, "swiftlint/force_cast");
    each_name_is_fixed_like_the_plain_one("swift", text);
}

#[test]
fn kotlin_files() {
    if official("RASP_PARITY_JAVA").is_none() {
        return;
    }
    let text = "class Plain {\n  fun a(){ println(1) }\n}\n";
    each_name_has_the_findings_of_the_plain_one("kt", text, "ktlint/");
    each_name_is_formatted_like_the_plain_one("kt", text);
}

#[test]
fn java_files() {
    if official("RASP_PARITY_JAVA").is_none() {
        return;
    }
    let text = "class Plain {\n  void a(){ int X=1; }\n}\n";
    each_name_has_the_findings_of_the_plain_one("java", text, "checkstyle/");
    each_name_is_formatted_like_the_plain_one("java", text);
}

#[test]
fn php_files() {
    if official("RASP_PARITY_MAGO").is_none() {
        return;
    }
    let text = "<?php\n$a = 1;\nif ($a == 1) { eval('x'); }\n";
    each_name_has_the_findings_of_the_plain_one("php", text, "mago/");
    each_name_is_fixed_like_the_plain_one("php", "<?php\n\n$a = array(1);\n");
    let (_dir, root) = project("php", text);
    let nested = root.join("nested");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::write(nested.join("mago.toml"), "").unwrap();
    std::fs::write(nested.join("@x.php"), text).unwrap();
    let (_, stdout, stderr) = rasp(&root, &["lint", "--output-format", "concise", "nested"]);
    assert!(stdout.contains("nested/@x.php:3:"), "{stdout}{stderr}");
    assert!(!stdout.contains("/./"), "{stdout}{stderr}");
}

#[test]
fn c_files() {
    if official("RASP_PARITY_CLANG_TIDY").is_none() {
        return;
    }
    let text = "int main(void) {\n  return missing;\n}\n";
    each_name_has_the_findings_of_the_plain_one("c", text, "clang-tidy/");
}

#[test]
fn ruby_files() {
    if official("RASP_PARITY_RUBOCOP").is_none() {
        return;
    }
    let text = "# frozen_string_literal: true\n\nputs  \"a\"\n";
    each_name_has_the_findings_of_the_plain_one("rb", text, "rubocop/");
    each_name_is_formatted_like_the_plain_one("rb", text);
    each_name_is_fixed_like_the_plain_one("rb", text);
}

#[test]
fn markdown_links() {
    if official("RASP_PARITY_LYCHEE").is_none() {
        return;
    }
    each_name_has_the_findings_of_the_plain_one("md", "# A\n\n[a](nope.md)\n", "links/");
}

#[test]
fn only_the_file_named_after_two_dashes_is_fixed() {
    if official("RASP_PARITY_MAGO").is_none() {
        return;
    }
    let text = "<?php\n\n$a = array(1);\n";
    for name in ["-x.php", "@x.php", "plain.php"] {
        let (_dir, root) = project("php", text);
        let (code, stdout, stderr) = rasp(&root, &["lint", "--fix", "--", name]);
        assert!(matches!(code, Some(0 | 1)), "{stdout}{stderr}");
        for other in NAMES.iter().chain(&["plain"]) {
            let other = format!("{other}.php");
            let changed = std::fs::read_to_string(root.join(&other)).unwrap() != text;
            assert_eq!(changed, other == name, "{name} {other}: {stdout}{stderr}");
        }
        assert!(stdout.contains("1 file"), "{stdout}{stderr}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_name_that_is_not_unicode_does_not_stand_for_the_whole_project() {
    use std::os::unix::ffi::OsStrExt as _;
    if official("RASP_PARITY_MAGO").is_none() {
        return;
    }
    let text = "<?php\n\n$a = array(1);\n";
    let (_dir, root) = project("php", text);
    let name = std::ffi::OsStr::from_bytes(b"\xff.php");
    std::fs::write(root.join(name), text).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--fix"])
        .arg(name)
        .current_dir(&root)
        .output()
        .unwrap();
    let shown = String::from_utf8_lossy(&output.stderr);
    for other in NAMES.iter().chain(&["plain"]) {
        let now = std::fs::read_to_string(root.join(format!("{other}.php"))).unwrap();
        assert_eq!(now, text, "{other}: {shown}");
    }
}
