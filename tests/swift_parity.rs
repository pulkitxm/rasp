use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(target_os = "linux")]
use rayon::prelude::*;

fn official() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("RASP_PARITY_SWIFTLINT") {
        return Some(PathBuf::from(path));
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "RASP_PARITY_SWIFTLINT must point at the official SwiftLint binary in CI"
    );
    None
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

fn project_with(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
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
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "rasp lint printed invalid JSON ({e}): {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    });
    value["diagnostics"]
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
        assert_eq!(rasp_findings(&root), want);
        let report = rasp_report(&root);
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
    ("excluded:\n  - Pods\n  - Sources\n  - Tests\n", &[]),
];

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
    let Some(swift_format) = official_format() else {
        return;
    };
    let (_dir, root) = project_with(&[("a.swift", "func a( {\n")]);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "."])
        .current_dir(&root)
        .env("RASP_SWIFT_FORMAT", &swift_format)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let first = stdout.lines().next().unwrap();
    assert!(first.starts_with("failed a.swift"), "{stdout}");
    assert!(first.contains(": error: "), "{stdout}");
}

fn official_format() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("RASP_PARITY_SWIFT_FORMAT") {
        return Some(PathBuf::from(path));
    }
    assert!(
        std::env::var_os("CI").is_none() || cfg!(windows),
        "RASP_PARITY_SWIFT_FORMAT must point at swift-format in CI"
    );
    None
}

#[test]
fn fmt_leaves_a_project_that_uses_swiftformat_alone() {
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
            .matches(".swiftformat configures SwiftFormat")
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
        assert_eq!(
            got.as_bytes(),
            want.stdout,
            "{rel} differs from swift-format"
        );
    }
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
    config: String,
    examples: Vec<Example>,
}

#[derive(serde::Deserialize)]
struct Example {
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

#[test]
fn fmt_matches_swift_format_on_every_example() {
    let Some(swift_format) = official_format() else {
        return;
    };
    let version = Command::new(&swift_format)
        .arg("--version")
        .output()
        .unwrap();
    if String::from_utf8_lossy(&version.stdout).trim() != SWIFT_VERSION {
        return;
    }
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
            .filter_map(|name| {
                let read = |root: &Path| std::fs::read_to_string(root.join(&name)).unwrap();
                let (got, want) = (read(&root), read(&expected));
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
    let groups: Vec<(String, Group)> = examples()
        .into_iter()
        .filter(|(rule, _)| !RULES_THAT_NEED_SOURCEKIT.contains(&rule.as_str()))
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
