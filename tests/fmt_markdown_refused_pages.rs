#![cfg(all(feature = "js", feature = "markup"))]

use std::path::Path;
use std::process::Command;

fn rasp(root: &Path, file: &str) -> bool {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", file])
        .current_dir(root)
        .output()
        .unwrap()
        .status
        .success()
}

fn assert_stays_in_markdown(language: &str, pages: &[&str]) {
    for page in pages {
        let dir = tempfile::tempdir().unwrap();
        let file = format!("page.{language}");
        std::fs::write(dir.path().join(&file), page).unwrap();
        assert!(
            !rasp(dir.path(), &file),
            "{language} accepts the file {page}"
        );
        let markdown = format!("# Page\n\n```{language}\n{page}\n```\n");
        let path = dir.path().join("a.md");
        std::fs::write(&path, &markdown).unwrap();
        assert!(rasp(dir.path(), "a.md"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), markdown);
    }
}

#[test]
fn an_html_page_that_is_refused_as_a_file_stays_in_markdown() {
    assert_stays_in_markdown(
        "html",
        &[
            "---<div></div>---<html>",
            "  +++<p  >a</p>+++",
            "<p  >a</p><div  b",
            "<p  >a<//b></p>",
            "<script>a  =1</script",
        ],
    );
}

#[test]
fn a_vue_page_that_is_refused_as_a_file_stays_in_markdown() {
    assert_stays_in_markdown(
        "vue",
        &[
            "---<template><p  >a</p></template>---",
            "<template><p  >a</p></template><div  b",
        ],
    );
}

#[test]
fn an_astro_page_that_is_refused_as_a_file_stays_in_markdown() {
    assert_stays_in_markdown(
        "astro",
        &[
            "<p  >a</p></* c   d */meta>",
            "<p  >a</p><div  b",
            "<p  >a</b></p>",
            "{a  +}<p  >b</p>",
        ],
    );
}

#[test]
fn a_svelte_page_that_is_refused_as_a_file_stays_in_markdown() {
    assert_stays_in_markdown("svelte", &["{#if   a}<p  >b</p>", "<p  >a</p>{/if}"]);
}
