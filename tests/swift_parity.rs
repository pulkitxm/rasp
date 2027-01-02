use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(target_os = "linux")]
use rayon::prelude::*;

fn official() -> Option<PathBuf> {
    reference("RASP_PARITY_SWIFTLINT", "version", SWIFTLINT_VERSION)
}

fn reference(variable: &str, version_argument: &str, version: &str) -> Option<PathBuf> {
    let Some(path) = std::env::var_os(variable) else {
        assert!(
            std::env::var_os("CI").is_none(),
            "{variable} must point at version {version} of the official tool in CI"
        );
        return None;
    };
    let path = PathBuf::from(path);
    let output = Command::new(&path)
        .arg(version_argument)
        .output()
        .unwrap_or_else(|error| panic!("{variable}={} does not run: {error}", path.display()));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        version,
        "{variable}={} is not version {version}: {}",
        path.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    Some(path)
}

const FILES: &[(&str, &str)] = &[
    (
        "Sources/App/main.swift",
        "import Foundation\nlet x : Int = 1\nfunc f(){\n  print( x )\n}\nvar list = [Int]()\nif list.count == 0 { print(\"empty\") }\n",
    ),
    (
        "Sources/App/Model.swift",
        "class model {\n    var Name: String = \"\"\n    func doThing() -> Void {\n        let y = Name as! NSString\n        _ = y\n    }\n}\n",
    ),
];

const WHITESPACE_ONLY: &[(&str, &str)] = &[
    ("Sources/App/Todo.swift", "// TODO: a\nlet value = 1\n"),
    ("Sources/App/Blank.swift", "   \n\n"),
];

const SWIFT_VERSION: &str = "6.4.4";

const SWIFTLINT_VERSION: &str = "0.65.1";

#[cfg(target_os = "linux")]
const RULES_THAT_NEED_SOURCEKIT: &[&str] = &[
    "indentation_width",
    "literal_expression_end_indentation",
    "multiline_function_chains",
    "multiline_parameters_brackets",
    "statement_position",
    "vertical_whitespace_closing_braces",
    "vertical_whitespace_opening_braces",
];

type Key = (String, u64, u64, String);

fn project() -> (tempfile::TempDir, PathBuf) {
    project_with(FILES)
}

fn folder_with_one_name() -> tempfile::TempDir {
    if cfg!(target_os = "macos") {
        tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap()
    } else {
        tempfile::tempdir().unwrap()
    }
}

fn project_with(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = folder_with_one_name();
    let root = dir.path().canonicalize().unwrap();
    _ = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&root)
        .status()
        .unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    (dir, root)
}

fn swiftlint_findings(swiftlint: &Path, root: &Path) -> BTreeSet<Key> {
    swiftlint_findings_in(swiftlint, root, FILES)
}

fn swiftlint_findings_in(swiftlint: &Path, root: &Path, files: &[(&str, &str)]) -> BTreeSet<Key> {
    let output = Command::new(swiftlint)
        .env("SWIFTLINT_SWIFT_VERSION", SWIFT_VERSION)
        .args(["lint", "--reporter", "json", "--quiet"])
        .args(files.iter().map(|(rel, _)| *rel))
        .current_dir(root)
        .output()
        .unwrap();
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "swiftlint printed no JSON ({error}), {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        )
    });
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            let file = PathBuf::from(v["file"].as_str().unwrap());
            let file = if file.is_absolute() {
                file.canonicalize().unwrap_or(file)
            } else {
                file
            };
            let rel = file
                .strip_prefix(root)
                .unwrap_or(&file)
                .to_string_lossy()
                .replace('\\', "/");
            (
                rel,
                v["line"].as_u64().unwrap_or(1),
                v["character"].as_u64().unwrap_or(1),
                format!("swiftlint/{}", v["rule_id"].as_str().unwrap()),
            )
        })
        .collect()
}

