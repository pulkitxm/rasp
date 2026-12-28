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
    for function in ["() => A | infer U extends X", "() => A & infer U extends X"] {
        let source = format!("type Z = B extends (/* prettier-ignore */ {function}) ? 1 : 2;\n");
        let formatted = format!("type Z = B extends /* prettier-ignore */ ({function}) ? 1 : 2;\n");
        for text in [&source, &formatted] {
            let output = prettier::format_stdin(rasp, &["fmt"], "ignored.ts", text);
            assert_eq!(output.status.code(), Some(0), "{text}");
            assert_eq!(String::from_utf8_lossy(&output.stdout), formatted);
        }
    }
}

fn assert_formats_as(source: &str, expected: &str) {
    let rasp = std::path::Path::new(env!("CARGO_BIN_EXE_rasp"));
    for text in [source, expected] {
        let output = prettier::format_stdin(rasp, &["fmt"], "types.ts", text);
        assert_eq!(
            output.status.code(),
            Some(0),
            "{text}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&output.stdout), expected, "{text}");
    }
}

fn in_every_part(types: &[&str]) -> String {
    types
        .iter()
        .flat_map(|part| {
            [
                format!("type Z = ({part}) extends B ? C : D;\n"),
                format!("type Z = A extends ({part}) ? C : D;\n"),
                format!("type Z = A extends B ? ({part}) : D;\n"),
                format!("type Z = A extends B ? C : ({part});\n"),
            ]
        })
        .collect()
}

#[test]
fn a_function_type_behind_a_question_mark_keeps_its_parentheses() {
    assert_matches_prettier(
        "found.ts",
        include_str!("fixtures/fuzz/function-type-behind-a-question-mark-behind-extends.ts"),
    );
    assert_matches_prettier(
        "extends.ts",
        "type Z = A extends (?(() => infer V extends X)) ? C : D;\n\
         type Z = A extends (?(infer V extends X)) ? C : D;\n\
         type Z = A extends (() => ?(new () => infer V extends X)) ? C : D;\n\
         type Z = A extends (() => ?(B | (infer V extends X))) ? C : D;\n\
         type Z = A extends (infer U extends (?(() => infer V extends X))) ? C : D;\n",
    );
}

#[test]
fn an_infer_with_a_constraint_reads_the_same_in_every_part_of_a_conditional_type() {
    assert_matches_prettier(
        "parts.ts",
        &in_every_part(&[
            "infer V extends X",
            "() => X",
            "new () => X",
            "keyof (infer V extends X)",
            "unique (infer V extends X)",
            "readonly (infer V extends X)[]",
            "[(infer V extends X)?]",
            "[...(infer V extends X)]",
            "[a: infer V extends X]",
            "[a?: infer V extends X]",
            "A | (infer V extends X)",
            "A & (infer V extends X)",
            "(infer V extends X) | A",
            "P<infer V extends X>",
            "{ a: infer V extends X }",
            "(infer V extends X)[]",
            "A[infer V extends X]",
            "`${infer V extends X}`",
            "!(infer V extends X)",
            "!(() => infer V extends X)",
            "(infer V extends X)!",
            "(() => infer V extends X)!",
        ]),
    );
}

#[test]
fn the_operand_of_a_question_mark_or_an_exclamation_mark_keeps_its_parentheses() {
    assert_matches_prettier(
        "marks.ts",
        "type Z = ?(A | B);\n\
         type Z = ?(A & B);\n\
         type Z = ?(keyof A);\n\
         type Z = ?(A extends B ? C : D);\n\
         type Z = ?A[];\n\
         type Z = A | (?B);\n\
         type Z = keyof (?A);\n\
         type Z = !(A | B);\n\
         type Z = !(A & B)[];\n\
         type Z = !(keyof A);\n\
         type Z = !(new () => A);\n\
         type Z = !(!A);\n\
         type Z = !(?A);\n\
         type Z = (A | B)!;\n\
         type Z = (keyof A)!;\n\
         type Z = (A[])!;\n\
         type Z = (() => A)?;\n\
         type Z = [A | B?];\n",
    );
}

#[test]
fn a_type_with_a_question_mark_keeps_the_parentheses_that_prettier_drops() {
    for part in [
        "(?A) extends B ? C : D",
        "(?A)[]",
        "(?A)[\"k\"]",
        "(?A) | B",
        "(?A) & B",
        "[(?A)?]",
        "?(?A)",
        "(?A)!",
        "(keyof (?A))[]",
        "(A | ?B) extends C ? D : E",
        "((A)?)[]",
        "((A)?) | B",
        "((string)?)[\"k\"]",
        "(([A])?)[]",
        "(({ a: A })?)[]",
        "(A[]?)[]",
        "A extends ((B)?) ? C : D",
        "A extends (keyof ((B)?)) ? C : D",
        "A extends ((() => infer V extends X)?) ? C : D",
        "(((A)?) extends B ? C : D)[]",
        "(readonly ((A)?))[]",
        "!(A[])",
        "!(A[\"k\"])",
        "!(A!)",
    ] {
        let expected = match part {
            "(A | ?B) extends C ? D : E" => "A | (?B) extends C ? D : E",
            "A extends (keyof ((B)?)) ? C : D" => "A extends keyof ((B)?) ? C : D",
            part => part,
        };
        assert_formats_as(
            &format!("type Z = {part};\n"),
            &format!("type Z = {expected};\n"),
        );
    }
}

#[test]
fn a_function_type_behind_a_question_mark_reads_the_same_in_every_part_of_a_conditional_type() {
    for part in ["?(infer V extends X)", "?(() => infer V extends X)"] {
        assert_matches_prettier(
            "parts.ts",
            &format!(
                "type Z = A extends ({part}) ? C : D;\n\
                 type Z = A extends B ? ({part}) : D;\n\
                 type Z = A extends B ? C : ({part});\n"
            ),
        );
        let check = format!("type Z = ({part}) extends B ? C : D;\n");
        assert_formats_as(&check, &check);
    }
}

#[test]
fn a_question_mark_in_front_of_the_next_line_keeps_its_parentheses_without_semicolons() {
    let directory = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let write = |name: &str, text: &str| {
        std::fs::write(directory.path().join(name), text).unwrap_or_else(|error| panic!("{error}"));
    };
    std::fs::create_dir_all(directory.path().join(".git"))
        .unwrap_or_else(|error| panic!("{error}"));
    write(".prettierrc", "{ \"semi\": false }\n");
    write(
        "a.ts",
        "type A = ((B)?);\ntype C = () => ((B)?);\nlet d: ((B)?);\nlet e;\n",
    );
    for _ in 0..2 {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_rasp"))
            .arg("fmt")
            .current_dir(directory.path())
            .env("RASP_NO_CACHE", "1")
            .output()
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(
            output.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let text = std::fs::read_to_string(directory.path().join("a.ts"))
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(
            text,
            "type A = ((B)?)\ntype C = () => ((B)?)\nlet d: ((B)?)\nlet e\n"
        );
    }
}

#[test]
fn a_question_mark_in_front_of_a_body_keeps_its_parentheses() {
    assert_formats_as(
        "function f(a: ((A)?)): ((A)?) {}\n",
        "function f(a: A?): ((A)?) {}\n",
    );
}

#[test]
fn a_predicate_that_is_an_operand_keeps_its_parentheses() {
    for part in [
        "(this is X)[]",
        "(this is X) | A",
        "(this is X) & A",
        "(this is X) extends B ? C : D",
        "(asserts x is X)[]",
        "[(this is X)?]",
        "A extends (this is infer V extends X) ? C : D",
    ] {
        assert_formats_as(
            &format!("type Z = {part};\n"),
            &format!("type Z = {part};\n"),
        );
    }
    assert_matches_prettier(
        "predicate.ts",
        "type Z = A extends (this is X) ? C : D;\n\
         type Z = A | (this is X);\n\
         type Z = keyof (this is X);\n\
         type Z = [this is X];\n\
         type Z = [(asserts x)?];\n",
    );
}

#[test]
fn an_infer_whose_constraint_would_take_the_next_extends_keeps_its_parentheses() {
    for constraint in [
        "infer U",
        "A | infer U",
        "A & infer U",
        "infer W extends infer U",
        "() => A",
        "new () => A",
        "() => infer U extends X",
        "(x) => x is A",
    ] {
        let source = format!("type Z = (infer V extends {constraint}) extends B ? C : D;\n");
        assert_formats_as(&source, &source);
    }
    assert_matches_prettier(
        "check.ts",
        "type Z = (infer V extends X) extends B ? C : D;\n\
         type Z = (infer V extends X[]) extends B ? C : D;\n\
         type Z = (infer V extends infer U extends X) extends B ? C : D;\n\
         type Z = (infer V extends keyof (infer U)) extends B ? C : D;\n\
         type Z = (infer V extends (infer U) | A) extends B ? C : D;\n",
    );
    let nested = "type Z = A extends infer U extends infer W extends (() => infer V extends X)\n  ? C\n  : D;\n";
    assert_formats_as(nested, nested);
}

#[test]
fn a_conditional_type_behind_a_lone_operator_formats_like_the_type_alone() {
    let conditional = "A extends (infer U)[] ? Something<U, OfAName, ThatIsLong> : AndAnother";
    for operator in ["|", "&"] {
        assert_matches_prettier(
            "lone.ts",
            &format!(
                "type Z = A extends B ? ({operator} (A extends B ? C : D)) : D;\n\
                 type Z = A extends B ? ({operator} ({conditional})) : D;\n\
                 type Z = A extends B ? C : ({operator} ({conditional}));\n"
            ),
        );
    }
    assert_matches_prettier(
        "lone.ts",
        "type Z = A extends (<T extends (| (A extends B ? C : D))>() => B) ? C : D;\n",
    );
    assert_matches_prettier(
        "lone.ts",
        "let a = f<(& (A | B))>(b);\nlet a: [& (A | B)];\n",
    );
}

#[test]
fn a_conditional_type_in_angle_brackets_is_not_read_as_an_arrow_function() {
    for part in [
        "A extends B ? () => C : D",
        "A extends B ? C : (a: X) => D",
        "string extends B ? () => C : D",
        "A extends B ? C : D extends E ? F : () => G",
    ] {
        let source = format!("let a = <({part})>b;\n");
        assert_formats_as(&source, &source);
    }
    assert_matches_prettier(
        "assertion.ts",
        "let a = <(A extends B ? C : D)>b;\n\
         let a = <(A extends B ? new () => C : D)>b;\n\
         let a = <(A extends B ? <T>() => C : D)>b;\n\
         let a = <(A[] extends B ? () => C : D)>b;\n\
         let a = <(A extends B ? C[] : () => D)>b;\n",
    );
}
