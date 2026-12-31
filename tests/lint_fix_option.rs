#![cfg(feature = "python")]

use std::path::Path;
use std::process::Command;

const UNSAFE: &str = "def f(x):\n    y = 2\n    return x\n";
const SAFE: &str = "import os\n";
const SHOWN_ONLY: &str = "# x = 1\n";

fn project(settings: &str, files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::write(dir.path().join("ruff.toml"), settings).unwrap();
    for (name, text) in files {
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    dir
}

fn lint(root: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("lint")
        .args(args)
        .arg(".")
        .current_dir(root)
        .env("RASP_CACHE_DIR", root.join(".cache"))
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn the_summary_names_the_option_that_repairs_each_finding() {
    let dir = project("", &[("a.py", UNSAFE), ("b.py", SAFE)]);
    for run in ["cold", "warm"] {
        let said = lint(dir.path(), &[]);
        for expected in [
            "never used (fixable with --unsafe-fixes)  ruff/F841",
            "imported but unused (fixable)  ruff/F401",
            "· 1 fixable with --fix, 1 more with --fix --unsafe-fixes\n",
        ] {
            assert!(said.contains(expected), "{run}: {expected}\n{said}");
        }
    }
    let said = lint(dir.path(), &["--fix"]);
    assert!(
        said.contains("· 1 fixable with --fix --unsafe-fixes\n"),
        "{said}"
    );
    let said = lint(dir.path(), &["--fix", "--unsafe-fixes"]);
    assert!(said.contains("no problems"), "{said}");
}

#[test]
fn fix_alone_is_named_where_unsafe_fixes_are_already_allowed() {
    let dir = project("", &[("a.py", UNSAFE)]);
    let said = lint(dir.path(), &["--unsafe-fixes"]);
    assert!(said.contains("· 1 fixable with --fix\n"), "{said}");
    let dir = project("unsafe-fixes = true\n", &[("a.py", UNSAFE)]);
    let said = lint(dir.path(), &[]);
    assert!(said.contains("· 1 fixable with --fix\n"), "{said}");
    let said = lint(dir.path(), &["--fix"]);
    assert!(said.contains("no problems"), "{said}");
}

#[test]
fn a_repair_that_no_option_applies_is_not_called_fixable() {
    let dir = project("lint.select = [\"ERA\"]\n", &[("a.py", SHOWN_ONLY)]);
    let said = lint(dir.path(), &[]);
    assert!(said.contains("ruff/ERA001"), "{said}");
    assert!(!said.contains("fixable"), "{said}");
}

#[test]
fn json_tells_the_two_kinds_of_repair_apart() {
    let dir = project("", &[("a.py", UNSAFE), ("b.py", SAFE)]);
    let said = lint(dir.path(), &["--format", "json"]);
    let report: serde_json::Value = serde_json::from_str(&said).unwrap();
    let kinds: Vec<_> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|found| (found["fixable"].as_bool(), found["unsafe_fix"].as_bool()))
        .collect();
    assert_eq!(kinds, [(Some(true), Some(true)), (Some(true), None)]);
}