fn rasp(root: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn rasp_findings(root: &Path) -> BTreeSet<Key> {
    let output = rasp(root, &["lint", "--output-format", "json", "."]);
    assert!(
        output.status.code().is_some_and(|code| code < 2),
        "rasp lint failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    findings_of(&output)
}

fn findings_of(output: &std::process::Output) -> BTreeSet<Key> {
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "rasp lint printed invalid JSON ({e}): {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    });
    keys(&value)
}

fn keys(report: &serde_json::Value) -> BTreeSet<Key> {
    report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["path"].as_str().unwrap().to_owned(),
                d["line"].as_u64().unwrap(),
                d["column"].as_u64().unwrap(),
                d["rule"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn lint_matches_swiftlint() {
    let Some(swiftlint) = official() else {
        return;
    };
    let (_dir, root) = project();
    let want = swiftlint_findings(&swiftlint, &root);
    assert!(want.len() > 4, "the corpus triggers SwiftLint");
    assert_eq!(rasp_findings(&root), want);
}

#[test]
fn a_violation_without_a_line_keeps_every_other_finding() {
    let Some(swiftlint) = official() else {
        return;
    };
    let (_dir, root) = project_with(WHITESPACE_ONLY);
    let want = swiftlint_findings_in(&swiftlint, &root, WHITESPACE_ONLY);
    assert!(
        want.contains(&(
            "Sources/App/Blank.swift".to_owned(),
            1,
            1,
            "swiftlint/vertical_whitespace".to_owned()
        )),
        "swiftlint reports vertical_whitespace without a line: {want:?}"
    );
    assert!(
        want.iter()
            .any(|k| k.0 == "Sources/App/Todo.swift" && k.3 == "swiftlint/todo"),
        "the normal violation is there too: {want:?}"
    );
    assert_eq!(rasp_findings(&root), want);
}

fn rasp_report(root: &Path) -> serde_json::Value {
    let output = rasp(root, &["lint", "--output-format", "json", "."]);
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "rasp printed no JSON ({error}): {}",
            String::from_utf8_lossy(&output.stderr)
        )
    })
}

#[test]
fn a_file_that_crashes_swiftlint_keeps_the_other_files_findings() {
    let Some(swiftlint) = official() else {
        return;
    };
    let (_dir, root) = project();
    let want = swiftlint_findings(&swiftlint, &root);
    let nested = format!("let deep = {}{}\n", "[".repeat(20000), "]".repeat(20000));
    std::fs::write(root.join("Sources/App/Deep.swift"), nested).unwrap();
    for _ in 0..2 {
        let output = rasp(&root, &["lint", "--output-format", "json", "."]);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(keys(&report), want);
        assert_eq!(report["summary"]["complete"], false, "{report}");
        let failed = report["failed"].as_array().unwrap();
        assert_eq!(failed.len(), 1, "{report}");
        let message = failed[0]["message"].as_str().unwrap();
        assert!(
            message.starts_with("swiftlint could not lint Sources/App/Deep.swift: "),
            "{message}"
        );
        assert!(!message.contains("SourceKit"), "{message}");
    }
    let fixed = "Sources/App/main.swift";
    let before = std::fs::read_to_string(root.join(fixed)).unwrap();
    let output = rasp(&root, &["lint", "--fix", "."]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_ne!(
        std::fs::read_to_string(root.join(fixed)).unwrap(),
        before,
        "{stderr}"
    );
    assert!(stderr.contains("Deep.swift"), "{stderr}");
}

#[test]
fn a_pinned_swiftlint_version_is_named_as_the_reason() {
    if official().is_none() {
        return;
    }
    let (_dir, root) = project();
    std::fs::write(root.join(".swiftlint.yml"), "swiftlint_version: 0.1.0\n").unwrap();
    let output = rasp(&root, &["lint", "."]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("configuration specified version 0.1.0"),
        "{stderr}"
    );
}

#[test]
fn lint_respects_swiftlint_config_and_rasp_rules() {
    let Some(swiftlint) = official() else {
        return;
    };
    let (_dir, root) = project();
    std::fs::write(
        root.join(".swiftlint.yml"),
        "disabled_rules:\n  - identifier_name\nopt_in_rules:\n  - empty_count\n",
    )
    .unwrap();
    let want = swiftlint_findings(&swiftlint, &root);
    assert!(
        want.iter().all(|k| k.3 != "swiftlint/identifier_name"),
        "config applies"
    );
    assert!(
        want.iter().any(|k| k.3 == "swiftlint/empty_count"),
        "opt-in rules apply"
    );
    assert_eq!(rasp_findings(&root), want);
    std::fs::write(
        root.join("rasp.toml"),
        "[rules]\n\"swiftlint/colon\" = \"off\"\n",
    )
    .unwrap();
    let filtered: BTreeSet<Key> = want
        .into_iter()
        .filter(|k| k.3 != "swiftlint/colon")
        .collect();
    assert_eq!(rasp_findings(&root), filtered);
}

const SCOPED: &[(&str, &str)] = &[
    ("Sources/App.swift", "let value : Int = 1\n"),
    ("Sources/Generated/Api.swift", "let value : Int = 1\n"),
    ("Pods/Lib/Lib.swift", "let value : Int = 1\n"),
    ("Tests/AppTests.swift", "let value : Int = 1\n"),
];

const SCOPES: &[(&str, &[&str])] = &[
    (
        "excluded:\n  - Pods\n  - Sources/Generated\n",
        &["Sources/App.swift", "Tests/AppTests.swift"],
    ),
    (
        "included:\n  - Sources\nexcluded:\n  - \"**/Generated\"\n",
        &["Sources/App.swift"],
    ),
    ("included: Tests/*.swift\n", &["Tests/AppTests.swift"]),
    (
        "excluded: [\"*Tests.swift\", pods, Sources/x/../Generated]\n",
        &["Sources/App.swift"],
    ),
    (
        "excluded: [\"{Pods,Tests}\", \"**/Gen*\"]\n",
        &[
            "Pods/Lib/Lib.swift",
            "Sources/App.swift",
            "Tests/AppTests.swift",
        ],
    ),
    (
        "included: [\"**/Lib\", ./Tests/]\n",
        &["Pods/Lib/Lib.swift", "Tests/AppTests.swift"],
    ),
    ("excluded:\n  - Pods\n  - Sources\n  - Tests\n", &[]),
    ("included: [\"*/Lib/**\"]\n", &[]),
];

#[test]
fn lint_reads_what_other_configurations_leave_out_from_their_own_folder() {
    let cases: &[(&str, &str, &[&str])] = &[
        (
            "parent_config: config/base.yml\nexcluded: [Pods]\n",
            "excluded: [../Tests]\ndisabled_rules: [identifier_name]\n",
            &["Sources/App.swift", "Sources/Generated/Api.swift"],
        ),
        (
            "parent_config: config/base.yml\nincluded: [Tests]\n",
            "included: [../Pods]\nexcluded: [../Tests]\n",
            &["Pods/Lib/Lib.swift", "Tests/AppTests.swift"],
        ),
        (
            "child_config: config/base.yml\nincluded: [Sources, Pods]\n",
            "excluded: [../Pods, \"../**/Generated\"]\n",
            &["Sources/App.swift"],
        ),
        (
            "parent_config: config/missing.yml\nincluded: [Tests]\n",
            "",
            &["Tests/AppTests.swift"],
        ),
    ];
    for (config, base, linted) in cases {
        let (_dir, root) = project_with(SCOPED);
        std::fs::create_dir_all(root.join("config")).unwrap();
        std::fs::write(root.join("config/base.yml"), base).unwrap();
        std::fs::write(root.join(".swiftlint.yml"), config).unwrap();
        let found = rasp_findings(&root);
        let files: BTreeSet<&str> = found.iter().map(|key| key.0.as_str()).collect();
        assert_eq!(files, linted.iter().copied().collect(), "{config}{base}");
        if let Some(swiftlint) = official() {
            let want = swiftlint_findings_in(&swiftlint, &root, &[]);
            assert_eq!(found, want, "{config}{base}");
        }
    }
}

#[test]
fn a_configuration_in_a_folder_is_the_main_one_when_the_root_has_none() {
    let source = "let value : Int = 1\n";
    let (_dir, root) = project_with(&[
        ("tool.swift", source),
        (
            "ios app/.swiftlint.yml",
            "excluded: [Pods]\nwarning_threshold: 2\nbaseline: known.json\n",
        ),
        ("ios app/App.swift", source),
        ("ios app/Pods/Lib.swift", source),
        ("ios app/Core/Core.swift", source),
        ("ios app/Core/Known.swift", source),
        (
            "ios app/Core/.swiftlint.yml",
            "colon: error\nparent_config: missing.yml\n",
        ),
        (
            "ios app/known.json",
            r#"[{"text":"","violation":{"ruleIdentifier":"colon","ruleDescription":"","ruleName":"","severity":"error","reason":"Colons should be next to the identifier when specifying a type and next to the key in dictionary literals","location":{"file":"Core/Known.swift","line":1,"character":11}}}]"#,
        ),
    ]);
    let report = rasp_report(&root);
    let found: Vec<(&str, &str, &str)> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["path"].as_str().unwrap(),
                d["rule"].as_str().unwrap(),
                d["severity"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            ("ios app/App.swift", "swiftlint/colon", "warn"),
            ("ios app/Core/Core.swift", "swiftlint/colon", "error"),
            ("tool.swift", "swiftlint/colon", "warn"),
        ]
    );
}

#[test]
fn a_warning_threshold_fails_the_run() {
    let source = "let value : Int = 1\n";
    for (threshold, code) in [(2, 1), (3, 0)] {
        let (_dir, root) = project_with(&[
            (
                ".swiftlint.yml",
                &format!("warning_threshold: {threshold}\n"),
            ),
            ("a.swift", source),
            ("b.swift", source),
        ]);
        let output = rasp(&root, &["lint", "."]);
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert_eq!(output.status.code(), Some(code), "{stdout}");
        assert_eq!(
            stdout.contains("Number of warnings exceeded threshold of 2."),
            code == 1,
            "{stdout}"
        );
    }
}

#[test]
fn a_baseline_hides_only_the_findings_it_lists() {
    let Some(swiftlint) = official() else {
        return;
    };
    let (_dir, root) = project();
    let status = Command::new(&swiftlint)
        .args(["lint", "--quiet", "--write-baseline", "known.json"])
        .current_dir(&root)
        .output()
        .unwrap()
        .status;
    assert!(root.join("known.json").is_file(), "{status}");
    std::fs::write(root.join(".swiftlint.yml"), "baseline: known.json\n").unwrap();
    assert_eq!(rasp_findings(&root), BTreeSet::new());
    let path = root.join("Sources/App/main.swift");
    let moved = format!(
        "// a comment\n{}let extra : Int = 1\n",
        std::fs::read_to_string(&path).unwrap()
    );
    std::fs::write(path, moved).unwrap();
    let want = swiftlint_findings_in(&swiftlint, &root, &[]);
    assert!(!want.is_empty());
    assert_eq!(rasp_findings(&root), want);
}

#[test]
fn a_missing_baseline_is_named_and_hides_nothing() {
    let (_dir, root) = project_with(&[
        (".swiftlint.yml", "baseline: gone.json\n"),
        ("a.swift", "let value : Int = 1\n"),
    ]);
    let output = rasp(&root, &["lint", "."]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("gone.json"), "{stderr}");
    assert_eq!(rasp_findings(&root).len(), 1);
}

#[test]
fn a_variable_of_the_environment_is_filled_in() {
    let (_dir, root) = project_with(&[
        (
            ".swiftlint.yml",
            "excluded: [\"${RASP_SWIFT_FOLDER}/b.swift\"]\n",
        ),
        ("Sources/a.swift", "let value : Int = 1\n"),
        ("Sources/b.swift", "let value : Int = 1\n"),
    ]);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "."])
        .env("RASP_SWIFT_FOLDER", "Sources")
        .current_dir(&root)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("a.swift"), "{stdout}");
    assert!(!stdout.contains("b.swift"), "{stdout}");
}

