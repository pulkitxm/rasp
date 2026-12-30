use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let git = Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .status()
        .unwrap();
    assert!(git.success());
    for (path, text) in files {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn fix(root: &Path, args: &[&str], env: &[(&str, &Path)]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(["lint", "--fix"])
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env("RASP_TOOLS_DIR", root.join(".git/tools"))
        .env("RASP_CACHE_DIR", root.join(".git/cache"))
        .env_remove("RASP_DART")
        .env_remove("RASP_LINT_JSON")
        .env_remove("GITHUB_ACTIONS");
    for (key, value) in env {
        _ = command.env(key, value);
    }
    command.output().unwrap()
}

fn fixed(root: &Path, env: &[(&str, &Path)]) -> u64 {
    let output = fix(root, &["--output-format", "json"], env);
    let report: Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {}", String::from_utf8_lossy(&output.stderr)));
    assert_eq!(report["failed"], serde_json::json!([]), "{report}");
    report["summary"]["fixesApplied"].as_u64().unwrap()
}

const LABELS: &str =
    "import { a as a, b as b } from \"x\";\nexport { a, b };\nfoo: while (a) {\n  b();\n}\n";

#[test]
fn a_fix_counts_the_problems_of_every_language() {
    let cases = [
        ("app.py", "import os\nimport sys\n", 2),
        ("web.js", LABELS, 3),
        ("Main.swift", "let abc = 1;\nlet def = 2;\n", 2),
        ("query.sql", "SELECT a  FROM b;\n", 1),
    ];
    for (path, text, problems) in cases {
        let dir = project(&[(path, text)]);
        assert_eq!(fixed(dir.path(), &[]), problems, "{path}");
        assert_eq!(fixed(dir.path(), &[]), 0, "{path} once more");
    }
}

#[test]
fn a_fix_of_many_languages_is_told_in_every_report() {
    let files = [
        ("app.py", "import os\nimport sys\n"),
        ("web.js", LABELS),
        ("Main.swift", "let abc = 1;\n"),
    ];
    let told = "fixed 6 problems in 3 files";
    let dir = project(&files);
    let output = fix(dir.path(), &[], &[]);
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains(told), "{text}");
    let dir = project(&files);
    assert_eq!(fixed(dir.path(), &[]), 6);
    let dir = project(&files);
    let output = fix(dir.path(), &["-f", "json", "-o", ".git/report.json"], &[]);
    let text = String::from_utf8_lossy(&output.stdout);
    let report = std::fs::read(dir.path().join(".git/report.json")).unwrap();
    let report: Value = serde_json::from_slice(&report).unwrap();
    assert_eq!(report["summary"]["fixesApplied"], 6, "{report}");
    assert!(text.contains("6 problems"), "{text}");
}

const LOCALS: &str =
    "terraform {\n  required_version = \">= 1.2\"\n}\nlocals {\n  one = local.two\n  two = 1\n}\n";
const PHP: &str = "<?php\n\ndeclare(strict_types=1);\n\n$list = array(1, 2);;\n";

#[test]
fn a_file_with_two_names_has_the_same_count_in_every_run() {
    for (path, twin, text, problems) in [
        ("a.py", "b.py", "import os\nimport sys\n", 2),
        ("a.js", "b.js", LABELS, 3),
        ("a.swift", "b.swift", "let abc = 1;\n", 1),
        ("a.sql", "b.sql", "SELECT a  FROM b;\n", 1),
        ("A.kt", "B.kt", "val a=1\nval b=2\n", 2),
        ("a.php", "b.php", PHP, 2),
        ("a.rb", "b.rb", "x  =  1\nputs  x\n", 3),
        ("one/main.tf", "two/main.tf", LOCALS, 2),
    ] {
        let config = (".rubocop.yml", "AllCops:\n  NewCops: disable\n");
        let dir = project(&[config, (path, text)]);
        std::fs::create_dir_all(dir.path().join(twin).parent().unwrap()).unwrap();
        std::fs::hard_link(dir.path().join(path), dir.path().join(twin)).unwrap();
        assert_eq!(fixed(dir.path(), &[]), problems, "{path}");
        assert_ne!(
            std::fs::read_to_string(dir.path().join(twin)).unwrap(),
            text
        );
        let dir = project(&[config, (path, text), (twin, text)]);
        assert_eq!(fixed(dir.path(), &[]), 2 * problems, "{path} and {twin}");
    }
}

