mod common;

use common::formatted;
use rasp_cfamily::budget::Limits;
use std::time::{Duration, Instant};

const TOO_DEEP: &str = "the formatter cannot follow code that is nested this deep";

fn nested(open: &str, middle: &str, close: &str, depth: usize) -> Result<String, String> {
    let limits = Limits {
        time: Some(Duration::from_secs(60)),
        memory: None,
        stack: Some(512 << 10),
    };
    let code = open.repeat(depth) + middle + &close.repeat(depth);
    formatted("BasedOnStyle: LLVM\n", "x.cpp", &code, limits).map_err(|error| error.to_string())
}

#[test]
fn code_that_is_nested_too_deep_is_reported() {
    for (open, middle, close) in [
        ("(", "a", ")"),
        ("{", "a;", "}"),
        ("[", "a", "]"),
        ("a<", "b", ">"),
        ("a = {", "b", "}"),
        ("f({", "b", "})"),
        ("if (a) ", "b;", " else c;"),
        ("for (;;) ", "b;", ""),
        ("for (;;) {", "b;", "}"),
        ("a ? ", "b", ""),
        ("do ", "b;", " while (a);"),
        ("namespace a {", "int b;", "}"),
        ("[&] { ", "b;", "}();"),
    ] {
        for close in [close, ""] {
            if (open, close) == ("a<", "") {
                continue;
            }
            assert_eq!(
                nested(open, middle, close, 40_000),
                Err(TOO_DEEP.to_owned()),
                "{open}{middle}{close}"
            );
        }
    }
}

#[test]
fn code_that_repeats_without_nesting_is_formatted() {
    for (open, middle, close) in [
        ("a ? ", "b", " : c"),
        ("!", "a", ";"),
        ("a = ", "b", ";"),
        ("a.", "b", "()"),
        ("a + ", "b", " * c"),
        ("#if a\n", "b;\n", "#endif\n"),
        ("#define a \\\n", "b\n", "\n"),
        ("// a\n", "int b;\n", "// c\n"),
        ("/* a */", "b", "/* c */"),
    ] {
        for close in [close, ""] {
            let result = nested(open, middle, close, 100);
            assert!(result.is_ok(), "{open}{middle}{close}: {result:?}");
        }
    }
}

#[test]
fn a_block_macro_inside_an_interface_does_not_loop_forever() {
    let config = "BasedOnStyle: LLVM\nMacroBlockBegin: '^BEGIN'\nMacroBlockEnd: '^END'\n";
    let limits = Limits {
        time: Some(Duration::from_secs(5)),
        memory: None,
        stack: None,
    };
    let code = "@interface A\nEND\n@end\n";
    assert_eq!(
        formatted(config, "x.mm", code, limits).map_err(|failure| failure.to_string()),
        Ok(code.to_owned())
    );
}

#[test]
fn macro_calls_that_are_nested_too_deep_are_reported() {
    let config = "BasedOnStyle: LLVM\nMacros: ['A(x)=x']\n";
    let limits = Limits {
        time: Some(Duration::from_secs(60)),
        memory: None,
        stack: Some(512 << 10),
    };
    let code = format!("int a = {}1{};\n", "A(".repeat(20_000), ")".repeat(20_000));
    assert_eq!(
        formatted(config, "x.cpp", &code, limits).map_err(|failure| failure.to_string()),
        Err(TOO_DEEP.to_owned())
    );
}

#[test]
fn deep_macro_calls_stay_inside_the_time_limit() {
    let config = "BasedOnStyle: LLVM\nMacros: ['A(x)=x']\n";
    let limits = Limits {
        time: Some(Duration::from_secs(2)),
        memory: None,
        stack: None,
    };
    let depth = 200_000;
    let code = format!("int a = {}1{};\n", "A(".repeat(depth), ")".repeat(depth));
    let started = Instant::now();
    assert!(formatted(config, "x.cpp", &code, limits).is_err());
    assert!(started.elapsed() < Duration::from_secs(30));
}
