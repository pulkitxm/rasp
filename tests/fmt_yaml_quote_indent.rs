use std::process::Command;

fn formatted(name: &str, text: &str) -> (Option<i32>, String) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, text).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "."])
        .current_dir(dir.path())
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap();
    (output.status.code(), std::fs::read_to_string(path).unwrap())
}

#[test]
fn quoted_values_that_continue_in_the_first_column_are_formatted() {
    let (code, text) = formatted(
        ".clang-tidy",
        "---\nChecks: '\n  -*,\n  bugprone-*,\n'\nWarningsAsErrors:   '*'\n",
    );
    assert_eq!(code, Some(0), "{text}");
    let read: serde_json::Value = serde_yaml_ng::from_str(&text).unwrap();
    assert_eq!(read["Checks"], " -*, bugprone-*, ", "{text}");
    assert_eq!(read["WarningsAsErrors"], "*", "{text}");
    assert_eq!(formatted(".clang-tidy", &text), (Some(0), text.clone()));
}

#[test]
fn a_quote_that_never_closes_is_still_an_error() {
    let text = "a: 'x\nb: 1\n";
    assert_eq!(formatted("broken.yml", text), (Some(2), text.to_owned()));
}

#[test]
fn every_quote_with_a_line_left_of_it_keeps_its_value() {
    for (text, want) in [
        ("a:\n  k: 'a\n---x'\n", "a:\n  k: \"a\n    ---x\"\n"),
        (
            "a:\n  - b: 'c\n d\n\n e'\n  - \"f\\\"\ng\"\nh: 'it''s\ni'\n",
            "a:\n  - b: \"c\n      d\n\n      e\"\n  - 'f\"\n    g'\nh: \"it's\n  i\"\n",
        ),
        (
            "a: 'b\nc'\n---\nd: \"e\nf\"\n",
            "a: \"b\n  c\"\n---\nd: \"e\n  f\"\n",
        ),
        (
            "\"a\": {b: 'c\nd', e: \"f\ng\"}\n",
            "\"a\": { b: \"c\n      d\", e: \"f\n      g\" }\n",
        ),
        (
            "a: 'é\nß'\nb: '😀\n  c'\n",
            "a: \"é\n  ß\"\nb: \"😀\n  c\"\n",
        ),
        (
            "a:\n  b: 'c\nd' # e\n  f: 'g\n# h\ni'\n",
            "a:\n  b: \"c\n    d\" # e\n  f: \"g\n    # h\n    i\"\n",
        ),
    ] {
        assert_eq!(formatted("a.yaml", text), (Some(0), want.to_owned()));
        assert_eq!(formatted("a.yaml", want), (Some(0), want.to_owned()));
    }
}

#[test]
fn another_error_beside_such_a_quote_is_still_an_error() {
    for text in [
        "a: 'b\nc'\nd: 'e\n",
        "a: 'b\nc'\nd: [e\n",
        "a: 'b\n---\nc'\n",
        "a: 'b\nc' d\n",
        "a: 'b\nc'\n  d: e\n",
    ] {
        assert_eq!(formatted("broken.yml", text), (Some(2), text.to_owned()));
    }
}