#[test]
fn a_dart_file_with_two_names_counts_once_without_the_sdk() {
    let text = "const name = \"a\";\nconst other = \"b\";\n";
    for (is_linked, problems) in [(true, 2), (false, 4)] {
        let dir = project(&[
            ("pubspec.yaml", PUBSPEC),
            ("analysis_options.yaml", DART_RULES),
            ("lib/a.dart", text),
        ]);
        let twin = dir.path().join("lib/b.dart");
        if is_linked {
            std::fs::hard_link(dir.path().join("lib/a.dart"), &twin).unwrap();
        } else {
            std::fs::write(&twin, text).unwrap();
        }
        let none = dir.path().join("none");
        let env = [("PATH", none.as_path())];
        let output = fix(dir.path(), &["--output-format", "json"], &env);
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_ne!(std::fs::read_to_string(&twin).unwrap(), text);
        assert_eq!(report["summary"]["fixesApplied"], problems, "{report}");
    }
}

#[test]
fn a_fix_that_was_not_written_is_not_counted() {
    let text = "import os\nimport sys\n";
    let dir = project(&[
        ("a.py", text),
        ("sub/ruff.toml", "lint.ignore = [\"F401\"]\n"),
    ]);
    std::fs::hard_link(dir.path().join("a.py"), dir.path().join("sub/a.py")).unwrap();
    let output = fix(dir.path(), &["--output-format", "json"], &[]);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let left = std::fs::read_to_string(dir.path().join("a.py")).unwrap();
    assert_eq!(left, text, "{report}");
    assert_eq!(report["summary"]["fixesApplied"], 0, "{report}");
}

#[test]
fn a_diff_of_ruff_counts_no_fix() {
    let dir = project(&[("app.py", "import os\n"), ("web.js", "debugger;\n")]);
    let output = fix(dir.path(), &["--output-format", "json", "--diff"], &[]);
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(!text.contains("\"fixesApplied\": 1"), "{text}");
    let left = std::fs::read_to_string(dir.path().join("app.py")).unwrap();
    assert_eq!(left, "import os\n");
}

#[cfg(unix)]
fn stub(root: &Path, name: &str, script: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt as _;

    let path = root.join(".git").join(name);
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[cfg(unix)]
const SHELLCHECK: &str = r#"#!/bin/sh
case "$*" in *--version*) echo "version: 0.11.0"; exit 0 ;; esac
for file; do :; done
if grep -q '`' "$file"; then
cat << END
{"comments":[{"file":"$file","line":2,"endLine":2,"column":7,"endColumn":13,"level":"style","code":2006,"message":"Use \$(...) notation instead of legacy backticks.","fix":{"replacements":[{"line":2,"endLine":2,"precedence":7,"insertionPoint":"afterEnd","column":7,"replacement":"\$(","endColumn":8},{"line":2,"endLine":2,"precedence":7,"insertionPoint":"beforeStart","column":12,"replacement":")","endColumn":13}]}}]}
END
exit 1
fi
echo '{"comments":[]}'
"#;

#[cfg(unix)]
#[test]
fn a_fix_of_shellcheck_with_two_edits_is_one_problem() {
    let dir = project(&[("a.sh", "#!/bin/sh\necho \"`date`\"\n")]);
    let text = "#!/bin/sh\necho  `date`\n";
    std::fs::write(dir.path().join("a.sh"), text).unwrap();
    let shellcheck = stub(dir.path(), "shellcheck", SHELLCHECK);
    let count = fixed(dir.path(), &[("RASP_SHELLCHECK", &shellcheck)]);
    let after = std::fs::read_to_string(dir.path().join("a.sh")).unwrap();
    assert_eq!(after, "#!/bin/sh\necho  $(date)\n");
    assert_eq!(count, 1);
    std::fs::write(dir.path().join("a.sh"), text).unwrap();
    std::fs::hard_link(dir.path().join("a.sh"), dir.path().join("b.sh")).unwrap();
    assert_eq!(
        fixed(dir.path(), &[("RASP_SHELLCHECK", &shellcheck)]),
        1,
        "two names"
    );
}

