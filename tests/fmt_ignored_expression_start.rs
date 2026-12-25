#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

fn assert_formats_once(name: &str, source: &str, formatted: &str) {
    let rasp = std::path::Path::new(env!("CARGO_BIN_EXE_rasp"));
    for text in [source, formatted] {
        let output = prettier::format_stdin(rasp, &["fmt"], name, text);
        assert_eq!(
            output.status.code(),
            Some(0),
            "{text}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&output.stdout), formatted);
    }
}

#[test]
fn an_ignored_arrow_body_that_starts_with_an_object_keeps_its_parentheses() {
    assert_formats_once(
        "body.ts",
        include_str!("fixtures/fuzz/ignored-expression-that-starts-with-an-object.ts"),
        "f = () =>\n  //prettier-ignore\n  ({}/c);\n",
    );
    for text in [
        "{}.a",
        "{}  .a()",
        "{}  ?a:b",
        "{}  as any",
        "{}  !",
        "{}`a`",
        "{}  satisfies X",
        "{}  ||a",
    ] {
        assert_formats_once(
            "body.ts",
            &format!("f=()=>(//prettier-ignore\n{text})"),
            &format!("f = () =>\n  //prettier-ignore\n  ({text});\n"),
        );
        assert_formats_once(
            "chain.ts",
            &format!("f=a=>b=>(//prettier-ignore\n{text})"),
            &format!("f = (a) => (b) =>\n  //prettier-ignore\n  ({text});\n"),
        );
    }
}

#[test]
fn an_ignored_expression_that_starts_a_statement_keeps_its_parentheses() {
    for text in [
        "{}  /c",
        "function(){}  ()",
        "async  function(){}  ()",
        "function f(){}  ()",
        "class {}  /c",
        "let  [a]=1",
        "let/* a */[a]=1",
        "{}  .a=1",
        "{}  , a",
    ] {
        assert_formats_once(
            "statement.js",
            &format!("(//prettier-ignore\n{text})"),
            &format!("//prettier-ignore\n({text});\n"),
        );
    }
}

#[test]
fn an_ignored_expression_that_starts_a_declaration_keeps_its_parentheses() {
    for text in ["type  as X", "interface  as X", "let  as X"] {
        assert_formats_once(
            "statement.ts",
            &format!("(//prettier-ignore\n{text})"),
            &format!("//prettier-ignore\n({text});\n"),
        );
    }
    assert_formats_once(
        "for.js",
        "for((/* prettier-ignore */ let  [a]);;);",
        "for (/* prettier-ignore */ (let  [a]); ;);\n",
    );
    for text in ["function(){}  ()", "async  function(){}  ()"] {
        assert_formats_once(
            "export.js",
            &format!("export default (/* prettier-ignore */ {text})"),
            &format!("export default /* prettier-ignore */ ({text});\n"),
        );
    }
}

#[test]
fn an_ignored_expression_behind_other_tokens_gets_no_parentheses() {
    for text in [
        "a  /c",
        "({})  /c",
        "functions  .a",
        "classes  .b",
        "lets  [0]",
        "letter  [0]",
    ] {
        assert_matches_prettier("statement.js", &format!("(//prettier-ignore\n{text})"));
    }
    for text in ["function(){}  .a", "class {}  .a", "a  [0]"] {
        assert_matches_prettier("body.js", &format!("f=()=>(//prettier-ignore\n{text})"));
    }
    assert_matches_prettier("value.js", "a = (/* prettier-ignore */ {}  /c)");
}
