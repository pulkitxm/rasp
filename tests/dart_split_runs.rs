#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

fn fake_dart(dir: &Path) -> PathBuf {
    let path = dir.join("dart");
    let script = r#"#!/bin/sh
[ "$1" = analyze ] || exit 0
shift 2
echo "$@" >> "$RUNS"
list=$(for target; do find "$target" -name '*.dart'; done)
case "$list" in
*crashing*) echo boom >&2; exit 70 ;;
*hungry*) greedy=1 ;;
*) [ "$(echo "$list" | wc -l)" -gt 3 ] && greedy=1 ;;
esac
if [ -n "$greedy" ]; then
  exec python3 -c 'import time; held = b"x" * (600 * 1024 * 1024); time.sleep(30)'
fi
for target; do
  case "$target" in
  *analysis_options.yaml)
    if grep -qsE 'broken|\[$' "$target" "$(dirname "$target")/base.yaml"; then
      echo "ERROR|COMPILE_TIME_ERROR|PARSE_ERROR|$target|2|1|0|Expected a key."
    fi
    ;;
  esac
  for options in $(cd "$target" && find . -name analysis_options.yaml); do
    if grep -q broken "$target/$options"; then
      echo "ERROR|COMPILE_TIME_ERROR|PARSE_ERROR|$target/${options#./}|2|1|0|Expected a key."
      echo "WARNING|STATIC_WARNING|INCLUDE_FILE_NOT_FOUND|$target/${options#./}|1|1|0|Not found."
    fi
  done
done
echo "$list" | while read -r file; do
  echo "INFO|LINT|PREFER_SINGLE_QUOTES|$file|1|1|2|Use single quotes."
done
"#;
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn lint(files: &[(&str, &str)]) -> (Vec<String>, Vec<String>, String) {
    lint_only(files, &["."])
}

fn lint_only(files: &[(&str, &str)], only: &[&str]) -> (Vec<String>, Vec<String>, String) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join("rasp.toml"), "[limits]\nmemory = 100\n").unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let tools = tempfile::tempdir().unwrap();
    let runs = tools.path().join("runs");
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--no-cache", "--output-format", "json"])
        .args(only)
        .current_dir(&root)
        .env("RASP_DART", fake_dart(tools.path()))
        .env("RUNS", &runs)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let complete = report["failed"].as_array().unwrap().is_empty();
    let has_errors = report["summary"]["errors"] != 0;
    assert_eq!(output.status.success(), complete && !has_errors, "{report}");
    let texts = |list: &str, key: &str| -> Vec<String> {
        report[list]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item[key].as_str().unwrap().to_owned())
            .filter(|text| !text.contains("rasp.toml"))
            .collect()
    };
    let mut found = texts("diagnostics", "path");
    found.sort();
    found.dedup();
    let runs = std::fs::read_to_string(runs)
        .unwrap()
        .replace(&format!("{}/", root.display()), "");
    (found, texts("failed", "message"), runs)
}

#[test]
fn a_dart_run_that_needs_too_much_memory_is_split() {
    let (found, failed, runs) = lint(&[
        ("big app/pubspec.yaml", "name: demo\n"),
        ("big app/lib/a.dart", "name: demo\n"),
        ("big app/lib/src/b.dart", "name: demo\n"),
        ("big app/lib/src/c.dart", "name: demo\n"),
        ("big app/test/d.dart", "name: demo\n"),
        ("small/pubspec.yaml", "name: demo\n"),
        ("small/lib/e.dart", "name: demo\n"),
    ]);
    assert_eq!(
        found,
        [
            "big app/lib/a.dart",
            "big app/lib/src/b.dart",
            "big app/lib/src/c.dart",
            "big app/test/d.dart",
            "small/lib/e.dart"
        ],
        "{runs}"
    );
    assert!(failed.is_empty(), "{failed:?}");
    assert_eq!(
        runs,
        "big app small\nbig app/lib\nbig app/pubspec.yaml big app/test\nsmall\n"
    );
}

