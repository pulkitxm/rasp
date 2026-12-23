use rasp_infra::proto::tree::{Decl, DefKind, Type};
use rasp_infra::proto::{TokenKind, format, parse};

fn check(input: &str, expected: &str) {
    assert_eq!(
        format(input).as_deref(),
        Ok(expected),
        "formatting {input:?}"
    );
    assert_eq!(
        format(expected).as_deref(),
        Ok(expected),
        "a second run of {input:?}"
    );
}

fn rejected(input: &str) -> Option<(usize, usize, String)> {
    format(input)
        .err()
        .map(|error| (error.line, error.column, error.message))
}

fn reject(input: &str, line: usize, column: usize, message: &str) {
    assert_eq!(
        rejected(input),
        Some((line, column, message.to_owned())),
        "formatting {input:?}"
    );
}

#[test]
fn sorts_the_header() {
    check(
        "syntax=\"proto3\";\nmessage A {}\noption java_package=\"x\";\nimport \"b.proto\";\noption (z.ext) = true;\nimport public \"a.proto\"; // why\npackage foo.bar;\noption go_package = \"y\";\n",
        "syntax = \"proto3\";\npackage foo.bar;\n\nimport public \"a.proto\"; // why\nimport \"b.proto\";\n\noption go_package = \"y\";\noption java_package = \"x\";\noption (z.ext) = true;\nmessage A {}\n",
    );
}

#[test]
fn leaves_files_with_syntax_errors_alone() {
    let cases = [
        (
            "option (a).b = 1;\noption (,a).b = 2;\n",
            (2, 8),
            "unexpected `(...)` after extension name",
        ),
        (
            "message A {\n  optional int32 a = ;\n}\n",
            (2, 3),
            "missing message field tag in declaration",
        ),
        (
            "message A { optional int32 a = 1 }\n",
            (1, 34),
            "unexpected `}` after definition",
        ),
        (
            "message A {\n optional int32 a = 1;\n",
            (1, 11),
            "encountered unmatched `{` delimiter",
        ),
        (
            "message A { optional int32 a = 1; }}\n",
            (1, 36),
            "encountered unmatched `}` delimiter",
        ),
        (
            "syntax = \"proto3\"\nmessage A {}\n",
            (2, 1),
            "unexpected `message` after `syntax` declaration",
        ),
        (
            "message A {}\nsyntax = \"proto3\";\n",
            (2, 1),
            "unexpected `syntax` declaration",
        ),
        (
            "message A { optional int32 a = 1 [deprecated = true,]; }\n",
            (1, 52),
            "unexpected trailing `,` in compact options",
        ),
        (
            "message A { optional int32 a = 1 [b]; }\n",
            (1, 34),
            "compact options cannot be empty",
        ),
        (
            "message A { option (a) = {b c: 1}; }\n",
            (1, 27),
            "unexpected identifier in message expression",
        ),
        (
            "message A { reserved 1 to; }\n",
            (1, 26),
            "unexpected `;` after `to`",
        ),
        (
            "service S { rpc A(B); }\n",
            (1, 18),
            "missing method return type in service method",
        ),
        (
            "option (a) = \"\\q\";\n",
            (1, 15),
            "invalid escape sequence",
        ),
        (
            "option (a) = 0b1;\n",
            (1, 14),
            "unsupported base for integer literal",
        ),
    ];
    for (input, (line, column), message) in cases {
        reject(input, line, column, message);
    }
}

#[test]
fn formats_files_with_errors_that_are_not_about_syntax() {
    let bodies = [
        ("syntax = \"proto3\";", "group B = 1 {}"),
        ("syntax = \"proto3\";", "required int32 a = 1;"),
        ("syntax = \"proto3\";", "reserved foo;"),
        (
            "syntax = \"proto3\";",
            "optional string a = 1 [default = \"a\"];",
        ),
        ("syntax = \"proto3\";", "Unknown b = 1;"),
        ("syntax = \"proto3\";", "string a = 1;"),
        ("syntax = \"proto3\";", "string a = 0;"),
        ("syntax = \"proto2\";", "int32 a = 1;"),
        ("syntax = \"proto4\";", "int32 a = 1;"),
        ("edition = \"2023\";", "reserved \"foo\";"),
        ("edition = \"2024\";", "int32 a = 1;"),
        ("edition = \"2030\";", "reserved foo;"),
        ("import \"missing.proto\";", "optional int32 a = 1;"),
    ];
    for (header, body) in bodies {
        let gap = if header.starts_with("import") {
            "\n"
        } else {
            "\n\n"
        };
        let expected = format!("{header}{gap}message A {{\n  {body}\n  {body}\n}}\n");
        check(
            &format!("{header} message A {{ {body} {body} }}\n"),
            &expected,
        );
    }
}

