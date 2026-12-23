use rasp_java::lint::checkstyle;

const GROUP: &[&str] = &[
    "ArrayBracketNoWhitespace",
    "EmptyLineSeparator",
    "GenericWhitespace",
    "MethodParamPad",
    "NoLineWrap",
    "NoWhitespaceBefore",
    "NoWhitespaceBeforeCaseDefaultColon",
    "OperatorWrapEOL",
    "OperatorWrapNL",
    "ParenPad",
    "SeparatorWrapArrayDeclarator",
    "SeparatorWrapComma",
    "SeparatorWrapDot",
    "SeparatorWrapEllipsis",
    "SeparatorWrapMethodRef",
    "SingleSpaceSeparator",
    "TextBlockGoogleStyleFormatting",
    "WhitespaceAfter",
    "WhitespaceAround",
    "WhitespaceBeforeEmptyBody",
];

#[track_caller]
#[cfg(test)]
fn named(name: &str, source: &str, expected: &[&str]) {
    let mut findings: Vec<_> = checkstyle::check(name, source)
        .expect(source)
        .into_iter()
        .filter(|finding| GROUP.contains(&finding.rule))
        .map(|finding| {
            (
                finding.line,
                finding.column.unwrap_or_default(),
                finding.rule,
            )
        })
        .collect();
    findings.sort_unstable();
    findings.dedup();
    let found: Vec<_> = findings
        .iter()
        .map(|(line, column, rule)| format!("{line}:{column} {rule}"))
        .collect();
    assert_eq!(found, expected, "{source}");
}

#[track_caller]
fn file(source: &str, expected: &[&str]) {
    named("X.java", source, expected);
}

#[track_caller]
fn member(source: &str, expected: &[&str]) {
    let source = format!("package a;\n\nclass X {{\n  {source}\n}}\n");
    file(&source, expected);
}

#[track_caller]
fn statement(source: &str, expected: &[&str]) {
    let source = format!("package a;\n\nclass X {{\n  void f() {{\n    {source}\n  }}\n}}\n");
    file(&source, expected);
}

#[test]
fn paren_pad() {
    statement("a( b );", &["5:6 ParenPad", "5:10 ParenPad"]);
    statement("for ( ; ; ) {}", &[]);
    statement("a((B ) c, ( d));", &["5:15 ParenPad"]);
    statement("a(  \n        b\n    );", &["5:6 ParenPad"]);
}

#[test]
fn whitespace_around() {
    statement("a=b+c;", &["5:6 WhitespaceAround", "5:8 WhitespaceAround"]);
    statement(
        "if(a){}else{b();}",
        &[
            "5:5 WhitespaceAround",
            "5:10 WhitespaceBeforeEmptyBody",
            "5:12 WhitespaceAround",
            "5:16 WhitespaceAround",
            "5:20 WhitespaceAfter",
            "5:21 WhitespaceAround",
        ],
    );
    statement(
        "a = b?c:d;",
        &["5:10 WhitespaceAround", "5:12 WhitespaceAround"],
    );
    statement("for (A b:c) {}", &["5:13 WhitespaceAround"]);
    statement("assert a:b;", &["5:13 WhitespaceAround"]);
    statement(
        "switch (a) {\n      case 1->{}\n      default->b();\n    }",
        &["6:13 WhitespaceAround", "7:14 WhitespaceAround"],
    );
    statement("a(()->b);", &["5:9 WhitespaceAround"]);
    member("void a(){ b(); }", &["4:11 WhitespaceAround"]);
    statement("new A() {{ b(); }};", &[]);
    statement(
        "if (a) {/* c */}",
        &["5:12 WhitespaceAround", "5:20 WhitespaceAround"],
    );
    member(
        "enum A{B{int c;},D}",
        &[
            "4:9 WhitespaceAround",
            "4:11 WhitespaceAround",
            "4:17 WhitespaceAfter",
            "4:18 WhitespaceAround",
            "4:19 WhitespaceAfter",
            "4:21 WhitespaceAround",
        ],
    );
    statement("return;", &[]);
    statement("a = b&&!c;", &["5:10 WhitespaceAround"]);
}