#[test]
fn a_custom_rule_that_cannot_finish_leaves_the_run_incomplete() {
    let (_dir, root) = project_with(&[
        (
            ".swiftlint.yml",
            "only_rules: [custom_rules]\ncustom_rules:\n  slow:\n    regex: '(?<!x)(a|aa)+\\1b'\n",
        ),
        ("a.swift", &format!("let a = \"{} b\"\n", "a".repeat(200))),
        ("b.swift", "let b = 1\n"),
    ]);
    for (target, code) in [(".", 2), ("a.swift", 2)] {
        let output = rasp(&root, &["lint", "--output-format", "json", target]);
        assert_eq!(output.status.code(), Some(code), "{target}");
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["summary"]["complete"], false, "{report}");
        let failed = report["failed"].as_array().unwrap();
        assert_eq!(failed.len(), 1, "{report}");
        let message = failed[0]["message"].as_str().unwrap();
        assert!(message.contains("the custom rule slow"), "{message}");
    }
}

#[test]
fn fmt_keeps_the_labels_of_case_patterns() {
    let (_dir, root) = project_with(&[
        (
            "a.swift",
            "switch sheet {\ncase let .meeting(meeting, syncUp: syncUp): show(meeting, syncUp)\ncase .box(y: let y): show(y)\n}\n",
        ),
        (
            "b.swift",
            "#if compiler(>=6.3)\n  @inline(always)\n#endif\n@inlinable\nfunc f() {}\n",
        ),
    ]);
    let output = rasp(&root, &["fmt", "."]);
    assert!(output.status.success(), "{output:?}");
    let text = std::fs::read_to_string(root.join("a.swift")).unwrap();
    assert!(
        text.contains("case .meeting(let meeting, syncUp: let syncUp):"),
        "{text}"
    );
    assert!(text.contains("case .box(y: let y):"), "{text}");
    assert_eq!(rasp(&root, &["fmt", "--check", "."]).status.code(), Some(0));
}

#[test]
fn lint_leaves_out_what_the_swiftlint_config_leaves_out() {
    let Some(swiftlint) = official() else {
        return;
    };
    for (config, linted) in SCOPES {
        let (_dir, root) = project_with(SCOPED);
        std::fs::write(root.join(".swiftlint.yml"), config).unwrap();
        let want: BTreeSet<Key> = if linted.is_empty() {
            BTreeSet::new()
        } else {
            swiftlint_findings_in(&swiftlint, &root, &[])
        };
        let files: BTreeSet<&str> = want.iter().map(|key| key.0.as_str()).collect();
        assert_eq!(files, linted.iter().copied().collect(), "{config}");
        assert_eq!(rasp_findings(&root), want, "{config}");
    }
}

#[test]
fn lint_fix_does_not_write_files_the_swiftlint_config_leaves_out() {
    if official().is_none() {
        return;
    }
    for (config, linted) in SCOPES {
        let (_dir, root) = project_with(SCOPED);
        std::fs::write(root.join(".swiftlint.yml"), config).unwrap();
        drop(rasp(&root, &["lint", "--fix", "."]));
        for (rel, original) in SCOPED {
            assert_eq!(
                std::fs::read_to_string(root.join(rel)).unwrap() != *original,
                linted.contains(rel),
                "{rel} with {config}"
            );
        }
    }
}

#[test]
fn lint_fix_does_not_change_the_text_of_a_string() {
    let text = "let foo = \"\"\"\nx  \n\"\"\"\n";
    let code = "let foo = \"\"\"\n\\(bar(1 ,2))  \n\"\"\"\nlet bar = 1  \n";
    let (_dir, root) = project_with(&[("a.swift", text), ("b.swift", code)]);
    let output = rasp(&root, &["lint", "--fix", "."]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let read = |name: &str| std::fs::read_to_string(root.join(name)).unwrap();
    assert_eq!(read("a.swift"), text, "{stderr}");
    let fixed = read("b.swift");
    assert!(fixed.contains("2))  \n\"\"\"\nlet bar = 1\n"), "{fixed}");
}

#[test]
fn lint_fix_matches_swiftlint_fix() {
    let Some(swiftlint) = official() else {
        return;
    };
    let (_expected_dir, expected) = project();
    let fixed = Command::new(&swiftlint)
        .args(["--fix", "--quiet"])
        .args(FILES.iter().map(|(rel, _)| *rel))
        .current_dir(&expected)
        .output()
        .unwrap();
    assert!(
        fixed.status.success(),
        "swiftlint --fix {}: {}",
        fixed.status,
        String::from_utf8_lossy(&fixed.stderr)
    );
    let (_dir, root) = project();
    drop(rasp(&root, &["lint", "--fix", "."]));
    let mut changed = 0;
    for (rel, original) in FILES {
        let got = std::fs::read_to_string(root.join(rel)).unwrap();
        changed += usize::from(got != *original);
        assert_eq!(
            got,
            std::fs::read_to_string(expected.join(rel)).unwrap(),
            "{rel} differs from swiftlint --fix"
        );
    }
    assert!(changed > 0, "SwiftLint fixed something");
}

#[test]
fn a_syntax_error_is_the_first_reason_fmt_gives() {
    let (_dir, root) = project_with(&[("a.swift", "func a( {\n")]);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "."])
        .current_dir(&root)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let first = stdout.lines().next().unwrap();
    assert!(first.starts_with("failed a.swift"), "{stdout}");
    assert!(first.contains(": error: "), "{stdout}");
}

fn official_format() -> Option<PathBuf> {
    reference("RASP_PARITY_SWIFT_FORMAT", "--version", SWIFT_VERSION)
}

#[test]
fn fmt_names_the_files_of_a_swiftformat_project_that_it_did_not_format() {
    let untidy = "func  greet(){\n    print( 1 )\n}\n";
    let (_dir, root) = project_with(&[
        (".swiftformat", "--indent 4\n"),
        ("Sources/a.swift", untidy),
        ("Tools/.swift-format", "{ \"version\": 1 }\n"),
        ("Tools/b.swift", untidy),
    ]);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "."])
        .current_dir(&root)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
    assert_eq!(read("Sources/a.swift"), untidy, "{stderr}");
    assert_ne!(read("Tools/b.swift"), untidy, "{stderr}");
    assert_eq!(
        stderr
            .matches("Sources/a.swift belongs to SwiftFormat, which .swiftformat sets up (")
            .count(),
        1,
        "{stderr}"
    );
}