#[test]
fn spaces_fields_and_bodies() {
    check(
        "syntax = \"proto3\";\nmessage  Foo{\nreserved 1,2 to 5 , 9 to max;\n  map < string,int32 > a=1[deprecated=true];\n\n\n  repeated .foo.Bar b = 2 [ (x).y = \"z\", json_name=\"b\" ];\n  oneof c { string d = 3; }\n  enum E{A=0;B=-1;};\n  message Empty {\n\n  }\n}\n",
        "syntax = \"proto3\";\n\nmessage Foo {\n  reserved 1, 2 to 5, 9 to max;\n  map<string, int32> a = 1 [deprecated = true];\n\n  repeated .foo.Bar b = 2 [\n    (x).y = \"z\",\n    json_name = \"b\"\n  ];\n  oneof c {\n    string d = 3;\n  }\n  enum E {\n    A = 0;\n    B = -1;\n  }\n  message Empty {}\n}\n",
    );
}

#[test]
fn formats_services() {
    check(
        "service S {\n  rpc A(stream Req)returns(Res);\n  rpc B (.a.Req) returns (stream Res) { option (google.api.http) = { get: \"/v1\" additional_bindings { post: \"/v2\", body: \"*\" } }; }\n  rpc C(Req) returns (Res) {}\n}\n",
        "service S {\n  rpc A(stream Req) returns (Res);\n  rpc B(.a.Req) returns (stream Res) {\n    option (google.api.http) = {\n      get: \"/v1\"\n      additional_bindings: {\n        post: \"/v2\"\n        body: \"*\"\n      }\n    };\n  }\n  rpc C(Req) returns (Res) {}\n}\n",
    );
}

#[test]
fn formats_message_literals() {
    check(
        "option (a) = { b: 1, c <d: [1,2]>; e { } f: \"x\"\n \"y\" };\nmessage M { extensions 1 to 2 [declaration = {number: 1}, verification = UNVERIFIED]; }\n",
        "option (a) = {\n  b: 1\n  c: {\n    d: [\n      1,\n      2\n    ]\n  }\n  e: {}\n  f:\n    \"x\"\n    \"y\"\n};\nmessage M {\n  extensions 1 to 2 [\n    declaration = {number: 1},\n    verification = UNVERIFIED\n  ];\n}\n",
    );
}

#[test]
fn keeps_comments_in_place() {
    check(
        "/*\n   * License\n */\n\n// Detached.\n\n// Attached.\nmessage A { // open\n  int32 a = 1; // one\n  /* before */ int32 b /* name */ = 2; /* after */\n\n  // Last.\n\n} // close\n// End.\n",
        "/*\n * License\n */\n\n// Detached.\n\n// Attached.\nmessage A { // open\n  int32 a = 1; // one\n  /* before */\n  int32 b /* name */ = 2; /* after */\n  // Last.\n} // close\n// End.\n",
    );
}

#[test]
fn turns_line_comments_into_block_comments() {
    check(
        "option java_package = \"a\" // one */ two\n;\nmessage A {\n  int32 a = 1 [deprecated = true // yes\n  ];\n}\n",
        "option java_package = \"a\" /* one * / two */;\nmessage A {\n  int32 a = 1 [deprecated = true /* yes */];\n}\n",
    );
}

#[test]
fn indents_block_comments() {
    check(
        "message A {\n      /* one\n           two\n         three\n       */\n  int32 a = 1;\n  /*\n     * star\n        * star\n  */\n  int32 b = 2;\n}\n",
        "message A {\n  /* one\n       two\n     three\n  */\n  int32 a = 1;\n  /*\n   * star\n   * star\n   */\n  int32 b = 2;\n}\n",
    );
}

#[test]
fn writes_plain_line_ends_outside_comments() {
    check(
        "syntax = \"proto3\";\r\n// a\r\nmessage A {\r\n  int32 a = 1;\r\n}\r\n",
        "syntax = \"proto3\";\n\n// a\r\nmessage A {\n  int32 a = 1;\n}\n",
    );
}