#[test]
fn whitespace_after() {
    statement("a(b,c);", &["5:8 WhitespaceAfter"]);
    statement(
        "for (int a = 1;a < 2;a++) {}",
        &["5:19 WhitespaceAfter", "5:25 WhitespaceAfter"],
    );
    statement("a = (B)c;", &["5:11 WhitespaceAfter"]);
    statement("int a;int b;", &["5:10 WhitespaceAfter"]);
    statement(
        "a();//c\n    //--\n    // d\n    ///e",
        &[
            "5:8 WhitespaceAfter",
            "5:9 WhitespaceAfter",
            "6:5 WhitespaceAfter",
            "8:5 WhitespaceAfter",
        ],
    );
    member("@A(1)int a;", &[]);
    member("void a(int...b) {}", &["4:13 WhitespaceAfter"]);
    statement(
        "a = switch (b) {\n      default: yield-1;\n    };",
        &["6:16 WhitespaceAfter"],
    );
    member("<T> @A(1)B a() {}", &["4:11 WhitespaceAfter"]);
}

#[test]
fn array_brackets() {
    statement(
        "a [1] = b[ 2 ];",
        &[
            "5:7 ArrayBracketNoWhitespace",
            "5:14 ArrayBracketNoWhitespace",
            "5:18 ArrayBracketNoWhitespace",
        ],
    );
    statement(
        "int [] a = new int [2] [3];",
        &[
            "5:9 ArrayBracketNoWhitespace",
            "5:24 ArrayBracketNoWhitespace",
            "5:26 ArrayBracketNoWhitespace",
            "5:28 ArrayBracketNoWhitespace",
        ],
    );
    member(
        "int a[] = {1}, b[] , c;",
        &["4:20 ArrayBracketNoWhitespace", "4:22 NoWhitespaceBefore"],
    );
    statement(
        "a = b[1] .c;",
        &["5:12 ArrayBracketNoWhitespace", "5:14 NoWhitespaceBefore"],
    );
}

#[test]
fn no_whitespace_before() {
    statement(
        "a(b , c) ;",
        &["5:9 NoWhitespaceBefore", "5:14 NoWhitespaceBefore"],
    );
    statement("a ++;", &["5:7 NoWhitespaceBefore"]);
    statement("a .b();", &["5:7 NoWhitespaceBefore"]);
    statement("for ( ; ; a ++) {}", &["5:17 NoWhitespaceBefore"]);
    member("void a(int ... b) {}", &["4:14 NoWhitespaceBefore"]);
    statement(
        "switch (a) {\n      case 1 :\n      default :\n    }",
        &[
            "6:14 NoWhitespaceBeforeCaseDefaultColon",
            "7:15 NoWhitespaceBeforeCaseDefaultColon",
        ],
    );
    statement(
        "switch (a) {\n      case \"\"\"\n          b\"\"\":\n    }",
        &[
            "6:12 TextBlockGoogleStyleFormatting",
            "6:15 TextBlockGoogleStyleFormatting",
            "7:12 TextBlockGoogleStyleFormatting",
            "7:15 NoWhitespaceBeforeCaseDefaultColon",
        ],
    );
    statement("c = a :: b;", &["5:11 NoWhitespaceBefore"]);
}

#[test]
fn generic_whitespace() {
    statement("A <B> c;", &["5:7 GenericWhitespace"]);
    statement(
        "A< B > c;",
        &["5:6 GenericWhitespace", "5:10 GenericWhitespace"],
    );
    statement("A<B>c;", &["5:8 GenericWhitespace"]);
    statement(
        "A<B> c = new A <> ();",
        &[
            "5:20 GenericWhitespace",
            "5:21 GenericWhitespace",
            "5:23 MethodParamPad",
        ],
    );
    member("<T>void a() {}", &["4:5 GenericWhitespace"]);
    member(
        "< T extends A<B> > void a() {}",
        &[
            "4:3 GenericWhitespace",
            "4:18 GenericWhitespace",
            "4:20 GenericWhitespace",
        ],
    );
    statement("a.<B> c();", &["5:9 GenericWhitespace"]);
}

