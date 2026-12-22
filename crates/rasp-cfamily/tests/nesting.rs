mod common;

use common::formatted;
use rasp_cfamily::budget::Limits;
use std::time::{Duration, Instant};

const DEPTH: usize = 300_000;

fn survives(name: &str, code: &str) {
    let limit = Duration::from_secs(1);
    let started = Instant::now();
    let limits = Limits {
        time: Some(limit),
        memory: Some(1024),
    };
    let result = formatted("BasedOnStyle: LLVM\n", "x.cpp", code, limits);
    if let Err(failure) = result {
        let reason = failure.to_string();
        assert!(!reason.contains("stopped on this file"), "{name}: {reason}");
    }
    let taken = started.elapsed();
    assert!(taken < limit * 20, "{name} took {taken:?}");
}

fn open_and_closed(kinds: &[(&str, &str, &str)]) {
    for (open, middle, close) in kinds {
        let half = open.repeat(DEPTH);
        survives(&format!("{open} left open"), &half);
        survives(
            &format!("{open} closed"),
            &format!("{half}{middle}{}", close.repeat(DEPTH)),
        );
    }
}

#[test]
fn brackets_can_be_nested_without_a_crash() {
    open_and_closed(&[("(", "a", ")"), ("[", "a", "]"), ("a<", "b", ">")]);
}

#[test]
fn braces_can_be_nested_without_a_crash() {
    open_and_closed(&[("{", "a;", "}"), ("a = {", "b", "}"), ("f({", "b", "})")]);
}

#[test]
fn statements_can_be_nested_without_a_crash() {
    open_and_closed(&[
        ("if (a) ", "b;", " else c;"),
        ("for (;;) {", "b;", "}"),
        ("do ", "b;", " while (a);"),
        ("namespace a {", "int b;", "}"),
        ("[&] { ", "b;", "}();"),
    ]);
}

#[test]
fn expressions_can_be_nested_without_a_crash() {
    open_and_closed(&[
        ("a ? ", "b", " : c"),
        ("!", "a", ";"),
        ("a = ", "b", ";"),
        ("a.", "b", "()"),
        ("a + ", "b", " * c"),
    ]);
}

#[test]
fn directives_and_comments_can_be_repeated_without_a_crash() {
    open_and_closed(&[
        ("#if a\n", "b;\n", "#endif\n"),
        ("#define a \\\n", "b\n", "\n"),
        ("// a\n", "int b;\n", "// c\n"),
        ("/* a */", "b", "/* c */"),
    ]);
}

#[test]
fn code_that_is_nested_too_deep_is_reported() {
    let code = format!(
        "{}int a;{}\n",
        "namespace a {".repeat(DEPTH),
        "}".repeat(DEPTH)
    );
    let error = formatted("BasedOnStyle: LLVM\n", "x.cpp", &code, Limits::default()).unwrap_err();
    assert_eq!(
        error.to_string(),
        "the formatter cannot follow code that is nested this deep"
    );
}

#[test]
fn a_block_macro_inside_an_interface_does_not_loop_forever() {
    let config = "BasedOnStyle: LLVM\nMacroBlockBegin: '^BEGIN'\nMacroBlockEnd: '^END'\n";
    let limits = Limits {
        time: Some(Duration::from_secs(5)),
        memory: None,
    };
    let code = "@interface A\nEND\n@end\n";
    assert_eq!(
        formatted(config, "x.mm", code, limits).map_err(|failure| failure.to_string()),
        Ok(code.to_owned())
    );
}