#[test]
fn settles_where_the_official_tool_needs_two_runs() {
    check(
        ";;message A {;int32 a = 1;;}\n;\n",
        "message A {\n  int32 a = 1;\n}\n",
    );
}

#[test]
fn keeps_the_comment_before_a_dropped_comma() {
    check(
        "option (a) = {b: 1 /* c */, d: 2};\n",
        "option (a) = {\n  b: 1\n  /* c */\n  d: 2\n};\n",
    );
}

#[test]
fn writes_nothing_for_an_empty_file() {
    for input in ["", "\n\n", "  \t"] {
        check(input, "");
    }
}

#[test]
fn drops_a_byte_order_mark() {
    check("\u{feff}syntax = \"proto3\";\n", "syntax = \"proto3\";\n");
}

#[test]
fn reports_the_position_of_a_corrupt_declaration() {
    reject(
        "syntax = \"proto3\";\nmessage {}\n",
        2,
        1,
        "missing name after `message`",
    );
}

#[test]
fn refuses_files_that_would_lose_code() {
    reject(
        "package {NAME};\nmessage A {}\n",
        1,
        1,
        "missing path in `package` declaration",
    );
    reject(
        "message A {\n  map<, int32> a = 1;\n}\n",
        2,
        6,
        "expected exactly two type arguments, got 1",
    );
    reject(
        "message A {\n  // int32 a\n  = 3 [deprecated = true];\n}\n",
        3,
        3,
        "formatting would change code here",
    );
    assert!(rejected("message A {} $ message B {}\n").is_some());
    assert!(rejected("message A {}\0\n").is_some());
}

#[test]
fn refuses_syntax_errors_with_an_unstable_layout() {
    reject(
        "message A {{B=4/=12;\n\n  C}}\n",
        1,
        12,
        "unexpected definition body in message definition",
    );
}

#[test]
fn refuses_deep_nesting() {
    let inputs = [
        "message a {".repeat(5000),
        "(".repeat(5000),
        format!("option a = {}{};", "[".repeat(5000), "]".repeat(5000)),
        format!("option a = {}1;", "-".repeat(5000)),
        format!("{}int32 a = 1;", "optional ".repeat(5000)),
        format!("message a {{ reserved {}1; }}", "1 to ".repeat(5000)),
    ];
    for input in inputs {
        assert!(rejected(&input).is_some());
    }
}

#[test]
fn exposes_declarations_and_comments() {
    let source = "syntax = \"proto3\";\n// Doc.\nmessage A {\n  repeated B b = 1;\n}\n";
    let file = parse(source).unwrap();
    let tokens = &file.tokens;
    let Some(Decl::Def(message)) = file.decls.get(1) else {
        panic!("a message is expected, got {:?}", file.decls);
    };
    assert_eq!(message.kind, DefKind::Message);
    assert_eq!(
        message.name.map(|name| tokens.slice(name.span(tokens))),
        Some("A")
    );
    assert_eq!(tokens.position(message.span(tokens).start), (3, 1));
    let Some(Decl::Def(field)) = message.body.as_ref().and_then(|body| body.decls.first()) else {
        panic!("a field is expected, got {:?}", message.body);
    };
    assert_eq!(field.kind, DefKind::Field);
    let types: Vec<_> = field.ty.iter().flat_map(Type::prefixes).collect();
    assert_eq!(
        types.iter().map(|id| tokens.text(*id)).collect::<Vec<_>>(),
        ["repeated"]
    );
    let comments: Vec<_> = tokens
        .ids()
        .filter(|id| tokens.kind(*id) == TokenKind::Comment)
        .map(|id| tokens.text(id))
        .collect();
    assert_eq!(comments, ["// Doc."]);
}

#[test]
fn a_second_package_is_an_error_wherever_the_first_one_is() {
    for text in [
        "package a;\npackage b;\n",
        "import \"a.proto\";\npackage a;\n\npackage a;\n",
    ] {
        let error = format(text).err().map(|error| (error.line, error.message));
        let line = text.lines().count();
        let expected = (line, "unexpected `package` declaration".to_owned());
        assert_eq!(error, Some(expected), "{text}");
    }
}