#[test]
fn fmt_matches_swift_format() {
    let Some(swift_format) = official_format() else {
        return;
    };
    let (_dir, root) = project();
    std::fs::write(
        root.join(".swift-format"),
        "{\n  \"version\": 1,\n  \"indentation\": { \"spaces\": 4 },\n  \"lineLength\": 60\n}\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "."])
        .current_dir(&root)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "rasp fmt failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    for (rel, original) in FILES {
        let want = Command::new(&swift_format)
            .args(["format", rel])
            .current_dir(&root)
            .output()
            .unwrap();
        assert!(want.status.success(), "swift-format failed on {rel}");
        let got = std::fs::read_to_string(root.join(rel)).unwrap();
        assert_ne!(got, *original, "{rel} was reformatted");
        let want = String::from_utf8(want.stdout).unwrap();
        let want = if cfg!(windows) {
            want.replace("\r\n", "\n")
        } else {
            want
        };
        assert_eq!(got, want, "{rel} differs from swift-format");
    }
}

#[test]
fn lint_fix_keeps_the_names_of_a_file_together() {
    let text = "let value: Int = 1;\n";
    let fix = |config: &str| {
        let (_dir, root) = project_with(&[
            ("Sources/a.swift", text),
            ("alone.swift", text),
            ("other/.swiftlint.yml", config),
        ]);
        std::fs::hard_link(root.join("Sources/a.swift"), root.join("other/b.swift")).unwrap();
        let output = rasp(&root, &["lint", "--fix", "."]);
        let read = |name: &str| std::fs::read_to_string(root.join(name)).unwrap();
        assert_eq!(read("alone.swift"), "let value: Int = 1\n", "{output:?}");
        std::fs::write(root.join("Sources/a.swift"), read("Sources/a.swift") + "\n").unwrap();
        assert_eq!(read("other/b.swift"), read("Sources/a.swift"), "one file");
        (output.status.code(), read("other/b.swift"))
    };
    assert_eq!(
        fix("disabled_rules: [todo]\n"),
        (Some(0), "let value: Int = 1\n\n".to_owned())
    );
    assert_eq!(
        fix("excluded: [b.swift]\n"),
        (Some(0), "let value: Int = 1\n\n".to_owned())
    );
    assert_eq!(
        fix("disabled_rules: [trailing_semicolon]\n"),
        (Some(0), "let value: Int = 1\n\n".to_owned())
    );
}

