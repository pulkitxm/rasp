#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

#[test]
fn an_operand_of_a_question_mark_keeps_its_parentheses_in_a_union() {
    assert_matches_prettier(
        "found.ts",
        include_str!("fixtures/fuzz/infer-before-question-mark-in-union.ts"),
    );
    for source in [
        "type H<T>=T extends[U|(infer V)?]?U:never",
        "type H<T>=T extends[...(infer V)?]?U:never",
        "type H=[A|(()=>void)?]",
        "type H=[A|(new()=>void)?]",
        "type H=[A|(B|C)?]",
        "type H=[...(A&B)?]",
        "type H=[A|(keyof B)?]",
        "type H=[A|(B extends C?1:2)?]",
        "type H=[A|(typeof b)?]",
        "type H=[A|B?]",
        "type H=[A|(/* c */ infer B)?]",
    ] {
        assert_matches_prettier("operand.ts", source);
    }
}

#[test]
fn a_function_type_with_a_conditional_parameter_keeps_its_parentheses_behind_extends() {
    let rasp = std::path::Path::new(env!("CARGO_BIN_EXE_rasp"));
    for function in [
        "(a: X extends Y ? 1 : 2) => B",
        "(a?: X extends Y ? 1 : 2) => B",
        "(...a: X extends Y ? 1 : 2) => B",
        "(this: X extends Y ? 1 : 2) => B",
        "new (a: X extends Y ? 1 : 2) => B",
        "<T = X extends Y ? 1 : 2>(a: T) => B",
        "(a: (b: X extends Y ? 1 : 2) => D) => B",
        "(a: (b: (c: X extends Y ? 1 : 2) => D) => D) => B",
        "(a: new (b: X extends Y ? 1 : 2) => D) => B",
        "new (a: (b: X extends Y ? 1 : 2) => D) => B",
        "(this: (b: X extends Y ? 1 : 2) => D) => B",
        "<T = (b: X extends Y ? 1 : 2) => D>(a: T) => B",
        "<T extends (b: X extends Y ? 1 : 2) => D>() => B",
    ] {
        let source = format!("type Z = A extends ({function}) ? C : D;\n");
        let output = prettier::format_stdin(rasp, &["fmt"], "extends.ts", &source);
        assert_eq!(output.status.code(), Some(0), "{source}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), source);
    }
}

#[test]
fn a_function_type_whose_conditional_is_enclosed_loses_its_parentheses_behind_extends() {
    for function in [
        "(a: X) => B",
        "(a: [X extends Y ? 1 : 2]) => B",
        "(a: { x: X extends Y ? 1 : 2 }) => B",
        "(a: () => X extends Y ? 1 : 2) => B",
        "(x: Q) => (a: X extends Y ? 1 : 2) => B",
        "(a: () => (b: X extends Y ? 1 : 2) => D) => B",
        "(a: ((b: X extends Y ? 1 : 2) => D)[]) => B",
        "(a: X | ((b: X extends Y ? 1 : 2) => D)) => B",
        "(a: (b: [X extends Y ? 1 : 2]) => D) => B",
        "(a: (b: X) => D) => B",
    ] {
        assert_matches_prettier(
            "extends.ts",
            &format!("type Z = A extends ({function}) ? C : D;\n"),
        );
    }
}

#[test]
fn an_infer_with_a_constraint_behind_a_lone_pipe_keeps_the_parentheses_of_the_function() {
    assert_matches_prettier(
        "found.ts",
        include_str!("fixtures/fuzz/infer-with-constraint-behind-is-and-a-lone-pipe.ts"),
    );
    for returned in [
        "| infer U extends string",
        "& infer U extends string",
        "(| (& infer U extends string))",
        "asserts x is | infer U extends string",
        "| infer U",
    ] {
        for new in ["", "new "] {
            if new.is_empty() || !returned.starts_with("asserts") {
                assert_matches_prettier(
                    "returned.ts",
                    &format!("type F = B extends ({new}() => {returned}) ? U : never;"),
                );
            }
        }
    }
}

#[test]
fn a_function_type_that_returns_one_with_a_constraint_keeps_its_parentheses_behind_extends() {
    let rasp = std::path::Path::new(env!("CARGO_BIN_EXE_rasp"));
    for function in [
        "() => () => infer U extends X",
        "() => new () => infer U extends X",
        "new () => () => () => x is infer U extends X",
        "() => X extends Y ? 1 : infer U extends X",
        "() => X extends Y ? 1 : () => infer U extends X",
    ] {
        let source = format!("type Z = A extends ({function}) ? C : D;\n");
        let output = prettier::format_stdin(rasp, &["fmt"], "extends.ts", &source);
        assert_eq!(output.status.code(), Some(0), "{source}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), source);
    }
}

#[test]
fn a_function_type_that_constrains_an_infer_keeps_its_parentheses() {
    let rasp = std::path::Path::new(env!("CARGO_BIN_EXE_rasp"));
    let source = include_str!("fixtures/fuzz/conditional-parameter-in-constraint-of-infer.ts");
    let output = prettier::format_stdin(rasp, &["fmt"], "infer.ts", source);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&output.stdout), source);
    for enclosed in [
        "[infer U extends (() => infer V extends X)]",
        "[infer U extends ((a: X) => D)]",
        "[infer U extends ((a: [X extends Y ? 1 : 2]) => D)]",
    ] {
        assert_matches_prettier(
            "infer.ts",
            &format!("type Z = A extends {enclosed} ? C : D;\n"),
        );
    }
}

#[test]
fn an_ignored_type_that_lacks_its_own_parentheses_keeps_the_outer_ones_behind_extends() {
    let rasp = std::path::Path::new(env!("CARGO_BIN_EXE_rasp"));
    let formatted = include_str!("fixtures/fuzz/ignored-types-behind-extends.ts");
    let output = prettier::format_stdin(rasp, &["fmt"], "ignored.ts", formatted);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&output.stdout), formatted);
    for function in [
        "() => A | infer U extends X",
        "() => A & infer U extends X",
    ] {
        let source = format!("type Z = B extends (/* prettier-ignore */ {function}) ? 1 : 2;\n");
        let formatted = format!("type Z = B extends /* prettier-ignore */ ({function}) ? 1 : 2;\n");
        for text in [&source, &formatted] {
            let output = prettier::format_stdin(rasp, &["fmt"], "ignored.ts", text);
            assert_eq!(output.status.code(), Some(0), "{text}");
            assert_eq!(String::from_utf8_lossy(&output.stdout), formatted);
        }
    }
}