#[test]
fn a_dart_file_that_still_needs_too_much_memory_is_named() {
    let (found, failed, runs) = lint(&[
        ("app/pubspec.yaml", "name: demo\n"),
        ("app/lib/a.dart", "name: demo\n"),
        ("app/lib/hungry.dart", "name: demo\n"),
        ("app/lib/z.dart", "name: demo\n"),
    ]);
    assert_eq!(found, ["app/lib/a.dart", "app/lib/z.dart"], "{runs}");
    assert_eq!(
        failed,
        ["dart could not lint app/lib/hungry.dart: dart used more than 100 MiB of memory"]
    );
    assert!(runs.lines().count() <= 6, "{runs}");
}

#[test]
fn a_package_that_an_included_config_leaves_out_of_its_parent_is_still_analyzed() {
    let (found, failed, runs) = lint(&[
        ("app/pubspec.yaml", "name: app\n"),
        ("app/lib/a.dart", ""),
        ("app/analysis_options.yaml", "include: ../shared.yaml\n"),
        ("shared.yaml", "analyzer:\n  exclude:\n    - packages/**\n"),
        ("app/packages/one/pubspec.yaml", "name: one\n"),
        ("app/packages/one/b.dart", ""),
    ]);
    assert_eq!(found, ["app/lib/a.dart", "app/packages/one/b.dart"]);
    assert!(failed.is_empty(), "{failed:?}");
    assert_eq!(
        runs,
        "app/analysis_options.yaml app/lib app/packages/one app/pubspec.yaml\n"
    );
}

#[test]
fn a_config_included_by_a_nested_package_does_not_split_it_from_its_parent() {
    let (found, failed, runs) = lint(&[
        ("pubspec.yaml", "name: all\n"),
        ("a.dart", ""),
        (
            "analysis_options.yaml",
            "analyzer:\n  exclude:\n    - build/**\n",
        ),
        (
            "dev/analysis_options.yaml",
            "include: ../analysis_options.yaml\n",
        ),
        ("dev/one/pubspec.yaml", "name: one\n"),
        ("dev/one/b.dart", ""),
    ]);
    assert_eq!(found, ["a.dart", "dev/one/b.dart"]);
    assert!(failed.is_empty(), "{failed:?}");
    assert_eq!(runs.lines().count(), 1, "{runs}");
    assert!(!runs.contains("dev"), "{runs}");
}

#[test]
fn an_exclude_from_a_config_of_a_package_does_not_hide_a_nested_package() {
    for include in [
        "package:our%20lints/all.yaml",
        "../our%20lints/lib/all.yaml",
    ] {
        let include = format!("include: {include}\n");
        let (found, failed, runs) = lint(&[
            ("app/pubspec.yaml", "name: app\n"),
            ("app/lib/a.dart", ""),
            ("app/analysis_options.yaml", &include),
            (
                "app/.dart_tool/package_config.json",
                r#"{"configVersion":2,"packages":[{"name":"our%20lints","rootUri":"../../our%20lints","packageUri":"lib/"}]}"#,
            ),
            (
                "our lints/lib/all.yaml",
                "analyzer:\n  exclude:\n    - packages/**\n",
            ),
            ("app/packages/one/pubspec.yaml", "name: one\n"),
            ("app/packages/one/b.dart", ""),
        ]);
        assert_eq!(found, ["app/lib/a.dart", "app/packages/one/b.dart"]);
        assert!(failed.is_empty(), "{failed:?}");
        assert_eq!(
            runs,
            "app/analysis_options.yaml app/lib app/packages/one app/pubspec.yaml\n"
        );
    }
}

