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
    assert_eq!(output.status.code(), Some(2), "{shown}");
    assert!(
        shown.contains("cannot read \u{fffd}.php: its name is not UTF-8"),
        "{shown}"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_named_file_that_is_not_unicode_is_never_reported_as_clean() {
    use std::os::unix::ffi::OsStrExt as _;
    let Some(shellcheck) = official("RASP_PARITY_SHELLCHECK") else {
        return;
    };
    let name = |bytes: &'static [u8]| std::ffi::OsStr::from_bytes(bytes);
    let (_dir, root) = project("txt", "a\n");
    std::fs::create_dir_all(root.join(name(b"d\xff"))).unwrap();
    std::fs::create_dir_all(root.join(name(b"p\xff"))).unwrap();
    std::fs::write(root.join(name(b"\xff.js")), "debugger;\n").unwrap();
    std::fs::write(root.join(name(b"d\xff/a.js")), "debugger;\n").unwrap();
    std::fs::write(root.join(name(b"\xff.sh")), "echo $1\n").unwrap();
    std::fs::write(root.join(name(b"p\xff/a.sh")), "echo $1\n").unwrap();
    std::fs::write(root.join(name(b"p\xff/a.py")), "import os\n").unwrap();
    for (target, code, message) in [
        (name(b"\xff.js"), 2, "\u{fffd}.js: its name is not UTF-8"),
        (name(b"\xff.sh"), 2, "\u{fffd}.sh: its name is not UTF-8"),
        (name(b"p\xff/a.sh"), 2, "could not lint p\u{fffd}/a.sh"),
        (name(b"d\xff/a.js"), 1, "debugger"),
        (name(b"d\xff"), 1, "debugger"),
        (name(b"p\xff"), 2, "F401"),
    ] {
        for actions in [false, true] {
            let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
            _ = command
                .args(["lint", "--deny-warnings"])
                .arg(target)
                .current_dir(&root)
                .env("NO_COLOR", "1")
                .env("RASP_SHELLCHECK", &shellcheck)
                .env_remove("GITHUB_ACTIONS")
                .env_remove("GITHUB_STEP_SUMMARY");
            if actions {
                _ = command.env("GITHUB_ACTIONS", "true");
            }
            let output = command.output().unwrap();
            let shown = format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            assert_eq!(output.status.code(), Some(code), "{actions}: {shown}");
            assert!(shown.contains(message), "{actions}: {shown}");
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_file_that_is_not_unicode_is_told_beside_the_findings_of_the_others() {
    use std::os::unix::ffi::OsStrExt as _;
    for lost in [&b"d/\xff.js"[..], b"d/\xff.php", b"d/\xff.sh"] {
        let (_dir, root) = tree(&[("d/a.py", UNUSED), ("d/a.js", "debugger;\n")]);
        std::fs::write(root.join(std::ffi::OsStr::from_bytes(lost)), "x\n").unwrap();
        let told = format!(
            "skipped {}: its name is not UTF-8",
            String::from_utf8_lossy(lost)
        );
        for args in [&["lint"][..], &["lint", "d"]] {
            let (_, stdout, stderr) = rasp(&root, args);
            assert!(stderr.contains(&told), "{args:?}: {stdout}{stderr}");
            assert!(stdout.contains("no-debugger"), "{args:?}: {stdout}{stderr}");
            assert!(stdout.contains("F401"), "{args:?}: {stdout}{stderr}");
        }
    }
}

fn tree(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for (name, text) in files {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    (dir, root)
}

const UNUSED: &str = "import os\n";
const WIDE: &str = "x=1\n";

#[test]
fn a_name_after_two_dashes_is_never_an_option() {
    let files = [
        ("--fix", "a\n"),
        ("--quiet", "a\n"),
        ("-a.py", UNUSED),
        ("-d/b.py", UNUSED),
        ("other.py", UNUSED),
    ];
    for (args, code, fixed, shown) in [
        (&["lint", "--", "-a.py"][..], 1, &[][..], &["-a.py"][..]),
        (&["lint", "--", "--fix", "-a.py"], 1, &[], &["-a.py"]),
        (&["lint", "--select", "F", "--", "-d"], 1, &[], &["-d/b.py"]),
        (&["lint", "--fix", "--", "-a.py"], 0, &["-a.py"], &[]),
        (
            &["lint", "--fix", "--", "--quiet", "-a.py"],
            0,
            &["-a.py"],
            &[],
        ),
        (&["lint", "--fix", "--", "-d"], 0, &["-d/b.py"], &[]),
        (
            &["lint", "--fix", "other.py", "--", "-d"],
            0,
            &["-d/b.py", "other.py"],
            &[],
        ),
        (
            &["lint", "--fix", "--", "-none.py"],
            2,
            &[],
            &["no such path"],
        ),
    ] {
        let (_dir, root) = tree(&files);
        let (exit, stdout, stderr) = rasp(&root, args);
        let output = format!("{stdout}{stderr}");
        assert_eq!(exit, Some(code), "{args:?}: {output}");
        for (name, text) in &files {
            let changed = std::fs::read_to_string(root.join(name)).unwrap() != *text;
            assert_eq!(changed, fixed.contains(name), "{args:?} {name}: {output}");
        }
        assert!(
            shown.iter().all(|text| output.contains(text)),
            "{args:?}: {output}"
        );
        assert!(!output.contains("other.py"), "{args:?}: {output}");
    }
}

#[test]
fn only_the_files_named_after_two_dashes_are_formatted() {
    let files = [
        ("-a.py", WIDE),
        ("-m.md", "```py\nx=1\n```\n"),
        ("-c.yaml", "a:   1\n"),
        ("clean.py", "x = 1\n"),
        ("other.py", WIDE),
        ("notes/f.md", "```py\nfoo = 1,\n```\n"),
    ];
    let named = ["-a.py", "-m.md", "-c.yaml"];
    for (args, code, changed) in [
        (
            &["fmt", "--", "-a.py", "-m.md", "-c.yaml"][..],
            0,
            &named[..],
        ),
        (&["fmt", "-q", "--", "-a.py", "-m.md", "-c.yaml"], 0, &named),
        (&["fmt", "--check", "--", "-a.py"], 1, &[]),
        (&["fmt", "--check", "--", "clean.py"], 0, &[]),
        (&["fmt", "-q", "--", "notes"], 0, &[]),
        (&["fmt", "--", "--check"], 2, &[]),
    ] {
        let (_dir, root) = tree(&files);
        let (exit, stdout, stderr) = rasp(&root, args);
        assert_eq!(exit, Some(code), "{args:?}: {stdout}{stderr}");
        for (name, text) in &files {
            let now = std::fs::read_to_string(root.join(name)).unwrap();
            assert_eq!(
                now != *text,
                changed.contains(name),
                "{args:?} {name}: {stdout}{stderr}"
            );
        }
    }
}

#[test]
fn a_name_that_does_not_exist_does_not_stand_for_the_whole_project() {
    if official("RASP_PARITY_MAGO").is_none() {
        return;
    }
    let files = [("a.php", "<?php\n\n$a = array(1);\n"), ("b.py", UNUSED)];
    for args in [
        &["lint", "--fix", "none.js"][..],
        &["lint", "--fix", "--", "-none.js"],
        &["lint", "--fix", "none.php"],
        &[
            "lint",
            "--fix",
            "--no-error-on-unmatched-pattern",
            "none.js",
        ],
    ] {
        let (_dir, root) = tree(&files);
        let (exit, stdout, stderr) = rasp(&root, args);
        let forgiven = args.contains(&"--no-error-on-unmatched-pattern");
        assert_eq!(exit == Some(0), forgiven, "{args:?}: {stdout}{stderr}");
        for (name, text) in &files {
            let now = std::fs::read_to_string(root.join(name)).unwrap();
            assert_eq!(now, *text, "{args:?}: {stdout}{stderr}");
        }
    }
}

#[cfg(unix)]
#[test]
fn a_link_to_nothing_does_not_stand_for_the_whole_project() {
    if official("RASP_PARITY_MAGO").is_none() {
        return;
    }
    let text = "<?php\n\n$a = array(1);\n";
    let (_dir, root) = tree(&[("a.php", text)]);
    std::os::unix::fs::symlink("nowhere", root.join("link.php")).unwrap();
    let (exit, stdout, stderr) = rasp(&root, &["lint", "--fix", "link.php"]);
    assert_eq!(exit, Some(2), "{stdout}{stderr}");
    let now = std::fs::read_to_string(root.join("a.php")).unwrap();
    assert_eq!(now, text, "{stdout}{stderr}");
}

#[cfg(target_os = "linux")]
#[test]
fn an_environment_variable_that_is_not_unicode_does_not_stop_lint() {
    use std::os::unix::ffi::OsStrExt as _;
    let Some(shellcheck) = official("RASP_PARITY_SHELLCHECK") else {
        return;
    };
    let (_dir, root) = tree(&[("a.sh", "echo $1\n")]);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "concise"])
        .env("RASP_SHELLCHECK", shellcheck)
        .env("SOME_NAME", std::ffi::OsStr::from_bytes(b"\xff"))
        .current_dir(&root)
        .output()
        .unwrap();
    let shown = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(shown.contains("a.sh:1:6: "), "{shown}");
}

#[test]
fn names_after_two_dashes_stay_names_when_the_report_is_json() {
    let (_dir, root) = tree(&[("a.py", UNUSED), ("a.js", "debugger;\n")]);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "-q", "--", "a.py", "a.js"])
        .current_dir(&root)
        .env("RASP_LINT_JSON", "1")
        .output()
        .unwrap();
    let shown = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(shown.contains("F401"), "{shown}");
    assert!(shown.contains("no-debugger"), "{shown}");
}