#[test]
fn fmt_keeps_the_shebang_line_of_a_script() {
    let fmt = |root: &Path, text: &str| {
        let path = root.join("run.swift");
        std::fs::write(&path, text).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", "run.swift"])
            .current_dir(root)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        std::fs::read_to_string(&path).unwrap()
    };
    let (_dir, root) = project();
    let mut wrong = Vec::new();
    for (body, want) in [
        ("\n// a\n// b\nlet x  = 1\n", "\n// a\n// b\nlet x = 1\n"),
        ("\n/* a */\nlet x  = 1\n", "\n/* a */\nlet x = 1\n"),
        ("\n\n// a\nlet x  = 1\n", "\n\n// a\nlet x = 1\n"),
        ("\n\n\n\nimport A\n", "\n\nimport A\n"),
        ("\nimport B\nimport A\n", "\nimport A\nimport B\n"),
        ("\r\n// a\r\nlet x  = 1\r\n", "\n// a\nlet x = 1\n"),
        (
            "\n\n\n// swift-format-ignore-file\nlet x  = 1\n",
            "\n\n\n// swift-format-ignore-file\nlet x  = 1\n",
        ),
        ("\n", "\n"),
        ("", "\n"),
    ] {
        let source = format!("#!/usr/bin/env swift{body}");
        let want = format!("#!/usr/bin/env swift{want}");
        let once = fmt(&root, &source);
        if once != want {
            wrong.push(format!("{source:?}\n got {once:?}\nwant {want:?}"));
        }
        let twice = fmt(&root, &once);
        if twice != once {
            wrong.push(format!("{source:?}\nthen {twice:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[derive(serde::Deserialize)]
struct Group {
    #[cfg(target_os = "linux")]
    config: String,
    examples: Vec<Example>,
}

#[derive(serde::Deserialize)]
struct Example {
    #[cfg(target_os = "linux")]
    path: String,
    source: String,
}

fn examples() -> Vec<(String, Vec<Group>)> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("crates/rasp-swift/tests/lint");
    let mut examples: Vec<_> = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            let rule = path.file_stem().unwrap().to_string_lossy().into_owned();
            let text = std::fs::read_to_string(&path).unwrap();
            (rule, serde_json::from_str(&text).unwrap())
        })
        .collect();
    examples.sort_unstable_by(|(left, _), (right, _)| left.cmp(right));
    examples
}

const EXAMPLES_THAT_SWIFT_FORMAT_BREAKS: &[&str] = &["case 1: /* multi\n", "return;\n    bar()"];

const FORMAT_CONFIGURATIONS: &[&str] = &[
    "{ \"version\": 1 }\n",
    "{ \"version\": 1, \"lineLength\": 60, \"indentation\": { \"spaces\": 4 }, \"respectsExistingLineBreaks\": false }\n",
    "{ \"version\": 1, \"lineLength\": 80, \"indentation\": { \"tabs\": 1 }, \"lineBreakBeforeEachArgument\": true, \"lineBreakBeforeControlFlowKeywords\": true }\n",
];

fn write_sources(root: &Path, configuration: &str) -> Vec<String> {
    std::fs::write(root.join(".swift-format"), configuration).unwrap();
    let mut written = Vec::new();
    for (rule, groups) in examples() {
        std::fs::create_dir_all(root.join(&rule)).unwrap();
        for (index, example) in groups.iter().flat_map(|group| &group.examples).enumerate() {
            let excluded = EXAMPLES_THAT_SWIFT_FORMAT_BREAKS
                .iter()
                .any(|text| example.source.contains(text));
            if !excluded {
                let name = format!("{rule}/{index}.swift");
                std::fs::write(root.join(&name), &example.source).unwrap();
                written.push(name);
            }
        }
    }
    written
}

fn format_until_stable(swift_format: &Path, root: &Path, names: &[String]) {
    let read = || -> Vec<Vec<u8>> {
        names
            .iter()
            .map(|name| std::fs::read(root.join(name)).unwrap())
            .collect()
    };
    let mut before = read();
    for _ in 0..10 {
        drop(
            Command::new(swift_format)
                .args(["format", "--in-place", "--recursive", "--parallel", "."])
                .current_dir(root)
                .output()
                .unwrap(),
        );
        let after = read();
        if after == before {
            return;
        }
        before = after;
    }
}

const EXAMPLES_THAT_LOSE_A_LABEL: [&str; 1] = ["multiline_call_arguments/31.swift"];
const EXAMPLE_THAT_LOSES_ITS_ACCESS_LEVEL: &str = "extension_access_modifier/14.swift";

#[test]
fn fmt_matches_swift_format_on_every_example() {
    let Some(swift_format) = official_format() else {
        return;
    };
    for configuration in FORMAT_CONFIGURATIONS {
        let (_expected_dir, expected) = project_with(&[]);
        let names = write_sources(&expected, configuration);
        assert!(names.len() > 2000, "{} examples", names.len());
        format_until_stable(&swift_format, &expected, &names);
        let (_dir, root) = project_with(&[]);
        drop(write_sources(&root, configuration));
        drop(rasp(&root, &["fmt", "."]));
        let different: Vec<String> = names
            .into_iter()
            .filter(|name| !EXAMPLES_THAT_LOSE_A_LABEL.contains(&name.as_str()))
            .filter_map(|name| {
                let read = |root: &Path| std::fs::read_to_string(root.join(&name)).unwrap();
                let (got, mut want) = (read(&root), read(&expected));
                if name == EXAMPLE_THAT_LOSES_ITS_ACCESS_LEVEL {
                    assert_eq!(want.matches("private(set)").count(), 1, "{want}");
                    assert!(!want.contains("public"), "{want}");
                    want = want.replace("private(set)", "public private(set)");
                }
                (got != want).then(|| format!("{name}\n got {got:?}\nwant {want:?}"))
            })
            .collect();
        assert!(different.is_empty(), "{}", different.join("\n"));
    }
}

#[cfg(target_os = "linux")]
#[test]
fn lint_matches_swiftlint_on_every_example() {
    let Some(swiftlint) = official() else {
        return;
    };
    let has_sourcekit = !swiftlint.ends_with("swiftlint-static");
    let groups: Vec<(String, Group)> = examples()
        .into_iter()
        .filter(|(rule, _)| has_sourcekit || !RULES_THAT_NEED_SOURCEKIT.contains(&rule.as_str()))
        .flat_map(|(rule, groups)| groups.into_iter().map(move |group| (rule.clone(), group)))
        .collect();
    let different: Vec<String> = groups
        .par_iter()
        .filter_map(|(rule, group)| compare_group(&swiftlint, rule, group))
        .collect();
    assert!(different.is_empty(), "{}", different.join("\n"));
}

#[cfg(target_os = "linux")]
fn compare_group(swiftlint: &Path, rule: &str, group: &Group) -> Option<String> {
    let files: Vec<(&str, &str)> = group
        .examples
        .iter()
        .map(|example| (example.path.as_str(), example.source.as_str()))
        .collect();
    let (_dir, root) = project_with(&files);
    std::fs::write(root.join(".swiftlint.yml"), &group.config).unwrap();
    let want = swiftlint_findings_in(swiftlint, &root, &files);
    let got = rasp_findings(&root);
    (got != want).then(|| {
        format!(
            "{rule}\nonly rasp {:?}\nonly SwiftLint {:?}",
            got.difference(&want).collect::<Vec<_>>(),
            want.difference(&got).collect::<Vec<_>>()
        )
    })
}

#[test]
fn lint_reads_nested_configurations_and_leaves_excluded_files_alone() {
    let source = "let any = 1 as! String\n";
    let (_dir, root) = project_with(&[
        (
            ".swiftlint.yml",
            "only_rules: [force_cast]\nexcluded: [Generated]\n",
        ),
        ("Sources/a.swift", source),
        (
            "Tests/.swiftlint.yml",
            "force_cast: warning\nopt_in_rules: [unused_import]\n",
        ),
        ("Tests/b.swift", source),
        ("Generated/c.swift", source),
    ]);
    let output = rasp(&root, &["lint", "--output-format", "json", "."]);
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let found: Vec<(&str, &str)> = value["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| (d["path"].as_str().unwrap(), d["severity"].as_str().unwrap()))
        .collect();
    assert_eq!(
        found,
        [("Sources/a.swift", "error"), ("Tests/b.swift", "warn")]
    );
}

#[test]
fn a_rule_that_needs_the_compiler_is_named_in_a_warning() {
    let (_dir, root) = project_with(&[
        (
            ".swiftlint.yml",
            "opt_in_rules: [unused_import, unused_declaration]\n",
        ),
        ("a.swift", "let value = 1\n"),
    ]);
    let output = rasp(&root, &["lint", "."]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    for rule in ["unused_import", "unused_declaration"] {
        assert!(
            stderr.contains(&format!(
                "the SwiftLint rule `{rule}` needs the Swift compiler"
            )),
            "{stderr}"
        );
    }
}

#[test]
fn a_file_that_does_not_parse_is_reported_and_left_alone() {
    let source = "let value = 1 +\n";
    let (_dir, root) = project_with(&[("a.swift", source)]);
    let found = rasp_findings(&root);
    let expected = (
        "a.swift".to_owned(),
        2,
        1,
        "swiftlint/syntax_error".to_owned(),
    );
    assert_eq!(found, BTreeSet::from([expected]));
    drop(rasp(&root, &["lint", "--fix", "."]));
    let output = rasp(&root, &["fmt", "."]);
    assert!(!output.status.success());
    assert_eq!(
        std::fs::read_to_string(root.join("a.swift")).unwrap(),
        source
    );
}

#[test]
fn a_contradictory_configuration_never_leads_to_a_fix() {
    let source = "let value : Int = 1\n";
    let (_dir, root) = project_with(&[
        (
            ".swiftlint.yml",
            "only_rules: [todo]\ndisabled_rules: [colon]\nexcluded: [Pods]\n",
        ),
        ("a.swift", source),
        ("Pods/b.swift", source),
    ]);
    let output = rasp(&root, &["lint", "--fix", "."]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("changes no Swift file"), "{stderr}");
    assert_eq!(output.status.code(), Some(2), "{stderr}");
    let report = format!("{}{stderr}", String::from_utf8_lossy(&output.stdout));
    assert!(
        report.contains(".swiftlint.yml") && report.contains("changed no Swift file"),
        "{report}"
    );
    for name in ["a.swift", "Pods/b.swift"] {
        assert_eq!(std::fs::read_to_string(root.join(name)).unwrap(), source);
    }
}

#[test]
fn an_empty_entry_does_not_empty_its_list() {
    let source = "let value : Int = 1\n";
    let (_dir, root) = project_with(&[
        (".swiftlint.yml", "excluded:\n  - Pods\n  -\n"),
        ("Pods/b.swift", source),
    ]);
    let output = rasp(&root, &["lint", "--fix", "."]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("`excluded` has an entry that is not a text"),
        "{stderr}"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("Pods/b.swift")).unwrap(),
        source
    );
}

#[test]
fn a_broken_custom_rule_leaves_the_run_incomplete_and_the_other_rules_running() {
    for (rule, reason) in [
        ("regex: '('", "has an invalid regex"),
        ("regex: abc\n    capture_group: 3", "has no group 3"),
        ("name: none", "has no regex"),
    ] {
        let config = format!("custom_rules:\n  broken:\n    {rule}\n");
        let (_dir, root) = project_with(&[
            (".swiftlint.yml", &config),
            ("a.swift", "let value : Int = 1\n"),
        ]);
        let report = rasp_report(&root);
        assert_eq!(report["summary"]["complete"], false, "{report}");
        let message = report["failed"][0]["message"].as_str().unwrap();
        assert!(message.contains(reason), "{message}");
        assert!(message.contains(".swiftlint.yml"), "{message}");
        assert_eq!(
            report["diagnostics"].as_array().unwrap().len(),
            1,
            "{report}"
        );
        let output = rasp(&root, &["lint", "."]);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
    }
}

#[test]
fn lint_fix_keeps_the_line_breaks_of_every_other_line() {
    let (_dir, root) = project_with(&[
        (".swiftlint.yml", "only_rules: [colon]\n"),
        ("clean.swift", "let abc = 1\r\nlet bcd = 2\n"),
        (
            "mixed.swift",
            "let abc = 1\r\nlet bcd : Int = 2\nlet cde = 3\nlet def = 4\r\n",
        ),
    ]);
    drop(rasp(&root, &["lint", "--fix", "."]));
    assert_eq!(
        std::fs::read_to_string(root.join("clean.swift")).unwrap(),
        "let abc = 1\r\nlet bcd = 2\n"
    );
    let mixed = std::fs::read_to_string(root.join("mixed.swift")).unwrap();
    assert!(mixed.starts_with("let abc = 1\r\nlet bcd: Int = 2"));
    assert!(
        mixed.ends_with("\nlet cde = 3\nlet def = 4\r\n"),
        "{mixed:?}"
    );
}

#[test]
fn code_that_nests_without_end_leaves_the_other_files_checked() {
    let (_dir, root) = project_with(&[
        (
            "calls.swift",
            &format!("let abc = x{}\n", ".b()".repeat(50_000)),
        ),
        (
            "sums.swift",
            &format!("let abc = x{}\n", " + x".repeat(50_000)),
        ),
        (
            "types.swift",
            &format!("typealias F = {}A\n", "() -> ".repeat(50_000)),
        ),
        (
            "branches.swift",
            &format!("if a {{ }}{}\n", " else if a { }".repeat(50_000)),
        ),
        ("good.swift", "let value : Int = 1\n"),
    ]);
    let report = rasp_report(&root);
    assert_eq!(report["failed"].as_array().unwrap().len(), 4, "{report}");
    assert_eq!(
        report["diagnostics"].as_array().unwrap().len(),
        1,
        "{report}"
    );
    assert_eq!(rasp(&root, &["lint", "."]).status.code(), Some(2));
    let source = std::fs::read_to_string(root.join("sums.swift")).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--stdin-filepath", "sums.swift"])
        .current_dir(&root)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(&mut child.stdin.take().unwrap(), source.as_bytes()).unwrap();
    let output = child.wait_with_output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{stderr}");
    assert!(stderr.contains("nesting level"), "{stderr}");
}

#[test]
fn a_named_file_that_the_config_leaves_out_stays_as_it_is() {
    let source = "let value : Int = 1\n";
    let config = "only_rules: [colon]\nexcluded: [Pods]\nincluded: [Sources, Pods]\n";
    let (_dir, root) = project_with(&[
        (".swiftlint.yml", config),
        ("Pods/with space.swift", source),
        ("Other/b.swift", source),
    ]);
    for name in ["Pods/with space.swift", "Other/b.swift"] {
        let output = rasp(&root, &["lint", "--fix", name]);
        assert!(output.status.success());
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("leaves out every Swift file"), "{stderr}");
        assert_eq!(std::fs::read_to_string(root.join(name)).unwrap(), source);
    }
}

#[test]
fn a_broken_configuration_in_an_excluded_folder_is_not_read() {
    let source = "let any = 1 as! String\n";
    let broken = [
        ("Carthage/A/.swiftlint.yml", "excluded: [\n"),
        (
            "Carthage/B/.swiftlint.yml",
            "only_rules: [todo]\ndisabled_rules: [colon]\n",
        ),
        (
            "Carthage/C/.swiftlint.yml",
            "custom_rules: {a: {regex: \"(\"}}\n",
        ),
        ("Carthage/A/a.swift", source),
        ("Carthage/B/b.swift", source),
        ("Carthage/C/c.swift", source),
        ("Sources/a.swift", source),
    ];
    let config = "only_rules: [force_cast]\nexcluded: [Carthage]\n";
    for place in [".swiftlint.yml", "App/.swiftlint.yml"] {
        let folder = place.trim_end_matches(".swiftlint.yml");
        let names: Vec<String> = broken
            .iter()
            .map(|(name, _)| format!("{folder}{name}"))
            .collect();
        let mut files: Vec<(&str, &str)> = vec![(place, config)];
        files.extend(
            names
                .iter()
                .zip(broken)
                .map(|(name, (_, text))| (&**name, text)),
        );
        let (_dir, root) = project_with(&files);
        let output = rasp(&root, &["lint", "."]);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stdout.contains("Sources/a.swift"), "{stdout}");
        assert!(!stdout.contains("incomplete"), "{stdout}{stderr}");
        assert!(!stderr.contains("Carthage"), "{stderr}");
    }
}

#[test]
fn a_broken_configuration_in_a_folder_only_stops_the_files_below_it() {
    let source = "let any = 1 as! String\n";
    let (_dir, root) = project_with(&[
        (".swiftlint.yml", "only_rules: [force_cast]\n"),
        ("Sources/a.swift", source),
        ("Tests/.swiftlint.yml", "excluded: [\n"),
        ("Tests/b.swift", source),
        ("Tests/Deep/.swiftlint.yml", "opt_in_rules: [todo]\n"),
        ("Tests/Deep/c.swift", source),
    ]);
    let output = rasp(&root, &["lint", "."]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stdout.contains("Sources/a.swift"), "{stdout}");
    assert!(stdout.contains("incomplete"), "{stdout}");
    assert_eq!(
        stderr
            .matches("could not lint Tests/.swiftlint.yml")
            .count(),
        1,
        "{stderr}"
    );
    assert!(!stderr.contains("Tests/Deep"), "{stderr}");
    let named = rasp(&root, &["lint", "Tests/b.swift"]);
    assert_eq!(named.status.code(), Some(2));
}

#[test]
fn lint_fix_names_a_file_that_it_could_not_fix() {
    let (_dir, root) = project_with(&[
        (".swiftlint.yml", "only_rules: [colon]\n"),
        (
            "a.swift",
            "#if compiler(>=99)\nlet a = <later syntax>\n#else\nlet a : Int = 1\n#endif\n",
        ),
        ("b.swift", "let b : Int = 1\n"),
    ]);
    let output = rasp(&root, &["lint", "--fix", "."]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(stderr.contains("a.swift"), "{stderr}");
    assert_eq!(
        std::fs::read_to_string(root.join("b.swift")).unwrap(),
        "let b: Int = 1\n"
    );
}

#[test]
fn code_for_another_compiler_is_no_syntax_error() {
    let source =
        "#if compiler(>=99)\nlet any = <later syntax>\n#else\nlet any = 1 as! Int\n#endif\n";
    let (_dir, root) = project_with(&[("a.swift", source)]);
    let found: Vec<_> = rasp_findings(&root).into_iter().collect();
    let expected = (
        "a.swift".to_owned(),
        4,
        13,
        "swiftlint/force_cast".to_owned(),
    );
    assert_eq!(found, [expected]);
    let output = rasp(&root, &["lint", "."]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("a.swift has code for another compiler version")
            && stderr.contains("unused_closure_parameter"),
        "{stderr}"
    );
    std::fs::write(root.join(".swiftlint.yml"), "only_rules: [force_cast]\n").unwrap();
    let output = rasp(&root, &["lint", "."]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stderr.contains("another compiler"), "{stderr}");
}

#[test]
fn windows_line_ends_keep_every_comment_and_string() {
    let source = "import Foundation\n\n// MARK: - Item\n\n/// Doc of item.\nstruct Item {\n  let text = \"\"\"\n    /* a */\n    \\(1)\n\n    b\n    \"\"\"\n}\n\n/// Doc of other.\nstruct Other {}\n";
    let (_dir, root) = project_with(&[("a.swift", &source.replace('\n', "\r\n"))]);
    assert!(rasp(&root, &["fmt", "."]).status.success());
    assert_eq!(
        std::fs::read_to_string(root.join("a.swift")).unwrap(),
        source
    );
    assert!(rasp(&root, &["fmt", "--check", "."]).status.success());
}

#[test]
fn a_directive_that_shares_a_line_stops_only_its_own_file() {
    let files = [
        ("a.swift", "#if compiler(>=99) #endif\n"),
        ("b.swift", "let abc = 1 as! Int\n"),
    ];
    let (_dir, root) = project_with(&files);
    let output = rasp(&root, &["lint", "."]);
    assert_eq!(output.status.code(), Some(1));
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(
        text.contains("syntax_error") && text.contains("force_cast"),
        "{text}"
    );
}

#[test]
fn fixes_keep_a_wrapped_parameter_and_an_overridden_method() {
    let source = "class A {\n  fileprivate func call(action: @escaping () -> Void) { action() }\n}\nclass B: A {\n  fileprivate override func call(action: @escaping () -> Void) { saved = action }\n}\nlet views = ForEach(names) { $name in name.uppercased() }\n";
    let files = [
        (
            ".swiftlint.yml",
            "opt_in_rules: [unused_parameter, unneeded_escaping]\n",
        ),
        ("a.swift", source),
    ];
    let (_dir, root) = project_with(&files);
    let output = rasp(&root, &["lint", "--fix", "."]);
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(
        text.contains("unneeded_escaping") && !text.contains("unused_parameter"),
        "{text}"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("a.swift")).unwrap(),
        source
    );
}

#[test]
fn an_ignored_file_keeps_every_byte() {
    let sources = [
        "// swift-format-ignore-file\r\nlet  a = 1\r\n",
        "#!/usr/bin/env swift\r\n// swift-format-ignore-file\r\nlet  a = 1\r\n",
        "#!/usr/bin/env swift\r// swift-format-ignore-file\rlet  a = 1\r",
        "#!/usr/bin/env swift\n\n// swift-format-ignore-file\r\nlet  a = 1\r\n",
        "#!/usr/bin/env swift\r\n\r\n// swift-format-ignore-file\r\nlet  a = 1\r\n",
        "#!/usr/bin/env swift\r\r// swift-format-ignore-file\rlet  a = 1\r",
        "#!/usr/bin/env swift\r\n//swift-format-ignore-file\r\nlet  a = 1\r\n",
        "#!/usr/bin/env swift\r\n  \r\n// swift-format-ignore-file\r\nlet  a = 1\r\n",
        "#!/usr/bin/env swift\n  \n// swift-format-ignore-file\nlet  a = 1\n",
        "#!/usr/bin/env swift\r\n  // swift-format-ignore-file\r\nlet  a = 1\r\n",
    ];
    for source in sources {
        let (_dir, root) = project_with(&[("a.swift", source)]);
        assert!(rasp(&root, &["fmt", "."]).status.success());
        assert_eq!(
            std::fs::read_to_string(root.join("a.swift")).unwrap(),
            source
        );
    }
    let (_dir, root) = project_with(&[("a.swift", "#!/usr/bin/env swift\rlet  a = 1\r")]);
    assert!(rasp(&root, &["fmt", "."]).status.success());
    assert_eq!(
        std::fs::read_to_string(root.join("a.swift")).unwrap(),
        "#!/usr/bin/env swift\nlet a = 1\n"
    );
}

#[test]
fn lint_accepts_what_fmt_writes_unless_the_config_names_the_rule() {
    let source = "let names = [\n  \"red\",\n  \"green\"\n]\n\nfunc paint(_ wall: String, with color: String, and another: String, until finished: Bool) -> String {\n  wall\n}\n";
    let (_dir, root) = project_with(&[("Paint.swift", source)]);
    assert!(rasp(&root, &["fmt", "."]).status.success());
    let formatted = std::fs::read_to_string(root.join("Paint.swift")).unwrap();
    assert!(formatted.contains("\"green\",\n]"), "{formatted}");
    assert!(formatted.contains("\n{\n"), "{formatted}");
    let output = rasp(&root, &["lint", "."]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert!(rasp_findings(&root).is_empty());
    drop(rasp(&root, &["lint", "--fix", "."]));
    assert_eq!(
        std::fs::read_to_string(root.join("Paint.swift")).unwrap(),
        formatted
    );
    std::fs::write(
        root.join(".swiftlint.yml"),
        "trailing_comma: {severity: error}\nopening_brace: {severity: error}\n",
    )
    .unwrap();
    let rules: BTreeSet<String> = rasp_findings(&root).into_iter().map(|key| key.3).collect();
    assert_eq!(
        rules.into_iter().collect::<Vec<_>>(),
        ["swiftlint/opening_brace", "swiftlint/trailing_comma"]
    );
}

#[cfg(target_os = "linux")]
const REPORTING_RULES: [&str; 18] = [
    "AllPublicDeclarationsHaveDocumentation",
    "AlwaysUseLowerCamelCase",
    "AmbiguousTrailingClosureOverload",
    "AvoidRetroactiveConformances",
    "BeginDocumentationCommentWithOneLineSummary",
    "DontRepeatTypeInStaticProperties",
    "IdentifiersMustBeASCII",
    "NeverForceUnwrap",
    "NeverUseForceTry",
    "NeverUseImplicitlyUnwrappedOptionals",
    "NoBlockComments",
    "NoLeadingUnderscores",
    "NoPlaygroundLiterals",
    "OnlyOneTrailingClosureArgument",
    "ReplaceForEachWithForLoop",
    "TypeNamesShouldBeCapitalized",
    "UseSynthesizedInitializer",
    "ValidateDocumentationComments",
];

type Reported = BTreeSet<(String, String, String)>;

fn rasp_lint(root: &Path) -> (Option<i32>, Reported) {
    let output = rasp(root, &["lint", "--output-format", "json", "."]);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {output:?}"));
    let text = |found: &serde_json::Value, key: &str| found[key].as_str().unwrap().to_owned();
    let found = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|found| {
            let rule = text(found, "rule");
            let rule = rule.strip_prefix("swift-format/")?;
            let place = format!(
                "{}:{}:{}",
                text(found, "path"),
                found["line"],
                found["column"]
            );
            Some((place, rule.to_owned(), text(found, "message")))
        })
        .collect();
    (output.status.code(), found)
}

#[cfg(target_os = "linux")]
fn official_lint(swift_format: &Path, root: &Path) -> Reported {
    let output = Command::new(swift_format)
        .args(["lint", "--recursive", "--parallel", "."])
        .current_dir(root)
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stderr)
        .lines()
        .filter_map(|line| {
            let (place, rest) = line.split_once(": warning: [")?;
            let (rule, message) = rest.split_once("] ")?;
            let path = Path::new(place.strip_prefix("./").unwrap_or(place));
            let place = path.strip_prefix(root).unwrap_or(path);
            let message = message
                .strip_suffix(" '")
                .map_or_else(|| message.to_owned(), |message| format!("{message}'"));
            REPORTING_RULES
                .contains(&rule)
                .then(|| (place.display().to_string(), rule.to_owned(), message))
        })
        .collect()
}