#[test]
fn dart_code_below_a_dot_folder_is_a_target_of_its_own() {
    let files = [
        ("app/pubspec.yaml", "name: app\n"),
        ("app/lib/a.dart", ""),
        ("app/.tool/b.dart", ""),
        ("app/.tool/in/pubspec.yaml", "name: inner\n"),
        ("app/.tool/in/c.dart", ""),
    ];
    let (found, failed, runs) = lint(&files);
    assert_eq!(found, ["app/lib/a.dart"]);
    assert!(failed.is_empty(), "{failed:?}");
    assert_eq!(runs, "app\n");
    let (found, failed, runs) = lint_only(&files, &[".", "app/.tool"]);
    assert_eq!(
        found,
        ["app/.tool/b.dart", "app/.tool/in/c.dart", "app/lib/a.dart"]
    );
    assert!(failed.is_empty(), "{failed:?}");
    assert_eq!(runs, "app/.tool app/lib app/pubspec.yaml\n");
}

#[test]
fn a_dot_folder_below_analyzer_plugins_is_a_target_of_its_own() {
    let files = [
        ("analysis_options.yaml", "plugins:\n  house: any\n"),
        ("app/pubspec.yaml", "name: app\n"),
        ("app/lib/a.dart", ""),
        ("app/.tool/b.dart", ""),
    ];
    let (found, failed, runs) = lint_only(&files, &[".", "app/.tool"]);
    assert_eq!(found, ["app/.tool/b.dart", "app/lib/a.dart"]);
    assert!(failed.is_empty(), "{failed:?}");
    assert_eq!(runs.lines().count(), 2, "{runs}");
    assert!(runs.lines().any(|run| run == "app/.tool"), "{runs}");
}

#[test]
fn one_file_beside_a_hungry_one_is_analyzed_alone() {
    let files = [
        ("pubspec.yaml", "name: demo\n"),
        ("lib/a.dart", ""),
        ("lib/hungry.dart", ""),
    ];
    let (found, failed, runs) = lint_only(&files, &["lib/a.dart"]);
    assert_eq!(found, ["lib/a.dart"], "{runs}");
    assert!(failed.is_empty(), "{failed:?}");
    let (found, failed, runs) = lint_only(&files, &["lib/hungry.dart"]);
    assert!(found.is_empty(), "{found:?}");
    assert_eq!(
        failed,
        ["dart could not lint lib/hungry.dart: dart used more than 100 MiB of memory"],
        "{runs}"
    );
}

#[test]
fn a_whole_project_that_needs_too_much_memory_is_named() {
    let (_, failed, _) = lint(&[
        ("analysis_options.yaml", "plugins:\n  house: any\n"),
        ("pubspec.yaml", "name: demo\n"),
        ("lib/hungry.dart", ""),
    ]);
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert!(
        failed[0].starts_with("dart could not lint the project: dart used more than 100 MiB"),
        "{failed:?}"
    );
}

#[test]
fn options_that_dart_cannot_read_are_an_error() {
    let (found, failed, _) = lint(&[
        ("app/pubspec.yaml", "name: demo\n"),
        ("app/analysis_options.yaml", "broken:\n"),
        ("app/lib/a.dart", ""),
        ("app/fixture/analysis_options.yaml", "broken:\n"),
    ]);
    assert!(failed.is_empty(), "{failed:?}");
    let expected = [
        "app/analysis_options.yaml",
        "app/fixture/analysis_options.yaml",
        "app/lib/a.dart",
    ];
    assert_eq!(found, expected);
    let files = [
        ("app/pubspec.yaml", "name: demo\n"),
        ("app/analysis_options.yaml", "broken:\n"),
        ("app/lib/a.dart", ""),
        ("app/fixture/analysis_options.yaml", "broken:\n"),
    ];
    let (found, failed, _) = lint_only(&files, &["app/lib"]);
    assert!(failed.is_empty(), "{failed:?}");
    assert_eq!(found, ["app/analysis_options.yaml", "app/lib/a.dart"]);
    let files = [
        ("app/pubspec.yaml", "name: demo\n"),
        ("app/analysis_options.yaml", "broken: [\n"),
        ("app/lib/a.dart", ""),
        ("app/.tool/b.dart", ""),
    ];
    let (found, failed, runs) = lint_only(&files, &[".", "app/.tool"]);
    assert!(failed.is_empty(), "{failed:?}");
    let expected = [
        "app/.tool/b.dart",
        "app/analysis_options.yaml",
        "app/lib/a.dart",
    ];
    assert_eq!(found, expected, "{runs}");
}

