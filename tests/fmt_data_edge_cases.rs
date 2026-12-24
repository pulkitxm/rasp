#![cfg(feature = "js")]

use std::path::Path;
use std::process::Command;

fn run(name: &str, source: &str) -> (bool, String) {
    let project = tempfile::tempdir().unwrap();
    let path = project.path().join(name);
    std::fs::write(&path, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--no-cache"])
        .arg(Path::new(name))
        .current_dir(project.path())
        .output()
        .unwrap();
    (
        output.status.success(),
        std::fs::read_to_string(&path).unwrap(),
    )
}

fn becomes(name: &str, cases: &[(&str, &str)]) {
    for (source, expected) in cases {
        for text in [source, expected] {
            let (passed, formatted) = run(name, text);
            assert!(passed, "{text:?} was refused");
            assert_eq!(formatted, *expected, "{text:?}");
        }
    }
}

fn refuses(name: &str, sources: &[&str]) {
    for source in sources {
        assert_eq!(run(name, source), (false, (*source).to_owned()));
    }
}

#[test]
fn a_yaml_scalar_of_unusual_spaces_stays() {
    becomes(
        "a.yaml",
        &[
            ("\u{3000}", "\u{3000}\n"),
            ("\u{2028}\n", "\u{2028}\n"),
            ("\u{85}\n", "\u{85}\n"),
            ("\u{a0}\n", "\u{a0}\n"),
            (" \u{feff}a", "---\n\u{feff}a\n"),
        ],
    );
}

#[test]
fn a_comment_after_an_empty_yaml_pair_stays_inside_the_brackets() {
    becomes(
        "a.yaml",
        &[
            ("[: #\n]\n", "[\n  : , #\n]\n"),
            ("{: #\n}\n", "{\n  : , #\n}\n"),
            ("{ : # c\n , a: b}\n", "{\n  : , # c\n  a: b,\n}\n"),
            ("{a, : }\n", "{ a, : }\n"),
        ],
    );
}

#[test]
fn a_flow_scalar_may_end_in_a_hyphen() {
    becomes(
        "a.yaml",
        &[
            ("{1 - ,3}\n", "{ 1 -, 3 }\n"),
            ("[l - ]\n", "[l -]\n"),
            ("[-- -\n]\n", "[-- -]\n"),
        ],
    );
    refuses("a.yaml", &["[-]\n", "{a: -}\n", "[ -, b]\n"]);
}

#[test]
fn spaces_after_a_kept_block_header_add_no_line() {
    becomes(
        "a.yaml",
        &[
            (">+\n ", ">+\n "),
            ("a: |+\n  ", "a: |+\n  "),
            ("a: |+\n\n  ", "a: |+\n\n"),
        ],
    );
}

#[test]
fn a_tagged_text_like_a_document_marker_stays_a_text() {
    becomes(
        "a.yaml",
        &[
            ("!a # c\n ---\n", "!a # c\n ---\n"),
            ("&a # c\n --- b\n", "&a # c\n --- b\n"),
            ("&a # c\n    ...\n", "&a # c\n ...\n"),
            ("&a # c\n b\n", "&a # c\nb\n"),
        ],
    );
}

#[test]
fn an_empty_yaml_key_after_an_open_key_keeps_its_question_mark() {
    becomes(
        "a.yaml",
        &[
            ("? a # c\n?\n", "? a # c\n?\n"),
            ("? a # c\n?\n: 1\n", "? a # c\n?\n: 1\n"),
            ("? - a\n?\n", "? - a\n?\n"),
            ("? a # c\n? # d\n", "? a # c\n? # d\n"),
            ("# prettier-ignore\n? a\n?\n", "# prettier-ignore\n? a\n?\n"),
            ("x:\n  ? c # d\n? \n", "x:\n  ? c # d\n:\n"),
        ],
    );
}

#[test]
fn an_unclosed_toml_header_is_an_error() {
    refuses("a.toml", &["[[s]", "[[s]\n", "[s"]);
    becomes("a.toml", &[("[[ s ]]", "[[s]]\n")]);
}

#[test]
fn a_graphql_schema_without_operations_is_an_error() {
    refuses("a.graphql", &["schema", "schema {}\n", "schema @a\n"]);
    becomes("a.graphql", &[("extend schema @a", "extend schema @a\n")]);
}

#[test]
fn control_characters_in_a_graphql_string_stay_escaped() {
    becomes(
        "a.graphql",
        &[
            (
                "{a(b: \"\\b\\f\\n\\r\\u0000\\u001f\")}\n",
                "{\n  a(b: \"\\b\\f\\n\\r\\u0000\\u001F\")\n}\n",
            ),
            (
                "{a(b: \"\\t\\u00e9\\u2028\")}\n",
                "{\n  a(b: \"\t\u{e9}\u{2028}\")\n}\n",
            ),
        ],
    );
}

#[test]
fn prose_between_two_markdown_rules_stays_prose() {
    becomes(
        "a.md",
        &[
            ("---\n\nfoo\n\n---\n\nbar\n", "---\n\nfoo\n\n---\n\nbar\n"),
            (
                "---\n\ntitle:   x\n\n---\n\nbar\n",
                "---\ntitle: x\n---\n\nbar\n",
            ),
        ],
    );
}
