#![allow(clippy::unwrap_used)]

use rasp_cfamily::budget::Limits;
use rasp_cfamily::safe::format;
use rasp_cfamily::tool::{Outcome, format_once};
use std::path::Path;

const INPUT: &str = include_str!("layouts/input.txt");

const STYLES: [(&str, &str, &str); 4] = [
    (
        "kernel",
        include_str!("layouts/kernel.yaml"),
        include_str!("layouts/kernel.txt"),
    ),
    (
        "llvm",
        include_str!("layouts/llvm.yaml"),
        include_str!("layouts/llvm.txt"),
    ),
    (
        "google",
        include_str!("layouts/google.yaml"),
        include_str!("layouts/google.txt"),
    ),
    (
        "tabs",
        include_str!("layouts/tabs.yaml"),
        include_str!("layouts/tabs.txt"),
    ),
];

fn formatted(file: &Path, code: &str) -> String {
    match format(file, code, Limits::default()).unwrap() {
        Outcome::Formatted(text) => text,
        Outcome::Ignored => code.to_owned(),
    }
}

#[test]
fn every_shape_of_a_line_is_laid_out_as_clang_format_does_it() {
    for (name, style, expected) in STYLES {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.c");
        std::fs::write(folder.path().join(".clang-format"), style).unwrap();
        let once = format_once(&file, INPUT).unwrap();
        assert_eq!(once, Outcome::Formatted(expected.to_owned()), "{name}");
        assert_eq!(formatted(&file, INPUT), expected, "{name}");
        assert_eq!(formatted(&file, expected), expected, "{name}");
    }
}

#[test]
fn a_style_file_that_changes_or_differs_is_read_again() {
    let folder = tempfile::tempdir().unwrap();
    let inner = folder.path().join("inner");
    std::fs::create_dir(&inner).unwrap();
    let style = folder.path().join(".clang-format");
    let code = "void f() {\n  g();\n  h();\n}\n";
    let width = |folder: &Path, name: &str| {
        let text = formatted(&folder.join(name), code);
        text.lines()
            .nth(1)
            .unwrap()
            .chars()
            .take_while(|c| *c == ' ')
            .count()
    };
    for indent in [2, 4, 7, 4] {
        std::fs::write(
            &style,
            format!("BasedOnStyle: LLVM\nIndentWidth: {indent}\n"),
        )
        .unwrap();
        for name in ["a.c", "a.h", "a.cpp", "a.c"] {
            assert_eq!(width(folder.path(), name), indent, "{name}");
            assert_eq!(width(&inner, name), indent, "inner/{name}");
        }
    }
    std::fs::write(
        inner.join(".clang-format"),
        "BasedOnStyle: InheritParentConfig\nColumnLimit: 70\n",
    )
    .unwrap();
    for indent in [3, 5] {
        std::fs::write(
            &style,
            format!("BasedOnStyle: LLVM\nIndentWidth: {indent}\n"),
        )
        .unwrap();
        for name in ["a.c", "a.h"] {
            assert_eq!(width(&inner, name), indent, "inherited, {name}");
        }
    }
}
