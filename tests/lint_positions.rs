#![cfg(feature = "js")]

use std::path::Path;
use std::process::Command;

use serde_json::Value;

const STATEMENT: &str = "debugger;";

fn position(text: &str, offset: usize) -> (usize, usize) {
    let before = &text.as_bytes()[..offset];
    let mut line = 1;
    let mut start = 0;
    for (at, byte) in before.iter().enumerate() {
        let ends =
            *byte == b'\n' || (*byte == b'\r' && text.as_bytes().get(at + 1) != Some(&b'\n'));
        if ends {
            line += 1;
            start = at + 1;
        }
    }
    (line, offset - start + 1)
}

fn expected(text: &str) -> Vec<[usize; 4]> {
    text.match_indices(STATEMENT)
        .map(|(start, found)| {
            let (line, column) = position(text, start);
            let (end_line, end_column) = position(text, start + found.len());
            [line, column, end_line, end_column]
        })
        .collect()
}

fn lint(root: &Path, args: &[&str]) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("lint")
        .args(args)
        .args(["--format", "json"])
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_OFFLINE", "1")
        .env("RASP_CACHE_DIR", root.join(".cache"))
        .output()
        .unwrap();
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!("{error}: {}", String::from_utf8_lossy(&output.stderr));
    })
}

fn found(report: &Value, path: &str) -> Vec<[usize; 4]> {
    let number =
        |finding: &Value, key: &str| usize::try_from(finding[key].as_u64().unwrap()).unwrap();
    let mut found: Vec<[usize; 4]> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|finding| finding["path"] == path && finding["rule"] == "oxlint/eslint/no-debugger")
        .map(|finding| ["line", "column", "end_line", "end_column"].map(|key| number(finding, key)))
        .collect();
    found.sort_unstable();
    found
}

fn texts() -> Vec<(&'static str, String)> {
    vec![
        ("empty.js", String::new()),
        ("unix.js", "\ndebugger;\n\n  debugger; debugger;\n".to_owned()),
        ("windows.js", "debugger;\r\n\r\n\tdebugger;\r\ndebugger;".to_owned()),
        ("old mac.js", "debugger;\rlet a; debugger;\r\rdebugger;\r".to_owned()),
        ("mixed.js", "debugger;\r\ndebugger;\rdebugger;\ndebugger;\n\rdebugger;".to_owned()),
        ("mark.js", "\u{feff}debugger;\ndebugger;".to_owned()),
        (
            "wide.js",
            "'\u{e9}\u{1f600}'; debugger;\n'\u{4e2d}'; debugger; '\u{2028}'; debugger;".to_owned(),
        ),
        ("minified.js", "debugger;".repeat(3000)),
        ("a folder/page.vue", "<template>\r\n</template>\r\n<script>\r\nlet \u{e9}; debugger;\r\n</script>\r\n<script setup>\r\ndebugger;\r\n</script>".to_owned()),
    ]
}

#[test]
fn every_finding_is_reported_where_it_stands() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::create_dir_all(dir.path().join("a folder")).unwrap();
    for (name, text) in texts() {
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    let all = lint(dir.path(), &["."]);
    for (name, text) in texts() {
        assert_eq!(found(&all, name), expected(&text), "{name}");
        assert_eq!(
            found(&lint(dir.path(), &[name]), name),
            expected(&text),
            "{name} alone"
        );
    }
}
