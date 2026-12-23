use std::path::Path;
use std::process::Command;

use serde_json::Value;

fn write(root: &Path, files: &[(&str, &str)]) {
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (file, text) in files {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

fn check(root: &Path) -> (usize, Vec<Value>) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["i18n", "check", "--format", "json"])
        .current_dir(root)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let report: Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {}", String::from_utf8_lossy(&output.stderr)));
    let diagnostics = report["diagnostics"].as_array().unwrap().clone();
    (output.stdout.len(), diagnostics)
}

#[test]
fn the_report_grows_with_the_findings_on_one_line() {
    let keys = 3000;
    let extra = (0..keys)
        .map(|key| format!(", \"k\u{e9}y{key}\": \"x\""))
        .collect::<Vec<_>>()
        .concat();
    let translated = format!("{{ \"a\": \"y\"{extra} }}\n");
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        &[
            ("package.json", "{\"dependencies\":{\"i18next\":\"1\"}}\n"),
            ("locales/en.json", "{ \"a\": \"x\" }\n"),
            ("locales/de.json", &translated),
        ],
    );
    let (size, diagnostics) = check(dir.path());
    assert_eq!(diagnostics.len(), keys);
    assert!(size < 1000 * keys, "{size}");
    for (key, diagnostic) in diagnostics.iter().enumerate() {
        let name = format!("\"k\u{e9}y{key}\"");
        let before = translated.split(&name).next().unwrap().chars().count();
        assert_eq!(diagnostic["column"], before + 2, "{diagnostic}");
        assert_eq!(
            diagnostic["end_column"],
            before + name.chars().count(),
            "{diagnostic}"
        );
    }
}

#[test]
fn text_of_many_bytes_in_a_vue_script_moves_no_position() {
    let dir = tempfile::tempdir().unwrap();
    let name = "\u{fc}".repeat(40);
    let page = format!(
        "<script>\nconst x = \"{name}\";\n</script>\n<template><p>{{{{ $t(\"b\") }}}}</p></template>\n<script setup>\nt(\"c\");\n</script>\n"
    );
    write(
        dir.path(),
        &[
            (
                "package.json",
                "{\"dependencies\":{\"vue-i18n\":\"1\",\"vue\":\"3\"}}\n",
            ),
            ("locales/en.json", "{ \"a\": \"x\" }\n"),
            ("locales/de.json", "{ \"a\": \"y\" }\n"),
            ("src/a.vue", &page),
            ("src/b.js", "t(\"a\");\n"),
            (
                "src/one_line.vue",
                "<script>const x = \"\u{fc}\u{65e5}\";</script><template><p>{{ $t(\"d\") }}</p></template>\n",
            ),
        ],
    );
    let (_, diagnostics) = check(dir.path());
    let one_line = diagnostics
        .iter()
        .find(|diagnostic| diagnostic["path"] == "src/one_line.vue");
    assert_eq!(one_line.unwrap()["column"], 57, "{diagnostics:?}");
    let places: Vec<_> = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic["path"] == "src/a.vue")
        .map(|diagnostic| (diagnostic["line"].as_u64(), diagnostic["column"].as_u64()))
        .collect();
    assert_eq!(
        places,
        [(Some(4), Some(21)), (Some(6), Some(4))],
        "{diagnostics:?}"
    );
}
