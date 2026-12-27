#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

fn format_without_semicolons(name: &str, text: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::write(dir.path().join(".prettierrc"), "{\"semi\": false}").unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, text).unwrap();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--no-cache"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    std::fs::read_to_string(path).unwrap()
}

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
        "let\u{feff}[a]=1",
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
fn an_ignored_default_export_stays_a_declaration() {
    for text in [
        "function  foo() {}",
        "function  () {}",
        "function*  foo() {}",
        "async  function foo() {}",
        "async  /* c */ function foo() {}",
        "class  Foo {}",
        "class  {}",
    ] {
        let source = format!("export default /* prettier-ignore */ {text}\nfoo;\n");
        assert_formats_once("export.js", &source, &source);
    }
    for text in [
        "function  foo<T>(a: T) {}",
        "abstract  class Foo<T> {}",
        "interface  Foo {}",
    ] {
        let source = format!("export default /* prettier-ignore */ {text}\nfoo;\n");
        assert_formats_once("export.ts", &source, &source);
    }
}

#[test]
fn an_ignored_arrow_function_with_a_parameter_named_like_a_keyword_gets_no_parentheses() {
    for text in ["async  functionName => 1", "async  function$ => 1"] {
        for before in ["", "export default "] {
            assert_formats_once(
                "arrow.js",
                &format!("{before}(/* prettier-ignore */ {text})"),
                &format!("{before}/* prettier-ignore */ {text};\n"),
            );
        }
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
        "class\u{200c}  .a",
        "function\u{301}  .a",
        "async  / 2",
        "async  /* c */ .a",
        "let  / 2",
        "let  /* c */ .a",
    ] {
        assert_matches_prettier("statement.js", &format!("(//prettier-ignore\n{text})"));
    }
    for text in ["function(){}  .a", "class {}  .a", "a  [0]"] {
        assert_matches_prettier("body.js", &format!("f=()=>(//prettier-ignore\n{text})"));
    }
    assert_matches_prettier("value.js", "a = (/* prettier-ignore */ {}  /c)");
}

#[test]
fn an_ignored_expression_with_parentheses_is_no_call_of_the_line_above() {
    for text in [
        "({})  .a",
        "({}  /c)",
        "(function(){}  ())",
        "(let  [a]=1)",
        "(let  /* c */ [a]=1)",
        "(let  /*/ .b */ [a]=1)",
        "(ids)  .forEach(a)",
        "[ids]  .forEach(a)",
        "`a`  .b",
        "+a  +b",
        "/a/  .b",
        "(a)  =>b",
    ] {
        let source = format!("let x = q\n;(\n// prettier-ignore\n{text})\n");
        let formatted = format!("let x = q\n// prettier-ignore\n;{text}\n");
        assert_eq!(format_without_semicolons("a.js", &source), formatted);
        assert_eq!(format_without_semicolons("a.js", &formatted), formatted);
    }
    let formatted = "let x = q\n// prettier-ignore\n;(namespace  as X)\n";
    let source = "let x = q\n;(\n// prettier-ignore\nnamespace  as X)\n";
    assert_eq!(format_without_semicolons("a.ts", source), formatted);
    for text in ["async  / 2", "let  / 2", "a  .b", "new A()  .b"] {
        let source = format!("let x = q\n;(\n// prettier-ignore\n{text})\n");
        let formatted = format!("let x = q\n// prettier-ignore\n{text}\n");
        assert_eq!(format_without_semicolons("a.js", &source), formatted);
        assert_eq!(format_without_semicolons("a.js", &formatted), formatted);
    }
}

#[test]
fn an_ignored_start_of_a_statement_leaves_the_rest_to_the_formatter() {
    for (source, formatted) in [
        (
            "x\n;[ a,b] // prettier-ignore\n  .forEach((x) => { y( ) })\n",
            "x\n;[ a,b] // prettier-ignore\n  .forEach((x) => {\n    y()\n  })\n",
        ),
        (
            "x\n;(\n  // prettier-ignore\n  function () { return  1 }\n)(  b )\n",
            "x\n;(\n  // prettier-ignore\n  function () { return  1 }\n)(b)\n",
        ),
        (
            "x\n;(\n  // prettier-ignore\n  ()  => a\n)(  b )\n",
            "x\n;(\n  // prettier-ignore\n  ()  => a\n)(b)\n",
        ),
    ] {
        assert_eq!(format_without_semicolons("a.js", source), formatted);
        assert_eq!(format_without_semicolons("a.js", formatted), formatted);
    }
}

#[test]
fn an_ignored_variable_named_let_in_a_loop_head_declares_nothing() {
    for (text, keyword) in [
        ("let  [a]", "of"),
        ("let  [a]", "in"),
        ("let  /* c */ [a]", "of"),
        ("let  /* c */ [a]", "in"),
        ("let  /*/ .b */ [a]", "of"),
        ("let  /*/ .b */ [a]", "in"),
        ("let  .a", "of"),
        ("let  .a", "in"),
    ] {
        assert_formats_once(
            "loop.js",
            &format!("for ((/* prettier-ignore */ {text}) {keyword} b);"),
            &format!("for (/* prettier-ignore */ ({text}) {keyword} b);\n"),
        );
    }
    assert_formats_once(
        "loop.js",
        "for ((/* prettier-ignore */ let  .a);;);",
        "for (/* prettier-ignore */ (let  .a); ;);\n",
    );
}

#[test]
fn a_comment_in_the_first_item_of_an_ignored_sequence_prints_once() {
    assert_matches_prettier("items.js", "(/* prettier-ignore */ (/* c */ a  .b), c)");
}

#[test]
fn a_comment_behind_an_ignored_operand_prints_once() {
    for operator in ["as", "satisfies"] {
        assert_matches_prettier(
            "operand.ts",
            &format!("x = (/* prettier-ignore */ a  + b /* t */) {operator} X"),
        );
    }
}

#[test]
fn a_statement_that_starts_with_a_type_cast_is_no_call_of_the_line_above() {
    for (source, formatted) in [
        (
            "foo();\n/** @type {T} */ (await b);\n",
            "foo()\n;/** @type {T} */ (await b)\n",
        ),
        (
            "foo();\n/** @type {T} */ (/** @type {U} */ (new B()));\n",
            "foo()\n;/** @type {T} */ (/** @type {U} */ (new B()))\n",
        ),
        (
            "function* f() {\n  foo();\n  /** @type {T} */ (yield b);\n}\n",
            "function* f() {\n  foo()\n  ;/** @type {T} */ (yield b)\n}\n",
        ),
    ] {
        assert_eq!(format_without_semicolons("a.js", source), formatted);
        assert_eq!(format_without_semicolons("a.js", formatted), formatted);
    }
}

#[test]
fn a_computed_accessor_needs_no_semicolon_in_front_of_it() {
    let formatted = "class A {\n  x = 1\n  @a accessor [y] = 2\n  accessor [z] = 3\n  accessor w;\n  [v] = 4\n}\n";
    let source = "class A {\n  x = 1;\n  @a accessor [y] = 2;\n  accessor [z] = 3;\n  accessor w;\n  [v] = 4;\n}\n";
    assert_eq!(format_without_semicolons("a.ts", source), formatted);
    assert_eq!(format_without_semicolons("a.ts", formatted), formatted);
}
