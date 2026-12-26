use rasp_cfamily::style::{FormatStyle, LanguageKind};
use rasp_cfamily::verify::first_difference;

#[cfg(test)]
fn style(config: &str) -> FormatStyle {
    let mut style = rasp_cfamily::presets::llvm_style(LanguageKind::Cpp);
    rasp_cfamily::config::parse_configuration(config.as_bytes(), "", &mut style, false, false)
        .unwrap();
    style
}

fn same(config: &str, before: &str, after: &str) {
    assert_eq!(
        first_difference(&style(config), before, after),
        None,
        "{before:?} to {after:?} with {config}"
    );
}

fn differs(config: &str, before: &str, after: &str) {
    assert!(
        first_difference(&style(config), before, after).is_some(),
        "{before:?} to {after:?} with {config}"
    );
}

#[test]
fn strings_keep_their_prefix_and_their_bytes() {
    let config = "BreakStringLiterals: true";
    same(config, "a = \"bc\";", "a = \"b\"\n\"c\";");
    differs(config, "a = L\"bc\";", "a = \"bc\";");
    differs(config, "a = u8\"b\";", "a = \"b\";");
    differs(config, "a = \"\\x1\" \"2\";", "a = \"\\x12\";");
    differs(config, "a = \"b c\";", "a = \"bc\";");
    differs(config, "a = \"b\"_s;", "a = \"b\";");
    differs(config, "a = R\"(b  c)\";", "a = R\"(b c)\";");
    differs(config, "a = 'b';", "a = 'c';");
}

#[test]
fn angle_brackets_are_only_split_in_templates() {
    same("Standard: Cpp03", "a<b<c>> d;", "a<b<c> > d;");
    differs("Standard: Cpp03", "a = b >> c;", "a = b > > c;");
    differs("Standard: Cpp03", "a = b << c;", "a = b < < c;");
}

#[test]
fn comments_keep_their_words() {
    let config = "ReflowComments: Always";
    same(config, "// a b\n", "// a\n// b\n");
    differs(config, "// a b\n", "// a\n");
    differs(config, "// a b\n", "// ab\n");
    differs(config, "// a\nint b;", "int b;");
    differs(config, "// a\nint b;", "int b; // c");
    differs(config, "/// a\n", "// a\n");
    differs(config, "int a; // b\nint c;", "int a; // b int c;");
    differs(
        config,
        "namespace a {\n} // TODO: b\n",
        "namespace a {\n} // namespace a\n",
    );
    same(
        config,
        "namespace a {\n} // namespace b\n",
        "namespace a {\n} // namespace a\n",
    );
}

#[test]
fn semicolons_are_only_dropped_after_bodies() {
    let config = "RemoveSemicolon: true";
    same(config, "void f() {};", "void f() {}");
    differs(config, "struct a {};", "struct a {}");
    differs(config, "a();", "a()");
    differs("RemoveSemicolon: false", "void f() {};", "void f() {}");
}

#[test]
fn braces_follow_the_statements() {
    let config = "InsertBraces: true";
    same(config, "if (a) b(); c();", "if (a) { b(); } c();");
    differs(config, "if (a) b(); c();", "if (a) { b(); c(); }");
    differs(
        config,
        "if (a) if (b) c(); else d();",
        "if (a) { if (b) c(); } else d();",
    );
    differs(config, "{ int a; } int b;", "{ int a; int b; }");
    let config = "RemoveBracesLLVM: true";
    same(config, "if (a) { b(); } c();", "if (a) b(); c();");
    differs(config, "if (a) { b(); c(); }", "if (a) b(); c();");
    differs(config, "while (a) { b(); }", "while (a);  b();");
}

#[test]
fn parentheses_are_only_dropped_where_they_do_nothing() {
    let config = "RemoveParentheses: ReturnStatement";
    same(config, "int f() { return (a); }", "int f() { return a; }");
    differs(config, "a = (b + c) * d;", "a = b + c * d;");
    differs(config, "decltype((a)) b;", "decltype(a) b;");
    differs(config, "f((a, b));", "f(a, b);");
    differs("RemoveParentheses: Leave", "return (a);", "return a;");
}

#[test]
fn qualifiers_stay_in_their_declaration() {
    let config = "QualifierAlignment: Right";
    same(config, "const int a;", "int const a;");
    same(config, "void f(const int &a);", "void f(int const &a);");
    differs(config, "const int *a;", "int *const a;");
    differs(config, "f(const int a, int b);", "f(int a, const int b);");
    differs(config, "const int a; int b;", "int a; const int b;");
    differs("QualifierAlignment: Leave", "const int a;", "int const a;");
}

#[test]
fn trailing_commas_are_only_allowed_where_they_mean_nothing() {
    differs("ColumnLimit: 80", "enum a { b, c };", "enum a { b, c, };");
    same(
        "EnumTrailingComma: Insert",
        "enum a { b, c };",
        "enum a { b, c, };",
    );
    differs("EnumTrailingComma: Insert", "f(b, c);", "f(b, c,);");
}

