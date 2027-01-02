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
