use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

fn official(variable: &str) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(variable) {
        return Some(PathBuf::from(path));
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "{variable} must point at the official program in CI"
    );
    None
}

fn lint(files: &[(&str, &str)], program: (&str, &Path)) -> (Option<i32>, Value) {
    let dir = tempfile::Builder::new()
        .prefix("left out ")
        .tempdir()
        .unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--format", "json"])
        .current_dir(&root)
        .env(program.0, program.1)
        .env("RASP_CACHE_DIR", root.join(".git/cache"))
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let report = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&output.stderr)));
    (output.status.code(), report)
}

fn assert_left_out((code, report): &(Option<i32>, Value), wanted: &[(&str, &str)]) {
    assert_ne!(*code, Some(2), "{report}");
    assert_eq!(report["summary"]["complete"], true, "{report}");
    let mut skipped: Vec<(&str, &str)> = report["skipped"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| {
            assert_eq!(file["byDesign"], true, "{report}");
            (
                file["path"].as_str().unwrap(),
                file["reason"].as_str().unwrap(),
            )
        })
        .collect();
    skipped.sort_unstable();
    assert_eq!(skipped, wanted, "{report}");
    for finding in report["diagnostics"].as_array().unwrap() {
        let path = finding["path"].as_str().unwrap();
        assert!(!wanted.iter().any(|(rel, _)| *rel == path), "{report}");
    }
}

fn assert_found(report: &Value, path: &str) {
    let mut findings = report["diagnostics"].as_array().unwrap().iter();
    assert!(
        findings.any(|finding| finding["path"] == path),
        "{path}: {report}"
    );
}

#[test]
fn ruby_files_that_rubocop_excludes_are_named() {
    let Some(rubocop) = official("RASP_PARITY_RUBOCOP") else {
        return;
    };
    let ran = lint(
        &[
            (
                ".rubocop.yml",
                "AllCops:\n  NewCops: disable\n  SuggestExtensions: false\n  Exclude:\n    - 'old/**/*'\n    - !ruby/regexp /made\\/.*\\.rb$/\n",
            ),
            ("a.rb", "x  =  1\nputs x\n"),
            ("old/my b.rb", "x  =  1\nputs x\n"),
            ("made/c.rb", "x  =  1\nputs x\n"),
        ],
        ("RASP_RUBOCOP", &rubocop),
    );
    assert_left_out(
        &ran,
        &[
            ("made/c.rb", "left out by RuboCop"),
            ("old/my b.rb", "left out by RuboCop"),
        ],
    );
    assert_found(&ran.1, "a.rb");
}

#[test]
fn dart_files_that_the_analyzer_excludes_are_named() {
    let Some(dart) = official("RASP_PARITY_DART") else {
        return;
    };
    let ran = lint(
        &[
            ("pubspec.yaml", "name: app\nenvironment:\n  sdk: ^3.0.0\n"),
            (
                "analysis_options.yaml",
                "analyzer:\n  exclude:\n    - lib/made/**\n",
            ),
            ("lib/a.dart", "int a() => 'x';\n"),
            ("lib/made/b.dart", "int b() => 'x';\n"),
        ],
        ("RASP_DART", &dart),
    );
    assert_left_out(
        &ran,
        &[("lib/made/b.dart", "left out by analysis_options.yaml")],
    );
    assert_found(&ran.1, "lib/a.dart");
}

#[test]
fn swift_files_outside_the_included_folders_are_named() {
    let Some(swiftlint) = official("RASP_PARITY_SWIFTLINT") else {
        return;
    };
    let ran = lint(
        &[
            (".swiftlint.yml", "included:\n  - Sources\n"),
            ("Sources/a.swift", "let a = b as! Int\n"),
            ("Other/b.swift", "let b = a as! Int\n"),
        ],
        ("RASP_SWIFTLINT", &swiftlint),
    );
    assert_left_out(&ran, &[("Other/b.swift", "left out by .swiftlint.yml")]);
    assert_found(&ran.1, "Sources/a.swift");
}

#[test]
fn kotlin_files_that_editorconfig_turns_ktlint_off_for_are_named() {
    let Some(ktlint) = official("RASP_PARITY_KTLINT") else {
        return;
    };
    let ran = lint(
        &[
            (
                ".editorconfig",
                "root = true\n[made/**]\nktlint = disabled\n",
            ),
            ("a.kt", "import java.util.*\n\nfun a( ) = 1\n"),
            ("made/b.kt", "import java.util.*\n\nfun b( ) = 1\n"),
        ],
        ("RASP_KTLINT", &ktlint),
    );
    assert_left_out(&ran, &[("made/b.kt", "left out by .editorconfig")]);
    assert_found(&ran.1, "a.kt");
}