#[test]
fn method_param_pad() {
    statement("a (b);", &["5:7 MethodParamPad"]);
    statement("a = new A (b);", &["5:15 MethodParamPad"]);
    member("void a (int b) {}", &["4:10 MethodParamPad"]);
    statement("l >>= (b << 2);", &[]);
    member("record A (int b) {}", &["4:12 MethodParamPad"]);
    statement("a\n        (b);", &["6:9 MethodParamPad"]);
    member("@A (1) int a;", &[]);
}

#[test]
fn whitespace_before_empty_body() {
    member("void a(){}", &["4:11 WhitespaceBeforeEmptyBody"]);
    member("class A{}", &["4:10 WhitespaceBeforeEmptyBody"]);
    statement("for (;;){}", &["5:13 WhitespaceBeforeEmptyBody"]);
    statement("while (a){ // c\n    }", &[]);
    statement(
        "try {} finally{}",
        &["5:12 WhitespaceAround", "5:19 WhitespaceBeforeEmptyBody"],
    );
    member("int a()[]{}", &["4:11 ArrayBracketNoWhitespace"]);
}

#[test]
fn no_line_wrap() {
    file(
        "package a\n  .b;\n\nimport a.\n  c;\nimport static\n  a.d;\n\nclass X {}",
        &[
            "1:1 NoLineWrap",
            "4:1 NoLineWrap",
            "4:9 SeparatorWrapDot",
            "6:1 NoLineWrap",
        ],
    );
    file(
        "@A\npackage a\n  .b;\n\nimport module\n  a;\n\nclass X {}",
        &["2:1 EmptyLineSeparator"],
    );
    file(
        "@A\npackage a.\n  b;\n\nclass X {}",
        &[
            "2:1 EmptyLineSeparator",
            "2:1 NoLineWrap",
            "2:10 SeparatorWrapDot",
        ],
    );
}

#[test]
fn operator_wrap() {
    statement("a = b +\n        c;", &["5:11 OperatorWrapNL"]);
    statement("a = b\n        +\n        c;", &[]);
    statement("a = b ?\n        c :\n        d;", &["5:11 OperatorWrapNL"]);
    statement("a = b &&\n        !c;", &["5:11 OperatorWrapNL"]);
    statement("a = b instanceof\n        C;", &["5:11 OperatorWrapNL"]);
    statement("a\n        = b;", &[]);
    statement("a = b == // c\n        d;", &["5:11 OperatorWrapNL"]);
    member(
        "<T extends A &\n      B> void a() {}",
        &["4:16 OperatorWrapNL"],
    );
}

#[test]
fn separator_wrap() {
    statement("a.\n        b();", &["5:6 SeparatorWrapDot"]);
    statement("a(b\n        , c);", &["6:9 SeparatorWrapComma"]);
    member(
        "void a(int\n      ... b) {}",
        &["5:7 SeparatorWrapEllipsis"],
    );
    statement(
        "int\n        [] a;",
        &[
            "6:9 ArrayBracketNoWhitespace",
            "6:9 SeparatorWrapArrayDeclarator",
        ],
    );
    statement(
        "c = a::\n        b;",
        &["5:10 OperatorWrapNL", "5:10 SeparatorWrapMethodRef"],
    );
    statement("a[b\n        ][1] = 2;", &["6:9 ArrayBracketNoWhitespace"]);
}

