use std::path::Path;
use std::process::Command;

fn lint(root: &Path, args: &[&str]) -> serde_json::Value {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("lint")
        .args(args)
        .args(["--output-format", "json", "--no-cache"])
        .current_dir(root)
        .output()
        .unwrap();
    serde_json::from_slice(&output.stdout).unwrap()
}

fn fixable(report: &serde_json::Value) -> Vec<(&str, bool)> {
    let diagnostics = report["diagnostics"].as_array().unwrap();
    diagnostics
        .iter()
        .map(|found| {
            (
                found["rule"].as_str().unwrap(),
                found["fixable"].as_bool().unwrap(),
            )
        })
        .collect()
}

#[test]
fn a_finding_says_whether_the_linter_of_its_language_can_repair_it() {
    for (name, text) in [
        ("a.rb", "x = \"a\"\nputs(x)\n\n\n\nputs(x)\n"),
        (
            "a.php",
            "<?php\n\ndeclare(strict_types=1);\n\n$x = (1);\necho $x;\n",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(name), text).unwrap();
        let before = lint(dir.path(), &[]);
        let found = fixable(&before);
        let can = found.iter().filter(|(_, fixable)| *fixable).count();
        assert!(can > 0, "{before:#}");
        assert_eq!(before["summary"]["fixable"], can, "{before:#}");
        let after = lint(dir.path(), &["--fix"]);
        let left: Vec<_> = fixable(&after);
        assert!(left.iter().all(|(_, fixable)| !fixable), "{after:#}");
        assert!(left.len() < found.len(), "{after:#}");
    }
}

#[test]
fn a_finding_that_a_fix_leaves_is_not_called_fixable() {
    for (name, text, kept) in [
        (
            "b.php",
            "<?php\n\ndeclare(strict_types=1);\n\nfunction pick(int $n = null): int\n{\n    switch ($n) {\n        case 1;\n            return (1);\n        default:\n            return 2;\n    }\n}\n\n$all = array /* all */ (1);\n$some = array(1);\necho $all[0], $some[0];\n",
            &[
                "mago/array-style",
                "mago/deprecated-switch-semicolon",
                "mago/explicit-nullable-param",
            ][..],
        ),
        (
            "b.rb",
            "# frozen_string_literal: true\n\nx = [1,2]\nputs(x.map { |y| y.to_s })\n",
            &["rubocop/Style/SymbolProc"],
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(name), text).unwrap();
        let before = lint(dir.path(), &[]);
        let found = fixable(&before);
        let (can, cannot): (Vec<_>, Vec<_>) = found.iter().partition(|(_, fixable)| *fixable);
        assert!(!can.is_empty(), "{before:#}");
        assert_eq!(before["summary"]["fixable"], can.len(), "{before:#}");
        let mut cannot: Vec<&str> = cannot.iter().map(|(rule, _)| *rule).collect();
        cannot.sort_unstable();
        assert_eq!(cannot, kept, "{before:#}");
        let after = lint(dir.path(), &["--fix"]);
        let mut left: Vec<&str> = fixable(&after).iter().map(|(rule, _)| *rule).collect();
        left.sort_unstable();
        assert_eq!(left, kept, "{after:#}");
    }
}
