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
    lint_only(".", files, program)
}

fn lint_only(
    selected: &str,
    files: &[(&str, &str)],
    program: (&str, &Path),
) -> (Option<i32>, Value) {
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
        .args(["lint", "--format", "json", selected])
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
fn swift_files_that_swiftlint_excludes_are_named() {
    let Some(swiftlint) = official("RASP_PARITY_SWIFTLINT") else {
        return;
    };
    let ran = lint(
        &[
            (
                ".swiftlint.yml",
                "excluded:\n  - ./Old/\n  - Sources/my b.swift\n",
            ),
            ("Sources/a.swift", "let a = b as! Int\n"),
            ("Sources/my b.swift", "let b = a as! Int\n"),
            ("Old/c.swift", "let c = a as! Int\n"),
            ("Older/d.swift", "let d = a as! Int\n"),
        ],
        ("RASP_SWIFTLINT", &swiftlint),
    );
    assert_left_out(
        &ran,
        &[
            ("Old/c.swift", "left out by .swiftlint.yml"),
            ("Sources/my b.swift", "left out by .swiftlint.yml"),
        ],
    );
    assert_found(&ran.1, "Sources/a.swift");
    assert_found(&ran.1, "Older/d.swift");
}

#[test]
fn protobuf_files_that_buf_leaves_out_are_named() {
    let Some(buf) = official("RASP_PARITY_BUF") else {
        return;
    };
    let text = |package: &str| {
        format!(
            "syntax = \"proto3\";\npackage {package}.v1;\nmessage foo_bar {{\n  string Name = 1;\n}}\n"
        )
    };
    let (first, third, fourth) = (text("a"), text("ex"), text("away"));
    let second = "syntax = \"proto3\";\npackage ig.v1;\nmessage foo_bar {\n";
    let v2 = "version: v2\nmodules:\n  - path: proto\n    excludes:\n      - proto/ex\nlint:\n  ignore:\n    - proto/ig\n";
    let ran = lint(
        &[
            ("buf.yaml", v2),
            ("proto/a/v1/a.proto", &first),
            ("proto/ig/v1/b.proto", second),
            ("proto/ex/v1/c.proto", &third),
            ("away/v1/d.proto", &fourth),
        ],
        ("RASP_BUF", &buf),
    );
    assert_left_out(
        &ran,
        &[
            ("away/v1/d.proto", "left out by buf.yaml"),
            ("proto/ex/v1/c.proto", "left out by buf.yaml"),
        ],
    );
    assert_found(&ran.1, "proto/ig/v1/b.proto");
    let v1 = "version: v1\nbuild:\n  excludes:\n    - ex\nlint:\n  ignore:\n    - ig/v1/b.proto\n";
    let ran = lint(
        &[
            ("proto/buf.yaml", v1),
            ("proto/a/v1/a.proto", &first),
            ("proto/ig/v1/b.proto", second),
            ("proto/ex/v1/c.proto", &third),
        ],
        ("RASP_BUF", &buf),
    );
    assert_left_out(&ran, &[("proto/ex/v1/c.proto", "left out by buf.yaml")]);
    assert_found(&ran.1, "proto/ig/v1/b.proto");
}

#[test]
fn ruby_files_that_rubocop_did_not_reach_are_not_called_left_out() {
    let Some(rubocop) = official("RASP_PARITY_RUBOCOP") else {
        return;
    };
    let (code, report) = lint(
        &[
            (
                ".rubocop.yml",
                "AllCops:\n  NewCops: disable\n  SuggestExtensions: false\n",
            ),
            ("a.rb", "x  =  1\nputs x\n"),
            ("m/.rubocop.yml", "inherit_from: missing.yml\n"),
            ("m/b.rb", "x  =  1\nputs x\n"),
            ("z/c.rb", "eval(gets)\n"),
        ],
        ("RASP_RUBOCOP", &rubocop),
    );
    assert_eq!(code, Some(2), "{report}");
    assert_eq!(report["summary"]["complete"], false, "{report}");
    assert!(report["skipped"].as_array().unwrap().is_empty(), "{report}");
    let message = report["failed"][0]["message"].as_str().unwrap();
    assert!(message.contains("could not lint 2 files"), "{report}");
    assert!(message.contains("missing.yml"), "{report}");
    assert_eq!(report["filesChecked"], 1, "{report}");
    assert_found(&report, "a.rb");
}

#[test]
fn a_config_that_its_tool_refuses_leaves_nothing_out() {
    let Some(buf) = official("RASP_PARITY_BUF") else {
        return;
    };
    let (code, report) = lint(
        &[
            ("buf.yaml", "version: v2\nmodules:\n  - path: protos\n"),
            (
                "proto/a/v1/a.proto",
                "syntax = \"proto3\";\npackage a.v1;\nmessage Foo {}\n",
            ),
        ],
        ("RASP_BUF", &buf),
    );
    assert_eq!(code, Some(2), "{report}");
    assert_eq!(report["summary"]["complete"], false, "{report}");
    assert!(report["skipped"].as_array().unwrap().is_empty(), "{report}");
}

#[test]
fn files_are_left_out_also_when_only_they_are_selected() {
    if let Some(swiftlint) = official("RASP_PARITY_SWIFTLINT") {
        let files = [
            (".swiftlint.yml", "excluded:\n  - Old\n"),
            ("Old/a.swift", "let a = b as! Int\n"),
            ("b.swift", "let b = a as! Int\n"),
        ];
        let ran = lint_only("Old", &files, ("RASP_SWIFTLINT", &swiftlint));
        assert_left_out(&ran, &[("Old/a.swift", "left out by .swiftlint.yml")]);
    }
    if let Some(buf) = official("RASP_PARITY_BUF") {
        let config = "version: v2\nmodules:\n  - path: .\n    excludes:\n      - old\n";
        let files = [
            ("buf.yaml", config),
            ("old/v1/a.proto", "syntax = \"proto3\";\npackage old.v1;\n"),
            ("new/v1/b.proto", "syntax = \"proto3\";\npackage new.v1;\n"),
        ];
        let ran = lint_only("old", &files, ("RASP_BUF", &buf));
        assert_left_out(&ran, &[("old/v1/a.proto", "left out by buf.yaml")]);
    }
}

#[test]
fn an_excluded_list_that_swiftlint_cannot_read_keeps_the_included_folders() {
    let Some(swiftlint) = official("RASP_PARITY_SWIFTLINT") else {
        return;
    };
    let ran = lint(
        &[
            (
                ".swiftlint.yml",
                "included:\n  - Sources\nexcluded:\n  - 2048\n  - Sources\n",
            ),
            ("Sources/a.swift", "let a = b as! Int\n"),
            ("Other/b.swift", "let b = a as! Int\n"),
        ],
        ("RASP_SWIFTLINT", &swiftlint),
    );
    assert_left_out(&ran, &[("Other/b.swift", "left out by .swiftlint.yml")]);
    assert_found(&ran.1, "Sources/a.swift");
}