#[test]
fn single_space() {
    statement(
        "int  a  = b;",
        &["5:10 SingleSpaceSeparator", "5:13 SingleSpaceSeparator"],
    );
    statement("int a = b;  // c", &[]);
    statement("a(); /* c */  b();", &[]);
    statement("int a;\tint b;", &["5:17 SingleSpaceSeparator"]);
    member("X(){ /* c */ }", &["4:6 WhitespaceAround"]);
    statement(
        "a(\n        \"\"\"\r  c\r        \"\"\");",
        &["6:12 TextBlockGoogleStyleFormatting"],
    );
    member("X() {/* c */}", &[]);
    member(
        "record R(int a) { R{ /* c */ } }",
        &["4:22 WhitespaceAround"],
    );
    file(
        "class X {\n;\tint a;\n ;\tint b;\n}",
        &["3:2 EmptyLineSeparator", "3:9 SingleSpaceSeparator"],
    );
    statement("a(\"😀\",  b);", &["5:13 SingleSpaceSeparator"]);
    statement(
        "a = \"\"\"\n        b  \"\"\"  + c;",
        &[
            "5:9 TextBlockGoogleStyleFormatting",
            "6:12 SingleSpaceSeparator",
            "6:12 TextBlockGoogleStyleFormatting",
            "6:17 SingleSpaceSeparator",
        ],
    );
    statement("a(b,  c);  ", &["5:11 SingleSpaceSeparator"]);
}

#[test]
fn text_blocks() {
    statement(
        "a(\"\"\"\n      b\n    \"\"\");",
        &[
            "5:7 TextBlockGoogleStyleFormatting",
            "7:5 TextBlockGoogleStyleFormatting",
        ],
    );
    statement("a(\n        \"\"\"\n        b\n        \"\"\");", &[]);
    statement(
        "a(\n        \"\"\"\n      b\n          \"\"\");",
        &[
            "6:12 TextBlockGoogleStyleFormatting",
            "8:11 TextBlockGoogleStyleFormatting",
        ],
    );
    statement(
        "a(\n   b, \"\"\"\n     b\n     \"\"\" + c);",
        &[
            "6:10 TextBlockGoogleStyleFormatting",
            "8:6 TextBlockGoogleStyleFormatting",
        ],
    );
    statement(
        "a(\n   b, \"\"\"\n     b\n     \"\"\");",
        &[
            "6:7 TextBlockGoogleStyleFormatting",
            "6:10 TextBlockGoogleStyleFormatting",
            "8:6 TextBlockGoogleStyleFormatting",
        ],
    );
    member(
        "X() {\n    a(\n   b, \"\"\"\n     b\n     \"\"\");\n  }",
        &[
            "6:10 TextBlockGoogleStyleFormatting",
            "8:6 TextBlockGoogleStyleFormatting",
        ],
    );
    statement(
        "assert a\n        : \"\"\"\n          b\n          \"\"\" + c;",
        &[],
    );
    statement(
        "return b ? c\n   : \"\"\"\n     b\n     \"\"\" + d;",
        &["6:6 TextBlockGoogleStyleFormatting"],
    );
    member("@A(b\n   = \"\"\"\n     b\n     \"\"\")\n  int a;", &[]);
    statement(
        "a(\n        \"\"\"\n        b  c  \"\"\");",
        &[
            "7:15 SingleSpaceSeparator",
            "7:15 TextBlockGoogleStyleFormatting",
        ],
    );
}