#[cfg(target_os = "linux")]
#[test]
fn every_reporting_rule_finds_what_swift_format_finds() {
    let Some(swift_format) = official_format() else {
        return;
    };
    let rules: serde_json::Map<String, serde_json::Value> = REPORTING_RULES
        .iter()
        .map(|rule| ((*rule).to_owned(), true.into()))
        .collect();
    let (_dir, root) = project_with(&[]);
    let configuration = serde_json::json!({ "version": 1, "rules": rules });
    let names = write_sources(&root, &configuration.to_string());
    std::fs::write(root.join(".swiftlint.yml"), "only_rules: [colon]\n").unwrap();
    for (rule, source) in REPORTING_SAMPLES {
        std::fs::write(root.join(format!("{rule}.swift")), source).unwrap();
    }
    assert!(names.len() > 2000, "{} examples", names.len());
    let is_ascii = |name: &str| std::fs::read(root.join(name)).unwrap().is_ascii();
    let (_, found) = rasp_lint(&root);
    let broken: BTreeSet<String> = found
        .iter()
        .filter(|(_, rule, _)| rule == "syntax_error")
        .map(|(place, _, _)| place.split(':').next().unwrap().to_owned())
        .collect();
    let comparable = |found: Reported| -> Reported {
        found
            .into_iter()
            .filter(|(place, _, _)| {
                let name = place.split(':').next().unwrap();
                let same_columns = name == "IdentifiersMustBeASCII.swift" || is_ascii(name);
                !broken.contains(name) && same_columns
            })
            .collect()
    };
    let (found, wanted) = (
        comparable(found),
        comparable(official_lint(&swift_format, &root)),
    );
    let show = |one: &Reported, other: &Reported| -> String {
        let lines: Vec<String> = one
            .difference(other)
            .take(60)
            .map(|found| format!("{found:?}"))
            .collect();
        lines.join("\n")
    };
    assert_eq!(
        found,
        wanted,
        "only here:\n{}\nonly official:\n{}\n",
        show(&found, &wanted),
        show(&wanted, &found)
    );
    let seen: BTreeSet<&str> = wanted.iter().map(|(_, rule, _)| rule.as_str()).collect();
    assert_eq!(seen, REPORTING_RULES.into_iter().collect());
}