#[test]
fn a_file_that_an_included_config_leaves_out_is_not_analyzed_after_a_split() {
    let (found, failed, runs) = lint(&[
        ("pubspec.yaml", "name: demo\n"),
        ("analysis_options.yaml", "include: base.yaml\n"),
        (
            "base.yaml",
            "analyzer:\n  exclude: [lib/gen/**, \"**/*.g.dart\"]\n",
        ),
        ("bin/d.dart", ""),
        ("lib/a.dart", ""),
        ("lib/b.dart", ""),
        ("lib/c.g.dart", ""),
        ("lib/gen/x.dart", ""),
        ("lib/own/analysis_options.yaml", "linter:\n"),
        ("lib/own/e.g.dart", ""),
        ("lib/own/f.dart", ""),
    ]);
    assert!(failed.is_empty(), "{failed:?}");
    let expected = ["bin/d.dart", "lib/a.dart", "lib/b.dart", "lib/own/f.dart"];
    assert_eq!(found, expected, "{runs}");
}

#[test]
fn a_file_that_an_included_config_leaves_out_stays_out_beside_a_folder_that_runs_apart() {
    let (found, failed, runs) = lint(&[
        ("pubspec.yaml", "name: demo\n"),
        ("analysis_options.yaml", "include: base.yaml\n"),
        (
            "base.yaml",
            "analyzer:\n  exclude: [packages/**, \"lib/**.g.dart\"]\n",
        ),
        ("main.dart", ""),
        ("lib/a.g.dart", ""),
        ("lib/m/b.g.dart", ""),
        ("packages/tool.dart", ""),
        ("packages/q/pubspec.yaml", "name: q\n"),
        ("packages/q/c.g.dart", ""),
    ]);
    assert!(failed.is_empty(), "{failed:?}");
    assert_eq!(found, ["main.dart", "packages/q/c.g.dart"], "{runs}");
}

#[test]
fn a_broken_file_that_a_config_includes_is_reported_after_a_split() {
    let (found, failed, runs) = lint(&[
        ("pubspec.yaml", "name: demo\n"),
        ("analysis_options.yaml", "include: base.yaml\n"),
        ("base.yaml", "analyzer: [\n"),
        ("bin/a.dart", ""),
        ("bin/b.dart", ""),
        ("lib/c.dart", ""),
        ("lib/d.dart", ""),
    ]);
    assert!(failed.is_empty(), "{failed:?}");
    let expected = [
        "analysis_options.yaml",
        "bin/a.dart",
        "bin/b.dart",
        "lib/c.dart",
        "lib/d.dart",
    ];
    assert_eq!(found, expected, "{runs}");
}

#[test]
fn a_package_in_a_folder_that_an_included_config_leaves_out_stays_out() {
    let (found, failed, runs) = lint(&[
        ("pubspec.yaml", "name: demo\n"),
        ("analysis_options.yaml", "include: base.yaml\n"),
        ("base.yaml", "analyzer:\n  exclude: [packages]\n"),
        ("main.dart", ""),
        ("packages/q/pubspec.yaml", "name: q\n"),
        ("packages/q/lib/a.dart", ""),
    ]);
    assert!(failed.is_empty(), "{failed:?}");
    assert_eq!(found, ["main.dart"], "{runs}");
}