#[test]
fn sorted_lines_hold_the_same_lines() {
    let config = "SortIncludes: CaseSensitive";
    same(
        config,
        "#include \"b\"\n#include \"a\"\n",
        "#include \"a\"\n#include \"b\"\n",
    );
    differs(
        config,
        "#include \"b\"\n#include \"a\"\n",
        "#include \"a\"\n#include \"c\"\n",
    );
    differs(
        config,
        "#include \"b\"\n#define A\n",
        "#define A\n#include \"b\"\n",
    );
    differs(
        config,
        "#include \"b\"\n#include \"a\"\n",
        "#include \"a\"\n",
    );
}

#[test]
fn directives_keep_their_line() {
    differs("ColumnLimit: 80", "#define A b\nc;", "#define A b c;");
    differs("ColumnLimit: 80", "#define A b \\\nc;", "#define A b\nc;");
    differs("ColumnLimit: 80", "#define A(b) c", "#define A (b) c");
}

#[test]
fn braces_stay_balanced_in_every_condition() {
    let config = "InsertBraces: true";
    let before = "if (a)\nif (b)\n#if X\nc();\n#else\nd();\n#endif\ne();\n";
    differs(
        config,
        before,
        "if (a) {\nif (b)\n#if X\nc();\n}\n#else\nd();\n#endif\ne();\n",
    );
    same(
        config,
        before,
        "if (a)\nif (b)\n#if X\n{\nc();\n}\n#else\nd();\n#endif\ne();\n",
    );
}

#[test]
fn names_that_are_joined_stay() {
    let config = "IntegerLiteralSeparator: {Decimal: 3}";
    let paste = "#define REG(n) reg_##n\n";
    differs(
        config,
        &format!("{paste}int REG(10000);"),
        &format!("{paste}int REG(10'000);"),
    );
    same(
        config,
        &format!("{paste}int a = 10000;"),
        &format!("{paste}int a = 10'000;"),
    );
}

#[test]
fn qualifiers_stay_on_their_side_of_a_pointer_macro() {
    let config = "QualifierAlignment: Left";
    differs(
        config,
        "#define ptr int *\nptr const p;",
        "#define ptr int *\nconst ptr p;",
    );
    same(
        config,
        "#define u32 unsigned\nu32 const p;",
        "#define u32 unsigned\nconst u32 p;",
    );
}

#[test]
fn an_else_belongs_to_the_same_if_in_every_branch() {
    let config = "InsertBraces: true";
    let start = "if (a)\nif (b) {\nc();\n#ifdef X\n} else {\nd();\n#endif\n}\nelse\ne();\n";
    differs(
        config,
        start,
        "if (a) {\nif (b) {\nc();\n#ifdef X\n} else {\nd();\n#endif\n}\n} else\ne();\n",
    );
    same(
        config,
        start,
        "if (a)\nif (b) {\nc();\n#ifdef X\n} else {\nd();\n#endif\n}\nelse {\ne();\n}\n",
    );
}

#[test]
fn numbers_beside_a_paste_and_of_line_directives_are_compared_as_written() {
    let config = "IntegerLiteralSeparator: {Decimal: 3}";
    differs(config, "#define V(x) x##10000", "#define V(x) x##10'000");
    differs(config, "#line 10000\n", "#line 10'000\n");
    same(
        config,
        "#line 10000\na = 10000;",
        "#line 10000\na = 10'000;",
    );
}

#[test]
fn comments_beside_parentheses_do_not_hide_a_second_pair() {
    let config = "RemoveParentheses: MultipleParentheses";
    same(
        config,
        "if (/* a */ ((a)) /* b */) c();",
        "if (/* a */ (a) /* b */) c();",
    );
    same(config, "f(/* a */ (a), b);", "f(/* a */ a, b);");
    differs(
        config,
        "if (/* a */ (a) || b) c();",
        "if (/* a */ a) || b) c();",
    );
}

#[test]
fn a_declaration_may_gain_braces_and_not_lose_them() {
    let config = "InsertBraces: true\nRemoveBracesLLVM: true";
    let mut in_c = style(config);
    in_c.may_be_c = true;
    let (before, after) = ("if (a) { int x = 1; }", "if (a) int x = 1;");
    assert!(first_difference(&in_c, before, after).is_some());
    assert_eq!(first_difference(&in_c, after, before), None);
    same(config, before, after);
    same(config, "if (a) int x = 1;", "if (a) { int x = 1; }");
    same(config, "if (a) { x = 1; }", "if (a) x = 1;");
}

#[test]
fn a_string_without_a_prefix_can_be_split_after_one_with_a_prefix() {
    let config = "BreakStringLiterals: true";
    same(config, "a = L\"b\" \"cd\";", "a = L\"b\" \"c\" \"d\";");
    differs(config, "a = L\"b\" \"cd\";", "a = L\"bcd\";");
    differs(config, "a = L\"b\" \"cd\";", "a = L\"b\" L\"cd\";");
}

#[test]
fn a_semicolon_in_front_of_an_else_is_never_a_part_of_the_body() {
    differs(
        "RemoveBracesLLVM: true",
        "if (a) { while (b) { h(); }; } else { y(); }",
        "if (a) while (b) { h(); }; else { y(); }",
    );
}

#[test]
fn a_comment_in_front_of_a_parenthesis_makes_no_macro_with_parameters() {
    same(
        "",
        "#define NOOP    /*EMPTY*/(void)0\n",
        "#define NOOP /*EMPTY*/ (void)0\n",
    );
    differs("", "#define F(a) 0\n", "#define F (a) 0\n");
}