#[test]
fn a_fix_of_ktlint_counts_what_it_corrected() {
    let wrong = "val a=1\nval b=2\n\nfun Left() = 3\n";
    let dir = project(&[("A.kt", wrong), ("B.kt", "val c = 1\n")]);
    let count = fixed(dir.path(), &[]);
    let after = std::fs::read_to_string(dir.path().join("A.kt")).unwrap();
    assert_eq!(after, wrong.replace('=', " = ").replace("  =  ", " = "));
    assert_eq!(count, 2);
}

fn official(env: &str) -> Option<std::path::PathBuf> {
    let found = std::env::var_os(env).map(std::path::PathBuf::from);
    assert!(
        found.is_some() || std::env::var_os("CI").is_none(),
        "{env} must point at the official tool in CI"
    );
    found
}

const PUBSPEC: &str = "name: demo\nenvironment:\n  sdk: ^3.10.0\n";
const DART_RULES: &str = "linter:\n  rules:\n    - prefer_single_quotes\n";

#[test]
fn a_fix_of_an_official_tool_counts_problems() {
    let php = "<?php\n\ndeclare(strict_types=1);\n\n$list = array(1, 2);\n$text = \"${name} $list[key]\";;\n";
    let kotlin = "package a\n\nfun  main( ) {\n    println( 1 )\n}\n";
    let cases = [
        (
            "RASP_PARITY_SHELLCHECK",
            "RASP_SHELLCHECK",
            &[("a.sh", "#!/bin/sh\necho \"`date` `id`\"\n")][..],
            2,
        ),
        ("RASP_PARITY_MAGO", "RASP_MAGO", &[("a.php", php)], 3),
        (
            "RASP_PARITY_KTLINT",
            "RASP_KTLINT",
            &[("Main.kt", kotlin)],
            7,
        ),
        (
            "RASP_PARITY_RUBOCOP",
            "RASP_RUBOCOP",
            &[
                (".rubocop.yml", "AllCops:\n  NewCops: disable\n"),
                ("a.rb", "x  =  1\nputs  x\n"),
            ],
            3,
        ),
        (
            "RASP_PARITY_DART",
            "RASP_DART",
            &[
                ("pubspec.yaml", PUBSPEC),
                ("analysis_options.yaml", DART_RULES),
                ("lib/a.dart", "const name = \"a\";\nconst other = \"b\";\n"),
                ("lib/b.dart", "const third = \"c\";\n"),
            ],
            3,
        ),
    ];
    for (official_env, env, files, problems) in cases {
        let Some(tool) = official(official_env) else {
            continue;
        };
        let dir = project(files);
        assert_eq!(fixed(dir.path(), &[(env, &tool)]), problems, "{env}");
        assert_eq!(fixed(dir.path(), &[(env, &tool)]), 0, "{env} once more");
    }
}

#[test]
fn a_fix_of_clippy_counts_its_suggestions() {
    let manifest = "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    let library = "pub fn first(all: &[u8]) -> bool {\n    return all.is_empty();\n}\n\npub fn second(all: &[u8]) -> bool {\n    return all.len() == 0;\n}\n";
    let dir = project(&[("Cargo.toml", manifest), ("src/lib.rs", library)]);
    let target = dir.path().join(".git/target");
    let count = fixed(dir.path(), &[("CARGO_TARGET_DIR", &target)]);
    let after = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    assert!(!after.contains("return"), "{after}");
    assert_eq!(count, 3, "{after}");
}

#[test]
fn a_repair_that_changes_nothing_is_not_counted_and_its_finding_stays() {
    let source = "export function a() {\n  let loc = b(),\n    column,\n    line;\n  return [loc, column, line];\n}\n";
    let dir = project(&[
        ("a.js", source),
        (
            ".oxlintrc.json",
            r#"{ "categories": { "correctness": "off" }, "rules": { "sort-vars": "warn" } }"#,
        ),
    ]);
    let output = fix(dir.path(), &["--output-format", "json"], &[]);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.path().join("a.js")).unwrap(),
        source
    );
    assert_eq!(report["summary"]["fixesApplied"], 0, "{report}");
    assert_eq!(
        report["diagnostics"].as_array().unwrap().len(),
        2,
        "{report}"
    );
}