#[test]
fn empty_lines() {
    file(
        "// c\npackage a;\nimport b.C;\n\nimport d.E;\nclass X {}\nclass Y {}\n\n\nclass Z {}",
        &[
            "2:1 EmptyLineSeparator",
            "3:1 EmptyLineSeparator",
            "6:1 EmptyLineSeparator",
            "7:1 EmptyLineSeparator",
            "10:1 EmptyLineSeparator",
        ],
    );
    file(
        "package a;\n// c\npublic class X {}",
        &["2:1 EmptyLineSeparator", "3:1 EmptyLineSeparator"],
    );
    file(
        "package a; import b.C;\nimport b.D;",
        &["2:1 EmptyLineSeparator"],
    );
    file(
        "package a;\n\n\n// b\n// c\nclass X {}",
        &["4:1 EmptyLineSeparator"],
    );
    file(
        "class X {\n\n\n  int a;\n  int b;\n  void c() {}\n  static {}\n\n\n}",
        &[
            "4:3 EmptyLineSeparator",
            "6:3 EmptyLineSeparator",
            "7:3 EmptyLineSeparator",
            "7:11 EmptyLineSeparator",
        ],
    );
    member(
        "int a;\n\n\n  // c\n  @A int b;",
        &["8:3 EmptyLineSeparator"],
    );
    member("int a;\n\n\n  // c\n  a.b c;", &[]);
    member(
        "int a;\n\n\n  /* c */ public int y(int d) { a(); }",
        &[
            "7:3 EmptyLineSeparator",
            "7:11 EmptyLineSeparator",
            "7:18 EmptyLineSeparator",
            "7:22 EmptyLineSeparator",
            "7:23 EmptyLineSeparator",
            "7:24 EmptyLineSeparator",
            "7:29 EmptyLineSeparator",
            "7:31 EmptyLineSeparator",
        ],
    );
    member(
        "int z() {}\n\n  @A\n\n\n  int a() {}",
        &["6:3 EmptyLineSeparator"],
    );
    member("int z() {}\n  /* b\n\n  */\n  int y() {}", &[]);
    statement(
        "class A {}\n    a.b(c);\n    class D {}\n    e = f;",
        &["6:8 EmptyLineSeparator", "8:7 EmptyLineSeparator"],
    );
    statement("new A() {\n      int b;\n      int c() {}\n    };", &[]);
    statement(
        "int z;\n\n\n    // c\n    final int b;",
        &["8:5 EmptyLineSeparator"],
    );
    file(
        "import a.B;\nvoid main() {}\nint c;\nint d;\nclass X {}",
        &[
            "2:1 EmptyLineSeparator",
            "3:1 EmptyLineSeparator",
            "5:1 EmptyLineSeparator",
        ],
    );
    member(
        "X() {\n    class A {}\n    super();\n  }",
        &["6:5 EmptyLineSeparator"],
    );
    member(
        "int a; // b\n  // c\n\n  static {}",
        &["7:3 EmptyLineSeparator"],
    );
    member(
        "int z;\n\n\n  int a; // c\n  int b, d;",
        &["7:3 EmptyLineSeparator", "8:3 EmptyLineSeparator"],
    );
    member("int a, b\n\n  ;\n  void c() {}", &[]);
    member(
        "int a() {}\n\n  A\n\n\n  <B> b() {}",
        &["6:3 EmptyLineSeparator"],
    );
    member(
        "int a() {}\n\n  int\n\n\n  // c\n  [] b() {}",
        &[
            "6:3 EmptyLineSeparator",
            "10:3 ArrayBracketNoWhitespace",
            "10:3 SeparatorWrapArrayDeclarator",
        ],
    );
    file(
        "package a;\r\n\r\nclass X {\r\n  int a; // b\r\n  // c\r\n\r\n  static {}\r\n}",
        &["7:3 EmptyLineSeparator"],
    );
}

#[test]
fn package_info() {
    let name = "package-info.java";
    named(name, "/** c */\npackage a;\n", &[]);
    named(name, "@A\npackage a;\n", &[]);
    named(name, "/* c */\npackage a;\n", &["2:1 EmptyLineSeparator"]);
    named(name, "@A\n\n\npackage a;\n", &["4:1 EmptyLineSeparator"]);
}

#[test]
fn only_a_comment() {
    let source = "/*\nTODO\n\npackage a;\n*/\n";
    assert_eq!(checkstyle::check("X.java", source).expect(source), []);
}

#[test]
fn long_chains() {
    let sum = " +\n        \"\"\"\n        c\n        \"\"\"".repeat(50_000);
    let source = format!("class X {{\n  Object a = b{sum};\n}}\n");
    let found = checkstyle::check("X.java", &source).expect("sum");
    let count = |rule: &str| found.iter().filter(|finding| finding.rule == rule).count();
    assert_eq!(count("OperatorWrapNL"), 50_000);
    assert_eq!(count("TextBlockGoogleStyleFormatting"), 0);
}
