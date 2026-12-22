#![cfg(feature = "js")]

use std::process::Command;

const SOURCES: [(&str, &str, &str); 9] = [
    ("list.json", "[\n{\"a\":1}]\n", "[{ \"a\": 1 }]\n"),
    ("object.json", "{\"a\":1}\n", "{ \"a\": 1 }\n"),
    ("text.json", "\"a\"  \n", "\"a\"\n"),
    ("list.json5", "[{\"a\":1}]\n", "[{ a: 1 }]\n"),
    ("one.yaml", "a:   1\n", "a: 1\n"),
    ("page.md", "*  a\n", "- a\n"),
    ("style.css", "a{b:c}\n", "a {\n  b: c;\n}\n"),
    ("page.html", "<a   b>c</a>\n", "<a b>c</a>\n"),
    ("code.ts", "let a: string='b'\n", "let a: string = \"b\";\n"),
];

fn formatted(config: &str) -> Vec<(&'static str, String)> {
    let project = tempfile::tempdir().unwrap();
    std::fs::write(project.path().join(".prettierrc"), config).unwrap();
    for (name, source, _) in SOURCES {
        std::fs::write(project.path().join(name), source).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--no-cache"])
        .current_dir(project.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{config}: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    SOURCES
        .iter()
        .map(|(name, _, _)| {
            let text = std::fs::read_to_string(project.path().join(name)).unwrap();
            (*name, text)
        })
        .collect()
}

#[test]
fn a_parser_for_another_language_does_not_change_the_language_of_a_file() {
    for config in [
        "{\"parser\": \"typescript\"}\n",
        "{\"parser\": \"babel\"}\n",
        "{\"overrides\": [{\"files\": \"*\", \"options\": {\"parser\": \"typescript\"}}]}\n",
    ] {
        for ((name, _, expected), (_, text)) in SOURCES.iter().zip(formatted(config)) {
            assert_eq!(text, *expected, "{name} with {config}");
        }
    }
}

#[test]
fn a_parser_of_the_same_language_still_applies() {
    for (config, name, expected) in [
        (
            "{\"parser\": \"json-stringify\"}\n",
            "object.json",
            "{\n  \"a\": 1\n}\n",
        ),
        ("{\"parser\": \"json\"}\n", "list.json5", "[{ \"a\": 1 }]\n"),
        ("{\"parser\": \"json5\"}\n", "list.json", "[{ a: 1 }]\n"),
    ] {
        let files = formatted(config);
        let (_, text) = files.iter().find(|(file, _)| *file == name).unwrap();
        assert_eq!(text, expected, "{name} with {config}");
    }
}
