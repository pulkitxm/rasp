#![cfg(all(feature = "js", feature = "markup"))]

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

const SPLITS_WHEN_MOVED: &str =
    "type H<T> = T extends [...(infer U)[], (infer V /* é\n b */ )?] ? U : never;";

fn hosts(code: &str) -> [(&'static str, String); 5] {
    [
        (
            "a.vue",
            format!("<script lang=\"ts\">\n{code}\n</script>\n<template><div></div></template>\n"),
        ),
        (
            "a.svelte",
            format!("<script lang=\"ts\">\n{code}\n</script>\n<div></div>\n"),
        ),
        ("a.astro", format!("---\n{code}\n---\n<div></div>\n")),
        (
            "a.html",
            format!(
                "<body>\n<script lang=\"ts\" type=\"text/typescript\">\n{code}\n</script>\n</body>\n"
            ),
        ),
        ("a.md", format!("# t\n\n```ts\n{code}\n```\n\n*  x\n")),
    ]
}

fn rasp(dir: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(arguments)
        .current_dir(dir)
        .env_remove("RASP_CACHE_DIR")
        .output()
        .unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn embedded_code_that_a_moved_comment_would_change_fails_the_file_and_names_it() {
    for (name, text) in hosts(SPLITS_WHEN_MOVED) {
        for text in [
            text.clone(),
            text.replace('\n', "\r\n"),
            format!("\u{feff}{text}"),
        ] {
            let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
            let file = dir.path().join(name);
            fs::write(&file, &text).unwrap_or_else(|error| panic!("{error}"));
            for arguments in [
                &["fmt", "--no-cache", "--check", name][..],
                &["fmt", "--no-cache", name],
            ] {
                let output = rasp(dir.path(), arguments);
                let report = format!(
                    "{}{}",
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr)
                );
                assert_eq!(output.status.code(), Some(2), "{name}: {report}");
                assert!(report.contains(name), "{name}: {report}");
                assert!(
                    report.contains("moving the comment would change the code"),
                    "{name}: {report}"
                );
                assert_eq!(
                    fs::read_to_string(&file).unwrap_or_else(|error| panic!("{error}")),
                    text,
                    "{name}"
                );
            }
        }
    }
}

#[test]
fn embedded_code_that_keeps_its_members_is_formatted() {
    for (name, text) in hosts("class A {   static /* é\n b */ readonly c = 1 }") {
        let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
        let file = dir.path().join(name);
        fs::write(&file, &text).unwrap_or_else(|error| panic!("{error}"));
        let output = rasp(dir.path(), &["fmt", "--no-cache", name]);
        assert!(
            output.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let formatted = fs::read_to_string(&file).unwrap_or_else(|error| panic!("{error}"));
        assert!(
            formatted.contains("static /* é\n b */ readonly c = 1;"),
            "{name}: {formatted}"
        );
        assert!(
            rasp(dir.path(), &["fmt", "--no-cache", "--check", name])
                .status
                .success(),
            "{name}"
        );
    }
}

#[test]
fn a_moved_comment_in_a_template_keeps_the_file_formattable() {
    let cases = [
        ("a.astro", "{a /* one\n two */ && <b/>}\n"),
        ("a.astro", "{a.map((b) => <b/> /* one\n two */)}\n"),
        ("a.astro", "<p>x</p>\n{a(/* one\n two */ b)}\n"),
        (
            "a.vue",
            "<template><li v-for=\"(a, b /* one\n two */) in c\">x</li></template>\n",
        ),
        (
            "a.vue",
            "<template><A #x=\"{a, b /* one\n two */}\">x</A></template>\n",
        ),
        (
            "a.astro",
            "---\n---\n<ul>{items.map((x /* one\n two */) => <style>a{b:c;d:e}</style>)}</ul>\n",
        ),
        (
            "a.astro",
            "---\n---\n<ul>{items.map((x /* one\n two */) => <li is:raw>{{</li>)}</ul>\n",
        ),
    ];
    for (name, text) in cases {
        let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
        let file = dir.path().join(name);
        fs::write(&file, text).unwrap_or_else(|error| panic!("{error}"));
        let output = rasp(dir.path(), &["fmt", "--no-cache", name]);
        assert!(
            output.status.success(),
            "{text}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let formatted = fs::read_to_string(&file).unwrap_or_else(|error| panic!("{error}"));
        assert!(formatted.contains("two */"), "{formatted}");
        assert_ne!(formatted, text);
        let again = rasp(dir.path(), &["fmt", "--no-cache", "--check", name]);
        assert!(again.status.success(), "{formatted}");
    }
}

#[test]
fn the_refusal_names_the_line_of_the_file() {
    for (name, text) in hosts(SPLITS_WHEN_MOVED) {
        let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
        fs::write(dir.path().join(name), &text).unwrap_or_else(|error| panic!("{error}"));
        let output = rasp(dir.path(), &["fmt", "--no-cache", "--check", name]);
        let report = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let before = text.split("/* ").next().unwrap_or_default();
        let line = before.lines().count();
        assert!(report.contains(&format!(" at {line}:")), "{name}: {report}");
    }
}
