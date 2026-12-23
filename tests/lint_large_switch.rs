#![cfg(feature = "js")]

use std::process::Command;

fn switch(cases: usize) -> String {
    let cases = "  case c:\r\n    b();\r\n".repeat(cases);
    format!("switch (a) {{\r\n{cases}}}\r\n")
}

#[test]
fn a_switch_too_large_to_lint_is_an_error_and_the_rest_is_linted() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (file, text) in [
        ("huge.js", switch(100_000)),
        (
            "several.ts",
            format!("// one\r\n{}", switch(8000).repeat(2)),
        ),
        (
            "words.js",
            format!("b();\r\n{}", "// case\r\n".repeat(20_000)),
        ),
        ("fine.js", format!("{}debugger;\r\n", switch(500))),
    ] {
        std::fs::write(root.join(file), text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json"])
        .current_dir(root)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let found: Vec<_> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| {
            let message = one["message"].as_str().unwrap();
            let large =
                message.contains("switch statements with more than 10000 cases, too large to lint");
            (one["path"].as_str().unwrap(), one["line"].as_u64(), large)
        })
        .filter(|(path, _, large)| *large || *path != "fine.js")
        .collect();
    assert_eq!(
        found,
        [("huge.js", Some(1), true), ("several.ts", Some(2), true)]
    );
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("no-debugger"), "{text}");
}