#[test]
fn a_package_with_options_of_its_own_is_analyzed_beside_any_other() {
    let (found, failed, runs) = lint(&[
        ("pubspec.yaml", "name: demo\n"),
        ("analysis_options.yaml", "include: base.yaml\n"),
        ("base.yaml", "analyzer:\n  exclude: [packages]\n"),
        ("main.dart", ""),
        ("packages/q/pubspec.yaml", "name: q\n"),
        ("packages/q/analysis_options.yaml", "linter:\n"),
        ("packages/q/lib/a.dart", ""),
    ]);
    assert!(failed.is_empty(), "{failed:?}");
    assert_eq!(found, ["main.dart", "packages/q/lib/a.dart"], "{runs}");
}

#[test]
fn a_file_without_a_package_is_left_out_by_a_pattern_of_single_characters() {
    for pattern in ["**/x?.dart", "**/[xy]y.dart", "[w-y][!a].dart"] {
        let options = format!("analyzer:\n  exclude: [\"{pattern}\"]\n");
        let (found, failed, runs) = lint(&[
            ("analysis_options.yaml", &options),
            ("a.dart", ""),
            ("xy.dart", ""),
        ]);
        assert_eq!(found, ["a.dart"], "{pattern}");
        assert!(failed.is_empty(), "{failed:?}");
        assert!(!runs.contains("xy.dart"), "{runs}");
    }
}

#[test]
fn a_dart_file_that_is_not_utf8_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join("bad.dart"), b"int a = 1; // \xe9\n").unwrap();
    std::fs::write(root.join("good.dart"), "int b = 1; // \u{e9}\n").unwrap();
    let options = "include: shared.yaml\n";
    std::fs::write(root.join("analysis_options.yaml"), options).unwrap();
    let shared = "analyzer:\n  exclude: [out.dart]\n";
    std::fs::write(root.join("shared.yaml"), shared).unwrap();
    std::fs::write(root.join("pubspec.yaml"), "name: demo\n").unwrap();
    std::fs::write(root.join("out.dart"), b"int c = 1; // \xe9\n").unwrap();
    let tools = tempfile::tempdir().unwrap();
    for target in ["bad.dart", "."] {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--output-format", "json", target])
            .current_dir(&root)
            .env("RASP_DART", fake_dart(tools.path()))
            .env("RUNS", tools.path().join("runs"))
            .env("RASP_CACHE_DIR", tools.path().join("cache"))
            .env_remove("RASP_NO_CACHE")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let skipped = report["skipped"].as_array().unwrap().iter();
        let bad: Vec<&str> = skipped
            .filter(|file| file["path"] != "out.dart")
            .map(|file| {
                assert_eq!(file["reason"], "not UTF-8 text", "{report}");
                file["path"].as_str().unwrap()
            })
            .collect();
        assert_eq!(bad, ["bad.dart"], "{report}");
        assert_eq!(report["failed"].as_array().unwrap().len(), 0, "{report}");
        assert_eq!(output.status.code(), Some(0), "{report}");
    }
}

#[test]
fn a_file_that_makes_dart_crash_is_named_and_the_others_keep_their_findings() {
    let (found, failed, runs) = lint(&[
        ("one/pubspec.yaml", "name: demo\n"),
        ("one/lib/a.dart", "name: demo\n"),
        ("two/pubspec.yaml", "name: demo\n"),
        ("two/lib/b.dart", "name: demo\n"),
        ("two/lib/crashing.dart", "name: demo\n"),
    ]);
    assert_eq!(found, ["one/lib/a.dart", "two/lib/b.dart"], "{runs}");
    assert_eq!(
        failed,
        ["dart could not lint two/lib/crashing.dart: dart analyze failed: boom"]
    );
    let (found, failed, _) = lint(&[("crashing.dart", "")]);
    assert!(found.is_empty(), "{found:?}");
    assert_eq!(failed, ["dart analyze failed: boom"]);
}