#[cfg(target_os = "linux")]
const REPORTING_SAMPLES: [(&str, &str); 8] = [
    (
        "AmbiguousTrailingClosureOverload",
        "func paint(wall: () -> Int) {}\nfunc paint(color: (Int) -> Int) {}\nstruct A {\n  static func b(c: () -> Int) {}\n  func b(d: () -> Int) {}\n}\n",
    ),
    (
        "AvoidRetroactiveConformances",
        "extension Int: @retroactive Identifiable {}\n",
    ),
    (
        "BeginDocumentationCommentWithOneLineSummary",
        "/// Paints it\nfunc a() {}\n\n/// Paints it. And\n/// dries it. Or `c. d` not\n///\n/// More. Text\nstruct D {\n  /// **Nothing** to [see](here)\n  let e = 1\n}\n",
    ),
    (
        "DontRepeatTypeInStaticProperties",
        "extension UIColor {\n  static let redColor: UIColor\n  static var greenColor = UIColor()\n  static var pinkColor = UIColor.init()\n  static var darkColor: Int\n  static var aColor: Self { b }\n}\nextension A.URLSession { class var sharedSession: URLSession { b } }\nstruct URL { static let paintedURL: URL }\n",
    ),
    (
        "IdentifiersMustBeASCII",
        "let gr\u{f6}\u{df}e = 1\nfunc paint(w\u{e4}nde: Int) {\n  let (a, \u{f6}) = (1, 2)\n}\n",
    ),
    (
        "NoPlaygroundLiterals",
        "let a = #colorLiteral(red: 1, green: 1, blue: 1, alpha: 1)\nlet b = #fileLiteral(resourceName: \"a\")\nlet c = #imageLiteral(resourceName: \"b\")\nlet d = #imageLiteral(name: \"b\")\n",
    ),
    (
        "UseSynthesizedInitializer",
        "struct Wall {\n  let width: Int\n  var color: String = \"red\"\n  init(width: Int, color: String = \"red\") {\n    self.width = width\n    self.color = color\n  }\n}\nstruct Room {\n  private let wall: Wall\n  private init(wall: Wall) { self.wall = wall }\n}\n",
    ),
    (
        "ValidateDocumentationComments",
        "/// Paints.\n///\n/// - Parameters:\n///   - wall: A wall.\n///   - color:\n/// - Returns: The wall.\nfunc a(wall: Int, with color: Int) throws {}\n\n/// - Parameter wall: A wall.\n/// - Parameter color: A color.\n/// - Throws: An error.\nfunc b(wall: Int, color: Int) -> Int {}\n\n/// - Parameters:\n///   - wall: A wall.\nfunc c(wall: Int) rethrows -> Never {}\n\n/// - parameter house: A wall.\nfunc d(wall: Int) {}\n",
    ),
];

