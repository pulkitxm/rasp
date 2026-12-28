use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (name, text) in files {
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    dir
}

fn lint(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("lint")
        .args(args)
        .current_dir(dir)
        .env_remove("GITHUB_ACTIONS")
        .env("NO_COLOR", "1")
        .output()
        .unwrap()
}

const RENAME: &str = "const total = 1;\nexport { total as total };\n";

#[test]
fn the_report_of_a_fix_counts_the_files_it_changed() {
    let files = [
        ("a.py", "import os\n"),
        ("b.py", "import os\n\nprint(os.name)\n"),
        ("c.js", RENAME),
        ("d.js", "export const size = 1;\n"),
        ("e.js", "debugger;\n"),
    ];
    let summary = |args: &[&str]| {
        let dir = project(&files);
        let output = lint(dir.path(), &[args, &["--output-format", "json"]].concat());
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        report["summary"].clone()
    };
    let fixed = summary(&["--fix"]);
    assert_eq!(fixed["filesFixed"], 2, "{fixed}");
    assert_eq!(fixed["fixesApplied"], 2, "{fixed}");
    let one = summary(&["--fix", "b.py", "c.js"]);
    assert_eq!(one["filesFixed"], 1, "{one}");
    assert_eq!(one["fixesApplied"], 1, "{one}");
    for flag in ["--fix-suggestions", "--fix-dangerously"] {
        let suggested = summary(&[flag, "e.js"]);
        assert_eq!(suggested["filesFixed"], 1, "{flag}: {suggested}");
    }
    let only = summary(&["--fix-only"]);
    assert_eq!(only["filesFixed"], 1, "{only}");
    let read = summary(&[]);
    assert_eq!(read["filesFixed"], 0, "{read}");
    assert_eq!(read["fixesApplied"], 0, "{read}");

    let dir = project(&files);
    let output = lint(dir.path(), &["--fix"]);
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("✓ fixed 2 problems in 2 files"), "{text}");
    let output = lint(dir.path(), &["--fix"]);
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(!text.contains("fixed"), "{text}");
}

#[cfg(unix)]
#[test]
fn a_fixed_file_with_a_link_to_it_counts_once() {
    let dir = project(&[("a.py", "import os\n")]);
    std::os::unix::fs::symlink("a.py", dir.path().join("link.py")).unwrap();
    let output = lint(dir.path(), &["--output-format", "json"]);
    let before: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(before["summary"]["fixable"], 2, "for each name: {before}");
    let output = lint(dir.path(), &["--fix", "--output-format", "json"]);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["summary"]["filesFixed"], 1, "{report}");
    assert_eq!(report["summary"]["fixesApplied"], 1, "{report}");
}

#[cfg(unix)]
#[test]
fn a_link_is_read_before_its_file_is_fixed_even_when_one_thread_does_both() {
    let alone = |dir: &Path, args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(dir)
            .env_remove("GITHUB_ACTIONS")
            .env("NO_COLOR", "1")
            .env("RAYON_NUM_THREADS", "1")
            .output()
            .unwrap()
    };
    let linked = |name: &str, text: &str| {
        let dir = project(&[(name, text)]);
        let link = Path::new("link").with_extension(name.rsplit('.').next().unwrap());
        std::os::unix::fs::symlink(name, dir.path().join(link)).unwrap();
        dir
    };
    for (name, text, fixed) in [
        ("a.py", "import os\n", ""),
        ("c.js", RENAME, "const total = 1;\nexport { total };\n"),
    ] {
        let dir = linked(name, text);
        let output = alone(dir.path(), &["lint", "--fix", "--output-format", "json"]);
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["summary"]["filesFixed"], 1, "{report}");
        assert_eq!(report["summary"]["fixesApplied"], 1, "{report}");
        let now = std::fs::read_to_string(dir.path().join(name)).unwrap();
        assert_eq!(now, fixed);
    }
    let dir = linked("a.py", "x  =  1\n");
    let output = alone(dir.path(), &["fmt"]);
    let told = [output.stdout, output.stderr].concat();
    let told = String::from_utf8_lossy(&told);
    assert!(told.contains("2 files reformatted"), "{told}");
    let now = std::fs::read_to_string(dir.path().join("a.py")).unwrap();
    assert_eq!(now, "x = 1\n");
}
