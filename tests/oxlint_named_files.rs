#![cfg(feature = "js")]

use std::path::Path;
use std::process::Command;

fn found(root: &Path, args: &[&str]) -> Vec<String> {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json"])
        .args(args)
        .current_dir(root)
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{args:?}: {error}: {output:?}"));
    let findings = report["diagnostics"].as_array().unwrap();
    let place = |finding: &serde_json::Value| {
        let [path, rule] = ["path", "rule"].map(|key| finding[key].as_str().unwrap());
        format!("{path}:{}:{} {rule}", finding["line"], finding["column"])
    };
    let mut places: Vec<String> = findings.iter().map(place).collect();
    places.sort();
    places
}

#[test]
fn named_scripts_are_linted_as_those_of_a_folder() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join("sub")).unwrap();
    let names = ["a.js", "b.min.js", "c.txt", "d.ts", "e-min.js", "sub/f.mjs"];
    for name in names {
        std::fs::write(root.join(name), "debugger;\n").unwrap();
    }
    let expected =
        ["a.js", "d.ts", "sub/f.mjs"].map(|name| format!("{name}:1:1 oxlint/eslint/no-debugger"));
    assert_eq!(found(&root, &["."]), expected);
    assert_eq!(found(&root, &names), expected);
}

#[test]
fn a_finding_after_any_line_break_names_its_line() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let text = "a();\r\n\r\n  debugger;\n\ndebugger;\r debugger;\r\r\ndebugger;";
    std::fs::write(root.join("a.js"), text).unwrap();
    let expected = [(3, 3), (5, 1), (6, 2), (8, 1)]
        .map(|(line, column)| format!("a.js:{line}:{column} oxlint/eslint/no-debugger"));
    assert_eq!(found(&root, &["a.js"]), expected);
}