const REPORTED: &str = "public class wall {\n  let _width: Int! = nil\n  let Height = 1\n}\n";

#[test]
fn the_rules_of_swift_format_run_where_a_config_turns_them_on() {
    let places = |root: &Path| -> Vec<String> {
        let (_, found) = rasp_lint(root);
        found
            .into_iter()
            .map(|(place, rule, _)| format!("{place} {rule}"))
            .collect()
    };
    let only_colon = (".swiftlint.yml", "only_rules: [colon]\n");
    let (_dir, root) = project_with(&[only_colon, ("Wall.swift", REPORTED)]);
    assert_eq!(places(&root), [""; 0]);
    let set = |file: &str, text: &str| std::fs::write(root.join(file), text).unwrap();
    let by_default = [
        "Wall.swift:1:14 TypeNamesShouldBeCapitalized",
        "Wall.swift:3:7 AlwaysUseLowerCamelCase",
    ];
    set("rasp.toml", "[rules]\n\"swift-format\" = \"error\"\n");
    assert_eq!(places(&root), by_default);
    assert_eq!(rasp_lint(&root).0, Some(1));
    std::fs::remove_file(root.join("rasp.toml")).unwrap();
    set(".swift-format", "{ \"version\": 1 }\n");
    assert_eq!(places(&root), by_default);
    assert_eq!(rasp_lint(&root).0, Some(0));
    set(
        ".swift-format",
        "{ \"version\": 1, \"rules\": { \"AlwaysUseLowerCamelCase\": true, \"NoLeadingUnderscores\": true } }\n",
    );
    assert_eq!(
        places(&root),
        [
            "Wall.swift:2:7 NoLeadingUnderscores",
            "Wall.swift:3:7 AlwaysUseLowerCamelCase"
        ]
    );
    set(
        "rasp.toml",
        "[rules]\n\"swift-format\" = \"error\"\n\"swift-format/AlwaysUseLowerCamelCase\" = \"off\"\n\"swift-format/NeverUseImplicitlyUnwrappedOptionals\" = \"warning\"\n",
    );
    assert_eq!(
        places(&root),
        [
            "Wall.swift:2:15 NeverUseImplicitlyUnwrappedOptionals",
            "Wall.swift:2:7 NoLeadingUnderscores"
        ]
    );
    set("rasp.toml", "[rules]\n\"swift-format\" = \"off\"\n");
    assert_eq!(places(&root), [""; 0]);
}

#[test]
fn a_rule_of_swift_format_that_cannot_be_reported_is_an_error_in_rasp_toml() {
    for (rule, reason) in [
        (
            "NoLeadingUnderscore",
            "did you mean `swift-format/NoLeadingUnderscores`?",
        ),
        ("OrderedImports", "changes code, so `rasp fmt` applies it"),
    ] {
        let config = format!("[rules]\n\"swift-format/{rule}\" = \"off\"\n");
        let (_dir, root) = project_with(&[("rasp.toml", &config), ("a.swift", "let a = 1\n")]);
        let output = rasp(&root, &["lint", "."]);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(reason), "{stderr}");
    }
}
