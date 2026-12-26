mod common;

use common::{becomes, formatted, stays};
use rasp_cfamily::budget::Limits;
use std::fmt::Write as _;
use std::time::Instant;

#[test]
fn a_declaration_keeps_its_braces() {
    becomes(
        "RemoveBracesLLVM: true\n",
        "x.c",
        "void f(int a) {\n  if (a) {\n    int x = f(1);\n  }\n}\n",
        "void f(int a) {\n  if (a) {\n    int x = f(1);\n  }\n}\n",
    );
    becomes(
        "RemoveBracesLLVM: true\n",
        "x.c",
        "void f(int a) {\n  if (a) {\n    static int x;\n  }\n}\n",
        "void f(int a) {\n  if (a) {\n    static int x;\n  }\n}\n",
    );
    becomes(
        "RemoveBracesLLVM: true\n",
        "x.c",
        "void f(int a) {\n  if (a) {\n    foo_t *x = f(1);\n  }\n}\n",
        "void f(int a) {\n  if (a) {\n    foo_t *x = f(1);\n  }\n}\n",
    );
    becomes(
        "RemoveBracesLLVM: true\n",
        "x.c",
        "void f(int a) {\n  if (a) {\n    struct s x;\n  }\n}\n",
        "void f(int a) {\n  if (a) {\n    struct s x;\n  }\n}\n",
    );
    becomes(
        "RemoveBracesLLVM: true\n",
        "x.c",
        "void f(int a) {\n  if (a) {\n    foo_t x[2];\n  }\n}\n",
        "void f(int a) {\n  if (a) {\n    foo_t x[2];\n  }\n}\n",
    );
    becomes(
        "RemoveBracesLLVM: true\n",
        "x.c",
        "void f(int a) {\n  if (a) {\n    int (*x)(void) = g;\n  }\n}\n",
        "void f(int a) {\n  if (a) {\n    int (*x)(void) = g;\n  }\n}\n",
    );
    becomes(
        "RemoveBracesLLVM: true\n",
        "x.c",
        "void f(int a) {\n  while (a) {\n    a = b * c;\n  }\n}\n",
        "void f(int a) {\n  while (a)\n    a = b * c;\n}\n",
    );
}

#[test]
fn a_qualifier_of_a_pointer_stays_behind_a_macro() {
    becomes(
        "QualifierAlignment: Right\n",
        "x.cpp",
        "#define FAR\nvoid f(char * * FAR * const x);\n",
        "#define FAR\nvoid f(char * * FAR * const x);\n",
    );
    becomes(
        "QualifierAlignment: Left\n",
        "x.cpp",
        "#define FAR\nvoid f(char * * FAR * const x);\n",
        "#define FAR\nvoid f(char * * FAR * const x);\n",
    );
}

#[test]
fn literals_of_a_newer_standard_stay_in_one_piece() {
    becomes(
        "Standard: c++03\n",
        "x.cpp",
        "auto a = u8\"d\", b = U\"x\", c = u'x', d = u8R\"(a  +b)\", e = \"a\"_s;\nint f = 1'000'000;\n",
        "auto a = u8\"d\", b = U\"x\", c = u'x', d = u8R\"(a  +b)\", e = \"a\"_s;\nint f = 1'000'000;\n",
    );
}

#[test]
fn arguments_of_a_macro_keep_their_parentheses_in_nested_blocks() {
    becomes(
        "RemoveParentheses: ReturnStatement\n",
        "x.cpp",
        "void f() {\n  CHECK([](int x) { return (x > 0); });\n  EXPECT_DEATH({ return (a); }, \"x\");\n}\n",
        "void f() {\n  CHECK([](int x) { return (x > 0); });\n  EXPECT_DEATH({ return (a); }, \"x\");\n}\n",
    );
    becomes(
        "RemoveParentheses: MultipleParentheses\n",
        "x.cpp",
        "void f() {\n  T_X([&] { g((a)); });\n}\n",
        "void f() {\n  T_X([&] { g((a)); });\n}\n",
    );
    becomes(
        "RemoveParentheses: MultipleParentheses\n",
        "x.cpp",
        "#define dt decltype\ndt((x)) y = x;\n",
        "#define dt decltype\ndt((x)) y = x;\n",
    );
    becomes(
        "RemoveParentheses: MultipleParentheses\n",
        "x.cpp",
        "void f() {\n  g((a));\n  h();\n}\n",
        "void f() {\n  g(a);\n  h();\n}\n",
    );
}

#[test]
fn quoted_text_keeps_its_parentheses() {
    let options = "RemoveParentheses: MultipleParentheses\n";
    let define = "#define str(x) #x\n#define apply(x) x\n";
    for (code, wanted) in [
        (
            "int y = f(((int)sizeof(apply(str, x))));\n",
            "int y = f(((int)sizeof(apply(str, x))));\n",
        ),
        ("int y = f(((b)));\n", "int y = f(b);\n"),
    ] {
        becomes(
            options,
            "x.cpp",
            &[define, code].concat(),
            &[define, wanted].concat(),
        );
    }
}

#[test]
fn strings_after_a_prefixed_one_can_be_split() {
    becomes(
        "",
        "x.cpp",
        "const wchar_t *s = L\"short\" \"this narrow text is long enough to be split by clang-format into two pieces of text\";\n",
        "const wchar_t *s = L\"short\"\n                   \"this narrow text is long enough to be split by \"\n                   \"clang-format into two pieces of text\";\n",
    );
}

#[test]
fn a_stray_semicolon_after_a_body_is_no_reason_to_stop() {
    becomes(
        "InsertBraces: true\n",
        "x.cpp",
        "void f() {\n  if (x)\n    if (c)\n      f(1);\n  ;\n}\n",
        "void f() {\n  if (x)\n    if (c)\n      f(1);\n  ;\n}\n",
    );
    becomes(
        "RemoveBracesLLVM: true\nRemoveSemicolon: true\n",
        "x.cpp",
        "void f() {\n  if (a) {\n    g();\n  };\n}\n",
        "void f() {\n  if (a) {\n    g();\n  };\n}\n",
    );
    becomes(
        "RemoveBracesLLVM: true\n",
        "x.cpp",
        "void f() {\n  if (a) { while (b) { f(); } };\n}\n",
        "void f() {\n  if (a) {\n    while (b)\n      f();\n  };\n}\n",
    );
}

#[test]
fn a_space_that_keeps_a_comment_plain_stays() {
    becomes(
        "SpacesInLineCommentPrefix: {Minimum: 0, Maximum: 0}\n",
        "x.cpp",
        "// ::testing::x\n// :a\n//   ! foo\n// b\nint a;\n///  <x\nint b;\n",
        "// ::testing::x\n// :a\n// ! foo\n//b\nint a;\n/// <x\nint b;\n",
    );
}

#[test]
fn commas_stay_in_front_of_another_branch() {
    becomes(
        "EnumTrailingComma: Remove\n",
        "x.cpp",
        "enum class E {\n#if A\n  a = 1,\n#else\n  a = 2\n#endif\n};\n",
        "enum class E {\n#if A\n  a = 1,\n#else\n  a = 2\n#endif\n};\n",
    );
    becomes(
        "EnumTrailingComma: Remove\n",
        "x.cpp",
        "enum class E { a, b /* c */, /* d */ };\n",
        "enum class E { a, b /* c */ /* d */ };\n",
    );
}

#[test]
fn a_long_comment_never_turns_into_a_documentation_comment() {
    for length in 40..90 {
        let code = format!(
            "//(see {} !foo /bar :baz end\nint a;\n",
            "a ".repeat(length / 2)
        );
        for shift in ["", "b", "bb"] {
            let code = code.replacen("see", &format!("see{shift}"), 1);
            let out = formatted("BasedOnStyle: LLVM\n", "x.cpp", &code, Limits::default());
            let text = out.unwrap_or_default();
            assert!(
                !text.is_empty()
                    && !text.contains("\n//!")
                    && !text.contains("\n///")
                    && !text.contains("\n//:")
            );
        }
    }
}

#[test]
fn a_block_beside_a_semicolon_is_two_statements() {
    let options = "RemoveBracesLLVM: true\n";
    let code = "void g() {\n  while (a) {\n    { h(); }\n    ;\n  }\n}\n";
    let wanted = "void g() {\n  while (a) {\n    {\n      h();\n    };\n  }\n}\n";
    becomes(options, "x.cpp", code, wanted);
}

#[test]
fn a_macro_on_the_line_before_a_call_is_no_reason_to_stop() {
    let options = "RemoveParentheses: ReturnStatement\n";
    let code = "void g() {\n  IFX(arr[1])\n  f(((1 == h(b))));\n}\n";
    let wanted = "void g() {\n  IFX(arr[1])\n  f((1 == h(b)));\n}\n";
    becomes(options, "x.cpp", code, wanted);
}

#[test]
fn a_macro_above_a_function_is_no_reason_to_keep_its_semicolon() {
    for definition in ["A(x) return (x)", "A return", "A =", "A(x) x", "A struct"] {
        let code = |end| format!("#define {definition}\nint f(int a) {{ return 1; }}{end}\n");
        becomes("RemoveSemicolon: true\n", "x.cpp", &code(";"), &code(""));
    }
    let code = "auto f =\n#include \"g.inc\"\n    [](int a) { return 1; };\n";
    becomes("RemoveSemicolon: true\n", "x.cpp", code, code);
}

#[test]
fn braces_behind_a_directive_stay() {
    let config = "BreakBeforeBraces: Allman\nRemoveBracesLLVM: true\n";
    let code = "void f()\n{\n#define A\n  if (a)\n  {\n    b();\n  }\n}\n";
    let wanted = "void f()\n{\n#define A\n  if (a)\n    b();\n}\n";
    becomes(config, "x.cpp", code, wanted);
    for style in ["LLVM", "Microsoft"] {
        let config = format!("BasedOnStyle: {style}\nRemoveBracesLLVM: true\nIndentWidth: 4\n");
        for header in ["if (c)", "while (c)", "else"] {
            let code = format!(
                "if (a)\n    b();\n#ifdef Q \\\n  // d\n{header}\n#endif // Q\n{{\n    y = 1;\n}}\n"
            );
            let out = formatted(&config, "x.cpp", &code, Limits::default());
            assert!(
                out.as_ref()
                    .is_ok_and(|text| text.contains("\n{\n    y = 1;\n}")),
                "{out:?}"
            );
        }
    }
}

#[test]
fn an_else_never_loses_its_if_to_a_stray_semicolon() {
    let options = "BasedOnStyle: LLVM\nRemoveBracesLLVM: true\n";
    for body in [
        "while (b) { h(); }",
        "for (;;) { h(); }",
        "switch (b) { case 1: h(); }",
        "if (b) { h(); } else { i(); }",
        "try { h(); } catch (...) { h(); }",
        "asm { x }",
        "foreach (x, y) { h(); }",
        "{ h(); }",
    ] {
        let code = format!(
            "void g() {{\n  if (a) {{ {body}; }} else if (c) {{ {body}; }} else {{ y(); }}\n}}\n"
        );
        let out = formatted(options, "x.cpp", &code, Limits::default());
        assert!(
            out.as_ref().is_ok_and(|text| text.contains("if (a) {\n")
                && text.contains("} else if (c) {\n")
                && text.contains("} else {\n")),
            "{body}: {out:?}"
        );
    }
}

#[test]
fn declarations_of_every_shape_keep_their_braces() {
    let options = "RemoveBracesLLVM: true\n";
    let braced = |body: &str| format!("void g() {{\n  if (a) {{\n    {body}\n  }}\n}}\n");
    let bare = |body: &str| format!("void g() {{\n  if (a)\n    {body}\n}}\n");
    for body in [
        "foo_t *x __attribute__((unused)) = f();",
        "foo_t(*x)[3] = g();",
        "foo_t (*x[3])(void);",
        "foo_t *__restrict x = f();",
        "[[maybe_unused]] int x = f();",
        "__declspec(align(16)) int x;",
        "typeof(x) y = x;",
    ] {
        becomes(options, "x.c", &braced(body), &braced(body));
    }
    for body in ["__weak typeof(self) w = s;", "NSArray<NSString *> *a = x;"] {
        becomes(options, "x.m", &braced(body), &braced(body));
    }
    for body in [
        "f(x)->y = 1;",
        "f(*x);",
        "x[1] = 2;",
        "*x = 1;",
        "(void)x;",
        "f(a)(b);",
    ] {
        becomes(options, "x.c", &braced(body), &bare(body));
    }
    becomes(
        options,
        "x.m",
        &braced("[[Foo bar] baz];"),
        &bare("[[Foo bar] baz];"),
    );
}

#[test]
fn operators_and_characters_of_a_newer_standard_stay_whole() {
    becomes(
        "Standard: c++11\n",
        "x.cpp",
        "auto y = a <=> b;\nauto x = u8'a';\n",
        "auto y = a <=> b;\nauto x = u8'a';\n",
    );
}

#[test]
fn attribute_macros_keep_both_pairs_of_parentheses() {
    becomes(
        "RemoveParentheses: MultipleParentheses\n",
        "x.cpp",
        "int f(const char *s) Py_GCC_ATTRIBUTE((format(printf, 1, 2)));\n",
        "int f(const char *s) Py_GCC_ATTRIBUTE((format(printf, 1, 2)));\n",
    );
    becomes(
        "RemoveParentheses: MultipleParentheses\n",
        "x.cpp",
        "__typeof__((*p)) z;\n",
        "__typeof__((*p)) z;\n",
    );
}

#[test]
fn a_comparison_in_a_condition_is_no_template_bracket() {
    becomes(
        "",
        "x.cpp",
        "A<\n#if X > 2\n    B,\n#endif\n    C<D> > x;\n",
        "A<\n#if X > 2\n    B,\n#endif\n    C<D>>\n    x;\n",
    );
}

#[test]
fn the_same_include_in_two_branches_keeps_both_comments() {
    becomes(
        "",
        "x.cpp",
        "#if A\n#include <limits.h> // L\nint x;\n#else\n#include <limits.h> // L\n#include <intrin.h> // B\n#endif\n",
        "#if A\n#include <limits.h> // L\nint x;\n#else\n#include <intrin.h> // B\n#include <limits.h> // L\n#endif\n",
    );
}

#[test]
fn a_comment_is_never_pulled_into_a_directive() {
    becomes(
        "",
        "x.cpp",
        "void f()\n{ // this comment is longer than the eighty columns that are allowed in a line of code\n#ifdef X\n  // fixup for\n  b();\n#endif\n}\n",
        "void f() { // this comment is longer than the eighty columns that are allowed in\n           // a line of code\n#ifdef X\n           // fixup for\n  b();\n#endif\n}\n",
    );
}

#[test]
fn a_namespace_in_one_branch_leaves_the_outer_one_open() {
    becomes(
        "",
        "x.cpp",
        "namespace std _V(default) {\n#if X\n#elif Y\nnamespace tr1 {\n#else\n#error a\n#endif\nint x;\n#if Y\n}\n#endif\n}\n",
        "namespace std _V(default) {\n#if X\n#elif Y\nnamespace tr1 {\n#else\n#error a\n#endif\nint x;\n#if Y\n}\n#endif\n} // namespace std _V(default)\n",
    );
}

#[test]
fn a_semicolon_behind_a_macro_stays_with_every_brace_style() {
    becomes(
        "RemoveSemicolon: true\n",
        "x.cpp",
        "TEST(a, b) { f(); };\nPYBIND11_MODULE(a, m) { f(); };\n",
        "TEST(a, b) { f(); };\nPYBIND11_MODULE(a, m) { f(); };\n",
    );
    becomes(
        "RemoveSemicolon: true\nBreakBeforeBraces: Allman\n",
        "x.cpp",
        "TEST(a, b) { f(); };\nPYBIND11_MODULE(a, m) { f(); };\n",
        "TEST(a, b) { f(); };\nPYBIND11_MODULE(a, m) { f(); };\n",
    );
    becomes(
        "RemoveSemicolon: true\nBreakBeforeBraces: Allman\n",
        "x.cpp",
        "ALIGNED16(class) X { int a; };\n",
        "ALIGNED16(class) X { int a; };\n",
    );
    becomes(
        "RemoveSemicolon: true\nBreakBeforeBraces: Allman\n",
        "x.cpp",
        "int f() { return 1; };\nint x;\n",
        "int f() { return 1; }\nint x;\n",
    );
}

#[test]
fn assembly_is_no_declaration() {
    becomes(
        "RemoveBracesLLVM: true\nQualifierAlignment: Left\n",
        "x.c",
        "void f(int a) {\n  if (a) { asm volatile(\"nop\"); }\n}\n",
        "void f(int a) {\n  if (a)\n    asm volatile(\"nop\");\n}\n",
    );
}

#[test]
fn a_statement_with_an_attribute_gets_no_braces() {
    becomes(
        "InsertBraces: true\n",
        "x.cpp",
        "void f(int a) {\n  if (a) [[gnu::cold]] b();\n  if (a) [[__likely__]] b();\n}\n",
        "void f(int a) {\n  if (a) [[gnu::cold]]\n    b();\n  if (a) [[__likely__]] {\n    b();\n  }\n}\n",
    );
}

#[test]
fn a_comment_after_a_nested_block_does_not_hide_its_brace() {
    becomes(
        "RemoveBracesLLVM: true\n",
        "x.cpp",
        "void f(int a) {\n  while (a) { { b(); } // c\n  }\n}\n",
        "void f(int a) {\n  while (a) {\n    {\n      b();\n    } // c\n  }\n}\n",
    );
}

#[test]
fn a_comma_is_never_added_to_a_directive() {
    becomes(
        "EnumTrailingComma: Insert\nBreakBeforeBraces: Allman\n",
        "x.cpp",
        "enum E {\n  a,\n#if X\n  b\n#endif\n};\n",
        "enum E\n{\n  a,\n#if X\n  b,\n#endif\n};\n",
    );
}

#[test]
fn a_tab_before_a_long_comment_does_not_make_a_documentation_comment() {
    becomes(
        "",
        "x.cpp",
        "int a; //\txxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx !b\n",
        "int a; //\txxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx !b\n",
    );
}

#[test]
fn every_spelling_of_decltype_keeps_its_parentheses() {
    becomes(
        "RemoveParentheses: MultipleParentheses\n",
        "x.cpp",
        "int x;\n__decltype((x)) y = x;\n",
        "int x;\n__decltype((x)) y = x;\n",
    );
    becomes(
        "RemoveParentheses: ReturnStatement\n",
        "x.cpp",
        "int x;\nauto f = []() -> decltype(auto) { return (x); };\n",
        "int x;\nauto f = []() -> decltype(auto) { return (x); };\n",
    );
    becomes(
        "RemoveParentheses: ReturnStatement\n",
        "x.cpp",
        "int x;\nauto f = []() -> __decltype(auto) { return (x); };\n",
        "int x;\nauto f = []() -> __decltype(auto) { return (x); };\n",
    );
}

#[test]
fn a_hint_beside_another_attribute_gets_no_braces() {
    becomes(
        "InsertBraces: true\n",
        "x.cpp",
        "int f(int a) {\n  if (a) [[likely, clang::musttail]] return f(1);\n  return 0;\n}\n",
        "int f(int a) {\n  if (a) [[likely, clang::musttail]]\n    return f(1);\n  return 0;\n}\n",
    );
    becomes(
        "InsertBraces: true\n",
        "x.cpp",
        "void f(int a) {\n  if (a) [[likely]] [[gnu::cold]] b();\n}\n",
        "void f(int a) {\n  if (a) [[likely]]\n    [[gnu::cold]] b();\n}\n",
    );
    becomes(
        "InsertBraces: true\n",
        "x.cpp",
        "void f(int a) {\n  do [[likely]] { h(); } while (a);\n}\n",
        "void f(int a) {\n  do\n    [[likely]] { h(); }\n  while (a);\n}\n",
    );
}

#[test]
fn braces_behind_an_attribute_stay_when_it_would_change_its_target() {
    becomes(
        "RemoveBracesLLVM: true\n",
        "x.cpp",
        "void f(int a) {\n  if (a) [[gnu::cold]] {\n    h();\n  }\n}\n",
        "void f(int a) {\n  if (a) [[gnu::cold]] {\n    h();\n  }\n}\n",
    );
    becomes(
        "RemoveBracesLLVM: true\n",
        "x.cpp",
        "void f(int a) {\n  if (a) [[likely]] {\n    int x = p(1);\n  }\n}\n",
        "void f(int a) {\n  if (a) [[likely]] {\n    int x = p(1);\n  }\n}\n",
    );
    becomes(
        "RemoveBracesLLVM: true\n",
        "x.cpp",
        "void f(int a) {\n  if (a) [[likely]] { h(); }\n}\n",
        "void f(int a) {\n  if (a) [[likely]]\n    h();\n}\n",
    );
}

#[test]
fn a_macro_that_quotes_does_not_hide_a_template_bracket() {
    becomes(
        "",
        "x.cpp",
        "A<\n#define S(x) (x > #x\n    B, C<D> > x;\n",
        "A<\n#define S(x) (x > #x\n    B, C<D>>\n    x;\n",
    );
}

#[test]
fn a_semicolon_beside_a_directive_stays() {
    becomes(
        "RemoveSemicolon: true\n",
        "x.cpp",
        "void f() {\n  g();\n}\n#if X\n;\n#endif\nint x;\n",
        "void f() {\n  g();\n}\n#if X\n;\n#endif\nint x;\n",
    );
    becomes(
        "RemoveSemicolon: true\n",
        "x.cpp",
        "void f0() {}\n#if X\nvoid f() {\n  g();\n}\n#endif\n;\nint x;\n",
        "void f0() {}\n#if X\nvoid f() {\n  g();\n}\n#endif\n;\nint x;\n",
    );
    becomes(
        "RemoveSemicolon: true\nBreakBeforeBraces: Allman\n",
        "x.cpp",
        "TEST(a, b)\n#if defined(X)\n{\n  f();\n};\n#endif\nint x;\n",
        "TEST(a, b)\n#if defined(X)\n{\n  f();\n};\n#endif\nint x;\n",
    );
}

#[test]
fn a_comment_before_a_directive_does_not_hide_it() {
    becomes(
        "EnumTrailingComma: Insert\nBreakBeforeBraces: Allman\n",
        "x.cpp",
        "enum E {\n  a,\n#if X\n  b\n/* c */ #endif\n};\n",
        "enum E\n{\n  a,\n#if X\n  b,\n/* c */ #endif\n};\n",
    );
}

#[test]
fn an_else_and_its_body_stay_two_words() {
    becomes(
        "RemoveBracesLLVM: true\n",
        "x.cpp",
        "int f(int n) {\n  if (n){return 1;}else{return 2;}\n}\n",
        "int f(int n) {\n  if (n)\n    return 1;\n  else\n    return 2;\n}\n",
    );
}

#[test]
fn a_value_in_a_branch_keeps_the_comma_before_it() {
    becomes(
        "EnumTrailingComma: Remove\n",
        "x.cpp",
        "enum E {\n  A,\n#ifdef Z\n  C\n#endif\n};\n#if X\nint a;\n#else\nint b;\n#endif\n",
        "enum E {\n  A,\n#ifdef Z\n  C\n#endif\n};\n#if X\nint a;\n#else\nint b;\n#endif\n",
    );
    becomes(
        "EnumTrailingComma: Insert\n",
        "x.cpp",
        "enum E {\n  B\n#ifdef Z\n  , C\n#endif\n};\n#if X\nint a;\n#else\nint b;\n#endif\n",
        "enum E {\n  B\n#ifdef Z\n  ,\n  C,\n#endif\n};\n#if X\nint a;\n#else\nint b;\n#endif\n",
    );
    becomes(
        "EnumTrailingComma: Insert\n",
        "x.cpp",
        "enum E {\n  B\n#ifdef Z\n  = 1\n#endif\n};\n#if X\nint a;\n#else\nint b;\n#endif\n",
        "enum E {\n  B\n#ifdef Z\n  = 1,\n#endif\n};\n#if X\nint a;\n#else\nint b;\n#endif\n",
    );
    becomes(
        "EnumTrailingComma: Remove\n",
        "x.cpp",
        "enum E {\n  A,\n/* a\n b */\n#define Q \\\n  1\n};\n",
        "enum E {\n  A\n/* a\n b */\n#define Q 1\n};\n",
    );
}

#[test]
fn a_class_behind_a_macro_with_a_base_keeps_its_semicolon() {
    becomes(
        "RemoveSemicolon: true\n",
        "x.cpp",
        "DECL(Foo) : public Base<int>, Q { int g(); };\nint z;\n",
        "DECL(Foo) : public Base<int>, Q { int g(); };\nint z;\n",
    );
    becomes(
        "RemoveSemicolon: true\n",
        "x.cpp",
        "Foo::Foo(int a) : b(a ? 1 : 2) { g(); };\nint z;\n",
        "Foo::Foo(int a) : b(a ? 1 : 2) { g(); }\nint z;\n",
    );
}

#[test]
fn a_comment_before_the_end_of_a_namespace_stays_apart() {
    becomes(
        "",
        "x.cpp",
        "namespace a {\nint x;\nint y;\n/* end of a */ }\n",
        "namespace a {\nint x;\nint y;\n/* end of a */ } // namespace a\n",
    );
}

#[test]
fn statements_that_end_without_a_block_lose_their_braces() {
    becomes(
        "RemoveBracesLLVM: true\nRemoveSemicolon: true\n",
        "x.cpp",
        "g f() {\n  if (n) g(); else { co_yield {1}; } b();\n}\n",
        "g f() {\n  if (n)\n    g();\n  else\n    co_yield {1};\n  b();\n}\n",
    );
    becomes(
        "RemoveBracesLLVM: true\n",
        "x.cpp",
        "void f() {\n  if (n) { using ::g; } if (n) { b(); }\n}\n",
        "void f() {\n  if (n)\n    using ::g;\n  if (n)\n    b();\n}\n",
    );
}

#[test]
fn comments_that_become_neighbours_are_no_change() {
    becomes(
        "RemoveParentheses: ReturnStatement\n",
        "x.cpp",
        "int f() {\n  return /*o*/ (/*p*/ 1);\n}\n",
        "int f() { return /*o*/ /*p*/ 1; }\n",
    );
}

#[test]
fn a_long_list_of_macro_calls_settles() {
    let calls: Vec<String> = (0..64).map(|number| format!("X({number})")).collect();
    let source = format!("{}\n", calls.join(" "));
    let text = formatted("BasedOnStyle: LLVM\n", "x.cpp", &source, Limits::default()).unwrap();
    assert!(text.starts_with("X(0)\nX(1)\nX(2)\n"), "{text}");
    assert_eq!(
        formatted("BasedOnStyle: LLVM\n", "x.cpp", &text, Limits::default()).unwrap(),
        text
    );
}

#[test]
fn a_function_with_an_exception_list_loses_its_semicolon() {
    becomes(
        "RemoveSemicolon: true\n",
        "x.cpp",
        "A::~A() throw() { g(); };\nint x;\n",
        "A::~A() throw() { g(); }\nint x;\n",
    );
    becomes(
        "RemoveSemicolon: true\n",
        "x.cpp",
        "struct B : C {\n  void f() const throw(std::bad_alloc) override { g(); };\n  auto operator co_await() { return g(); };\n  int a;\n};\n",
        "struct B : C {\n  void f() const throw(std::bad_alloc) override { g(); }\n  auto operator co_await() { return g(); }\n  int a;\n};\n",
    );
    stays(
        "RemoveSemicolon: true\n",
        "DECL(Foo) final : Base { int g(); };\nint z;\n",
    );
}

#[test]
fn a_message_to_the_result_of_a_message_is_no_attribute() {
    for name in ["x.m", "x.mm"] {
        becomes(
            "InsertBraces: true\n",
            name,
            "void f(id a) {\n  if (a) { b(); } else [[x a] b];\n}\n",
            "void f(id a) {\n  if (a) {\n    b();\n  } else {\n    [[x a] b];\n  }\n}\n",
        );
    }
}

#[test]
fn a_declaration_behind_a_hint_keeps_its_braces() {
    for body in [
        "using ::g;",
        "using T = int;",
        "std::string s(q);",
        "::a::B c = 1;",
    ] {
        stays(
            "RemoveBracesLLVM: true\n",
            &format!("void f(int a) {{\n  if (a) [[likely]] {{\n    {body}\n  }}\n}}\n"),
        );
    }
    for body in ["a::b(1);", "return a::b(3);", "*p = 1;"] {
        becomes(
            "RemoveBracesLLVM: true\n",
            "x.cpp",
            &format!("void f(int a) {{\n  if (a) [[likely]] {{ {body} }}\n}}\n"),
            &format!("void f(int a) {{\n  if (a) [[likely]]\n    {body}\n}}\n"),
        );
    }
}

#[test]
fn a_using_declaration_that_is_a_body_is_not_sorted() {
    stays(
        "",
        "int f(int a) {\n  if (a)\n    using q::h;\n  using q::g;\n  return g(1);\n}\n",
    );
    stays(
        "",
        "int f(int a) {\n  if (a)\n    using q::g;\n  using q::g;\n  return g(1);\n}\n",
    );
    stays(
        "",
        "int f(int a) {\n  if (a)\n    k();\n  else\n    using q::h;\n  using q::g;\n  return g(1);\n}\n",
    );
    becomes(
        "RemoveBracesLLVM: true\n",
        "x.cpp",
        "int f(int a) {\n  if (a) {\n    using q::h;\n  }\n  using q::g;\n  return g(1);\n}\n",
        "int f(int a) {\n  if (a)\n    using q::h;\n  using q::g;\n  return g(1);\n}\n",
    );
    becomes(
        "InsertBraces: true\n",
        "x.cpp",
        "int f(int a) {\n  if (a)\n    using q::h;\n  using q::g;\n  return g(1);\n}\n",
        "int f(int a) {\n  if (a) {\n    using q::h;\n  }\n  using q::g;\n  return g(1);\n}\n",
    );
}

#[test]
fn using_declarations_that_need_each_other_keep_their_order() {
    stays("", "using q::E;\nusing E::x;\nE e = x;\n");
    stays("", "using b::c;\nusing a::b;\n");
    stays("", "using q::E;\nusing ::E::x;\n");
    stays(
        "",
        "namespace n {\nusing q::E;\nusing n::E::x;\n} // namespace n\n",
    );
    stays("", "void f() {\n  using q::x;\n  using q::q;\n}\n");
    stays(
        "",
        "struct S : B {\n  using typename B::T;\n  using T::x;\n};\n",
    );
    becomes(
        "",
        "x.cpp",
        "using std::map;\nusing z::b;\nusing a::b;\n",
        "using a::b;\nusing std::map;\nusing z::b;\n",
    );
    becomes(
        "",
        "x.cpp",
        "struct S : Base {\n  using Base::g;\n  using Base::Base;\n  using Base::f;\n};\n",
        "struct S : Base {\n  using Base::Base;\n  using Base::f;\n  using Base::g;\n};\n",
    );
}

#[test]
fn a_type_behind_a_macro_keeps_its_semicolon_after_a_base_with_arguments() {
    let options = "RemoveSemicolon: true\n";
    stays(options, "DECL(Foo) : mixin(x) { int x; };\n");
    stays(
        options,
        "DECL(Foo) : public ns::make_base(int) { int x; };\n",
    );
}

#[test]
fn an_initializer_in_capitals_is_no_macro() {
    becomes(
        "RemoveSemicolon: true\n",
        "x.cpp",
        "class Cat {\n  Cat() : x(1), Y{2} {};\n  Cat(int) : Y(1) {};\n  int y;\n};\n",
        "class Cat {\n  Cat() : x(1), Y{2} {}\n  Cat(int) : Y(1) {}\n  int y;\n};\n",
    );
    becomes(
        "RemoveSemicolon: true\n",
        "x.cpp",
        "Foo::Foo(int a) : URL(a) { g(); };\nint x;\n",
        "Foo::Foo(int a) : URL(a) { g(); }\nint x;\n",
    );
    becomes(
        "RemoveSemicolon: true\n",
        "x.cpp",
        "void f() {\n  g();\n}; // c\n; // d\n",
        "void f() {\n  g();\n} // c\n  // d\n",
    );
}

#[test]
fn a_statement_that_starts_with_an_attribute_keeps_its_braces() {
    stays(
        "RemoveBracesLLVM: true\n",
        "void f(int a) {\n  if (a) {\n    [[likely]] g(1);\n  }\n}\n",
    );
}

#[test]
fn a_backslash_does_not_join_an_else_to_its_body() {
    becomes(
        "RemoveBracesLLVM: true\n",
        "x.cpp",
        "int f(int a) {\n  if (a) return 1; else\\\n{return 3;}\n}\n",
        "int f(int a) {\n  if (a)\n    return 1;\n  else\n    return 3;\n}\n",
    );
    becomes(
        "RemoveBracesLLVM: true\n",
        "x.cpp",
        "int f(int a) {\n  if (a) return 1; else{\\\nreturn 3;}\n}\n",
        "int f(int a) {\n  if (a)\n    return 1;\n  else\n    return 3;\n}\n",
    );
}

#[test]
fn an_attribute_behind_a_condition_keeps_both_parentheses() {
    becomes(
        "RemoveParentheses: ReturnStatement\n",
        "x.c",
        "void f(int a) {\n  if (a) __attribute__((fallthrough));\n}\n",
        "void f(int a) {\n  if (a) __attribute__\n    ((fallthrough));\n}\n",
    );
    becomes(
        "RemoveParentheses: ReturnStatement\n",
        "x.cpp",
        "void f(int a) {\n  if (a) __attribute__((fallthrough));\n}\n",
        "void f(int a) {\n  if (a) __attribute__\n    ((fallthrough));\n}\n",
    );
}

#[test]
fn an_attribute_may_hold_braces() {
    stays(
        "RemoveBracesLLVM: true\n",
        "void f(int a) {\n  if (a) [[gnu::x(T{1})]] {\n    g(1);\n  }\n  if (a) {\n    [[gnu::x(T{1})]] g(1);\n  }\n}\n",
    );
    stays(
        "InsertBraces: true\n",
        "void f(int a) {\n  if (a) [[gnu::x(T{1})]]\n    g(1);\n}\n",
    );
}

#[test]
fn a_comment_after_a_using_declaration_in_a_body_stays_in_place() {
    let bare = "void f(int a) {\n  if (a)\n    using q::h;\n  // d\n  g(2);\n  if (a)\n    using q::h; // e\n  // d\n  using q::g;\n}\n";
    let braced = "void f(int a) {\n  if (a) {\n    using q::h;\n  }\n  // d\n  g(2);\n  if (a) {\n    using q::h; // e\n  }\n  // d\n  using q::g;\n}\n";
    stays("", bare);
    becomes("InsertBraces: true\n", "x.cpp", bare, braced);
    becomes(
        "InsertBraces: true\n",
        "x.cpp",
        "void f(int a) {\n  if (a)\n  l:\n    using q::h;\n  using q::g;\n}\n",
        "void f(int a) {\n  if (a) {\n  l:\n    using q::h;\n  }\n  using q::g;\n}\n",
    );
}

#[test]
fn includes_in_the_middle_of_code_keep_their_order() {
    stays(
        "",
        "int a[] = {\n#include \"b.inc\"\n#include \"a.inc\"\n};\n",
    );
    stays(
        "",
        "void f() {\n#include \"b.inc\"\n#include \"a.inc\"\n}\n",
    );
    stays(
        "",
        "int x =\n#include \"b.inc\"\n#include \"a.inc\"\n    ;\n",
    );
    stays("", "f(\n#include \"b.inc\"\n#include \"a.inc\"\n);\n");
    becomes(
        "",
        "x.cpp",
        "#if X\nint a[] = {\n#else\nint b[] = {\n#endif\n#include \"b.inc\"\n#include \"a.inc\"\n};\n#include \"b.inc\"\n#include \"a.inc\"\n",
        "#if X\nint a[] = {\n#else\nint b[] = {\n#endif\n#include \"b.inc\"\n#include \"a.inc\"\n};\n#include \"a.inc\"\n#include \"b.inc\"\n",
    );
    becomes(
        "",
        "x.cpp",
        "#ifdef __cplusplus\nextern \"C\" {\n#endif\n#include \"b.inc\"\n#include \"a.inc\"\n#ifdef __cplusplus\n}\n#endif\nnamespace a {\n#include \"b.inc\"\n#include \"a.inc\"\n}\n",
        "#ifdef __cplusplus\nextern \"C\" {\n#endif\n#include \"a.inc\"\n#include \"b.inc\"\n#ifdef __cplusplus\n}\n#endif\nnamespace a {\n#include \"a.inc\"\n#include \"b.inc\"\n} // namespace a\n",
    );
}

#[test]
fn a_namespace_split_over_two_conditions_ends_the_right_one() {
    becomes(
        "",
        "x.cpp",
        "namespace a {\n#if X\nnamespace b {\n#endif\nint z;\n#if X\n} // b\n#endif\n} // a\n",
        "namespace a {\n#if X\nnamespace b {\n#endif\nint z;\n#if X\n} // b\n#endif\n} // namespace a\n",
    );
}

#[test]
fn using_declarations_that_a_macro_renames_keep_their_order() {
    stays("", "#define T E\nusing NS::T;\nusing E::x;\n");
    stays("", "#define T E\nusing q::T;\nusing b::c;\n");
}

#[test]
fn a_using_declaration_is_dropped_only_when_nothing_is_lost() {
    stays("", "using a::p;\nusing a::p, b::r;\n");
    stays("", "using a::p; // one\nusing a::p; // two\n");
    becomes(
        "",
        "x.cpp",
        "using a::p;\nusing a::p;\nusing a::b;\n",
        "using a::b;\nusing a::p;\n",
    );
}

#[test]
fn raw_strings_change_only_when_the_configuration_asks_for_it() {
    let code = "auto s = R\"cc(int   x;)cc\";\nauto t = R\"pb(a: 1   b: 2)pb\";\nauto u = PARSE_TEXT_PROTO(R\"(a: 1   b: 2)\");\n";
    let text = |config: &str| formatted(config, "x.cpp", code, Limits::default()).unwrap();
    assert_eq!(text("BasedOnStyle: Google\n"), code);
    let asked = text(
        "BasedOnStyle: Google\nRawStringFormats:\n  - Language: Cpp\n    Delimiters: [cc]\n    BasedOnStyle: google\n",
    );
    assert!(asked.contains("R\"cc(int x;)cc\""), "{asked}");
    assert!(asked.contains("R\"pb(a: 1   b: 2)pb\""), "{asked}");
}

#[test]
fn using_declarations_on_one_line_are_not_commented_out() {
    let code = "using std::cout; using std::cin; // io\nint x;\n";
    let text = formatted("BasedOnStyle: LLVM\n", "x.cpp", code, Limits::default()).unwrap();
    assert!(text.contains("using std::cout;\n"), "{text}");
}

#[test]
fn includes_inside_an_open_statement_keep_their_order() {
    stays(
        "",
        "const char *s = \"x\"\n#include \"b.inc\"\n#include \"a.inc\"\n    ;\n",
    );
    stays(
        "",
        "int x = HEADER\n#include \"b.inc\"\n#include \"a.inc\"\n    ;\n",
    );
    stays(
        "",
        "int x = 1 +\n#include \"b.inc\"\n#include \"a.inc\"\n        2;\n",
    );
    stays(
        "",
        "auto f() -> int\n#include \"b.inc\"\n#include \"a.inc\"\n{\n}\n",
    );
    stays(
        "",
        "A::A()\n    : a(1)\n#include \"b.inc\"\n#include \"a.inc\"\n{\n}\n",
    );
    becomes(
        "",
        "x.cpp",
        "FOO\n#include \"b.inc\"\n#include \"a.inc\"\n",
        "FOO\n#include \"a.inc\"\n#include \"b.inc\"\n",
    );
    becomes(
        "",
        "x.cpp",
        "FOO(a, b)\n#include \"b.inc\"\n#include \"a.inc\"\n",
        "FOO(a, b)\n#include \"a.inc\"\n#include \"b.inc\"\n",
    );
    becomes(
        "",
        "x.cpp",
        "struct A {\n} a;\n#include \"b.inc\"\n#include \"a.inc\"\n",
        "struct A {\n} a;\n#include \"a.inc\"\n#include \"b.inc\"\n",
    );
    becomes(
        "",
        "x.cpp",
        "extern \"C\" /* c */ {\n#include \"b.inc\"\n#include \"a.inc\"\n}\n",
        "extern \"C\" /* c */ {\n#include \"a.inc\"\n#include \"b.inc\"\n}\n",
    );
}

#[test]
fn inherited_constructors_are_found_in_every_shape_of_a_class() {
    becomes(
        "",
        "x.cpp",
        "struct S : Base {\n#if X\n  void f() {\n#else\n  void g() {\n#endif\n  }\n  using Base::g;\n  using Base::Base;\n  using Base::f;\n};\n",
        "struct S : Base {\n#if X\n  void f() {\n#else\n  void g() {\n#endif\n  }\n  using Base::Base;\n  using Base::f;\n  using Base::g;\n};\n",
    );
    becomes(
        "",
        "x.cpp",
        "class A : public B, MIX(C) {\n  using Base::g;\n  using Base::Base;\n  using Base::f;\n};\n",
        "class A : public B, MIX(C) {\n  using Base::Base;\n  using Base::f;\n  using Base::g;\n};\n",
    );
    becomes(
        "",
        "x.cpp",
        "class A EXPORT(y) {\n  using Base::g;\n  using Base::Base;\n  using Base::f;\n};\n",
        "class A EXPORT(y) {\n  using Base::Base;\n  using Base::f;\n  using Base::g;\n};\n",
    );
    becomes(
        "",
        "x.cpp",
        "struct S : Base<C{1}> {\n  using Base::g;\n  using Base::Base;\n  using Base::f;\n};\n",
        "struct S : Base<C{1}> {\n  using Base::Base;\n  using Base::f;\n  using Base::g;\n};\n",
    );
    becomes(
        "",
        "x.cpp",
        "struct S : Base {\n#define X {\n  using Base::g;\n  using Base::Base;\n  using Base::f;\n};\n",
        "struct S : Base {\n#define X {\n  using Base::Base;\n  using Base::f;\n  using Base::g;\n};\n",
    );
    stays(
        "",
        "struct A f() {\n  using Base::g;\n  using Base::Base;\n  using Base::f;\n}\n",
    );
}

#[test]
fn a_hint_alone_gets_and_loses_no_braces() {
    stays(
        "InsertBraces: true\n",
        "void f() {\n  if (a)\n    [[likely]];\n}\n",
    );
    stays(
        "RemoveBracesLLVM: true\n",
        "void f() {\n  if (a) {\n    [[likely]];\n  }\n}\n",
    );
}

#[test]
fn a_macro_renames_using_declarations_however_it_is_written() {
    becomes(
        "",
        "x.cpp",
        "#define \\\n  T E\nusing NS::T;\nusing E::x;\n",
        "#define T E\nusing NS::T;\nusing E::x;\n",
    );
    stays("", "#define /* c */ T E\nusing NS::T;\nusing E::x;\n");
}

#[test]
fn many_using_declarations_that_a_macro_renames_are_fine() {
    let mut code = "#define T E\n".to_owned();
    for number in 0..400 {
        let _ = writeln!(code, "using a{number}::T;");
    }
    becomes(
        "",
        "x.cpp",
        &format!("{code}\nusing z::b;\nusing z::a;\n"),
        &format!("{code}\nusing z::a;\nusing z::b;\n"),
    );
}

#[test]
fn the_time_for_includes_in_code_grows_with_their_number() {
    let time = |count: usize| {
        let mut code = "int  a[] = {\n".to_owned();
        for number in 0..count {
            let _ = writeln!(code, "#include \"a{number}.inc\"");
        }
        code.push_str("};\n");
        let start = Instant::now();
        assert!(formatted("BasedOnStyle: LLVM\n", "x.cpp", &code, Limits::default()).is_ok());
        start.elapsed()
    };
    let small = (0..3).map(|_| time(5_000)).min().unwrap();
    assert!((0..8).any(|_| time(80_000) < small * 80));
}

#[test]
fn braces_never_split_an_attribute_from_its_arguments() {
    stays(
        "InsertBraces: true\n",
        "void f() {\n  if (a) __attribute__\n    ((x)) b();\n}\n",
    );
    stays(
        "InsertBraces: true\n",
        "void f() {\n  if (a) __attribute__\n    ((x));\n  else __attribute__\n    ((y)) b();\n}\n",
    );
    stays(
        "InsertBraces: true\n",
        "void f() {\n  if (a)\n    [[]];\n}\n",
    );
}

#[test]
fn numbers_with_a_suffix_of_the_program_keep_their_spelling() {
    becomes(
        "IntegerLiteralSeparator: {Decimal: 3}\n",
        "x.cpp",
        "int a = 1000000_x + 1000000;\n",
        "int a = 1000000_x + 1'000'000;\n",
    );
    becomes(
        "NumericLiteralCase: {HexDigit: Upper}\n",
        "x.cpp",
        "int a = 0xab_x + 0xab;\n",
        "int a = 0xab_x + 0xAB;\n",
    );
}

#[test]
fn includes_in_a_function_with_conditions_or_macros_keep_their_order() {
    stays(
        "",
        "int f(int r) {\n#if 0\n  }\n#endif\n#include \"b.inc\"\n#include \"a.inc\"\n  return r;\n}\n",
    );
    stays(
        "",
        "int f(int r) {\n#ifdef A\n  return 1;\n}\n#endif\n#ifndef A\n#include \"b.inc\"\n#include \"a.inc\"\nreturn r;\n}\n#endif\n",
    );
    becomes(
        "",
        "x.cpp",
        "#define BEGIN int f(int r) {\n#define END }\nBEGIN\n#include \"b.inc\"\n#include \"a.inc\"\nEND\n#include \"b.inc\"\n#include \"a.inc\"\n",
        "#define BEGIN int f(int r) {\n#define END }\nBEGIN\n#include \"b.inc\"\n#include \"a.inc\"\nEND\n#include \"a.inc\"\n#include \"b.inc\"\n",
    );
    stays(
        "",
        "#define BEGIN {\n#define FN(n) int n(int r) BEGIN\nFN(f)\n\n#include \"b.inc\"\n#include \"a.inc\"\n}\n",
    );
    becomes(
        "",
        "x.cpp",
        "#define NS_BEGIN namespace a {\n#define NS_END }\nNS_BEGIN\n#include \"b.inc\"\n#include \"a.inc\"\nNS_END\n",
        "#define NS_BEGIN namespace a {\n#define NS_END }\nNS_BEGIN\n#include \"a.inc\"\n#include \"b.inc\"\nNS_END\n",
    );
}

#[test]
fn an_enum_in_a_macro_body_or_before_a_directive_is_left_alone() {
    stays(
        "EnumTrailingComma: Insert\n",
        "#define E(n, ...) enum n { __VA_ARGS__ }\nE(X);\n",
    );
    stays(
        "EnumTrailingComma: Insert\nBreakBeforeBraces: Allman\n",
        "enum K\n{\n  A,\n  B,\n#define LAST B\n};\n",
    );
}

#[test]
fn a_type_behind_a_macro_of_the_file_keeps_its_semicolon() {
    stays(
        "RemoveSemicolon: true\n",
        "#define cls(x) struct x\ncls(A) { int a; };\ncls(B) : A { int b; };\n",
    );
    stays(
        "RemoveSemicolon: true\n",
        "#define on(x) auto x = [](int a)\non(f) { return a; };\n",
    );
}

#[test]
fn braces_around_assembly_behind_a_hint_stay() {
    stays(
        "RemoveBracesLLVM: true\n",
        "void f(int a) {\n  if (a) [[likely]] {\n    asm(\"nop\");\n  }\n}\n",
    );
}

#[test]
fn a_loop_before_an_else_keeps_the_braces_around_an_if() {
    stays(
        "RemoveBracesLLVM: true\n",
        "void t() {\n  if (x)\n    for (; a--;) {\n      if (b)\n        f(1);\n    }\n  else\n    f(3);\n}\n",
    );
    stays(
        "RemoveBracesLLVM: true\n",
        "void t() {\n  if (x)\n    while (a) {\n      if (b)\n        f(1);\n      else if (c)\n        f(2);\n    }\n  else\n    f(3);\n}\n",
    );
    stays(
        "RemoveBracesLLVM: true\n",
        "void t() {\n  if (x)\n    for (;;)\n      for (;;) {\n        if (b)\n          f(1);\n      }\n  else\n    f(3);\n}\n",
    );
    becomes(
        "RemoveBracesLLVM: true\n",
        "x.cpp",
        "void t() {\n  if (x)\n    for (;;) {\n      f(1);\n    }\n  else\n    f(3);\n}\n",
        "void t() {\n  if (x)\n    for (;;)\n      f(1);\n  else\n    f(3);\n}\n",
    );
}

#[test]
fn a_braced_value_at_the_end_of_an_else_keeps_its_semicolon() {
    becomes(
        "RemoveBracesLLVM: true\nRemoveSemicolon: true\n",
        "x.cpp",
        "void t() {\n  if (x) {\n    f(1);\n  } else {\n    g(1) << int{v};\n  }\n}\n",
        "void t() {\n  if (x)\n    f(1);\n  else\n    g(1) << int{v};\n}\n",
    );
}

#[test]
fn a_constant_without_a_type_keeps_its_qualifier() {
    becomes(
        "QualifierAlignment: Right\n",
        "x.c",
        "const x = 5;\nconst int y = 5;\n",
        "const x = 5;\nint const y = 5;\n",
    );
}

#[test]
fn each_brace_of_a_macro_decides_for_itself_whether_includes_are_in_code() {
    stays(
        "",
        "#define API_BEGIN(n) extern \"C\" int n(int x) {\n#define API_END }\nAPI_BEGIN(foo)\n#include \"b.inc\"\n#include \"a.inc\"\nreturn x;\nAPI_END\n",
    );
    becomes(
        "",
        "x.cpp",
        "#define CB extern \"C\" {\nCB\n#include \"b.inc\"\n#include \"a.inc\"\n}\n",
        "#define CB extern \"C\" {\nCB\n#include \"a.inc\"\n#include \"b.inc\"\n}\n",
    );
    becomes(
        "",
        "x.cpp",
        "#define BEGIN {\nnamespace a BEGIN\n#include \"b.inc\"\n#include \"a.inc\"\n}\n",
        "#define BEGIN {\nnamespace a BEGIN\n#include \"a.inc\"\n#include \"b.inc\"\n}\n",
    );
    stays(
        "",
        "#define E }\n#undef E\n#define E 1\nint f() {\n  int x = E;\n#include \"b.inc\"\n#include \"a.inc\"\n}\n",
    );
    becomes(
        "",
        "x.cpp",
        "#define B {\n#define B\nB\n#include \"b.inc\"\n#include \"a.inc\"\n",
        "#define B {\n#define B\nB\n#include \"a.inc\"\n#include \"b.inc\"\n",
    );
}

#[test]
fn includes_after_a_block_that_starts_in_two_branches_keep_their_order() {
    becomes(
        "",
        "x.cpp",
        "int f(int x) {\n#if A\n  if (x) {\n#elif B\n  if (!x) {\n#endif\n    x = 3;\n  }\n#include \"b.inc\"\n#include \"a.inc\"\n  return x;\n}\n#include \"b.inc\"\n#include \"a.inc\"\n",
        "int f(int x) {\n#if A\n  if (x) {\n#elif B\n  if (!x) {\n#endif\n    x = 3;\n  }\n#include \"b.inc\"\n#include \"a.inc\"\n  return x;\n}\n#include \"a.inc\"\n#include \"b.inc\"\n",
    );
}

#[test]
fn line_breaks_do_not_decide_whether_a_statement_is_open() {
    becomes(
        "",
        "x.cpp",
        "_Pragma(\"a\")\n_Pragma(\"b\")\n#include \"b.inc\"\n#include \"a.inc\"\n",
        "_Pragma(\"a\") _Pragma(\"b\")\n#include \"a.inc\"\n#include \"b.inc\"\n",
    );
    becomes(
        "",
        "x.cpp",
        "FOO\nBAR\n#include \"b.inc\"\n#include \"a.inc\"\n",
        "FOO BAR\n#include \"a.inc\"\n#include \"b.inc\"\n",
    );
    becomes(
        "",
        "x.cpp",
        "module_init(foo)\nmodule_exit(bar)\n#include \"b.inc\"\n#include \"a.inc\"\n",
        "module_init(foo) module_exit(bar)\n#include \"a.inc\"\n#include \"b.inc\"\n",
    );
    becomes(
        "",
        "x.cpp",
        "static\nint\n#include \"b.inc\"\n#include \"a.inc\"\nx;\n",
        "static int\n#include \"b.inc\"\n#include \"a.inc\"\n    x;\n",
    );
    becomes(
        "",
        "x.mm",
        "@implementation Foo\n@end\n\n#include \"b.inc\"\n#include \"a.inc\"\n",
        "@implementation Foo\n@end\n\n#include \"a.inc\"\n#include \"b.inc\"\n",
    );
}

#[test]
fn inherited_constructors_are_found_behind_arguments_in_the_name_of_a_class() {
    becomes(
        "",
        "x.cpp",
        "class Function<R1(A...)> : public B {\n  using B::g;\n  using B::B;\n  using B::f;\n};\n",
        "class Function<R1(A...)> : public B {\n  using B::B;\n  using B::f;\n  using B::g;\n};\n",
    );
    becomes(
        "",
        "x.cpp",
        "struct Vec<T, std::enable_if_t<(sizeof(T) > 1)>> : B {\n  using B::g;\n  using B::B;\n  using B::f;\n};\n",
        "struct Vec<T, std::enable_if_t<(sizeof(T) > 1)>> : B {\n  using B::B;\n  using B::f;\n  using B::g;\n};\n",
    );
    becomes(
        "",
        "x.cpp",
        "class my_export(1) A : B {\n  using B::g;\n  using B::B;\n  using B::f;\n};\n",
        "class my_export(1) A : B {\n  using B::B;\n  using B::f;\n  using B::g;\n};\n",
    );
    becomes(
        "",
        "x.cpp",
        "class my_attr(1) A {\n  using B::g;\n  using B::B;\n  using B::f;\n};\n",
        "class my_attr(1) A {\n  using B::B;\n  using B::f;\n  using B::g;\n};\n",
    );
    stays(
        "",
        "struct A f() const {\n  using B::g;\n  using B::B;\n  using B::f;\n}\n",
    );
}

#[test]
fn a_type_with_arguments_in_its_header_keeps_its_semicolon() {
    stays(
        "RemoveSemicolon: true\n",
        "#define packed_struct struct __attribute__((packed))\npacked_struct alignas(4) Foo { int a; };\n",
    );
    stays(
        "RemoveSemicolon: true\n",
        "struct Foo : decltype(bar(2)) { int x; };\n",
    );
    stays(
        "RemoveSemicolon: true\n",
        "#define on(x) auto x = [](int a)\non(h)->int { return a; };\n",
    );
    becomes(
        "RemoveSemicolon: true\n",
        "x.cpp",
        "struct A f() { g(); };\n",
        "struct A f() { g(); }\n",
    );
}

#[test]
fn constants_without_a_type_keep_every_qualifier() {
    becomes(
        "QualifierAlignment: Right\n",
        "x.c",
        "volatile const v = 2;\nconst volatile w = 2;\nvoid f() {\n  for (const i = 0;;)\n    ;\n}\nstatic const int z = 1;\n",
        "volatile const v = 2;\nconst volatile w = 2;\nvoid f() {\n  for (const i = 0;;)\n    ;\n}\nstatic int const z = 1;\n",
    );
}

#[test]
fn a_variable_called_namespace_is_no_namespace() {
    becomes(
        "",
        "x.c",
        "int namespace[] = {\n#include \"b.inc\"\n#include \"a.inc\"\n};\n",
        "int namespace[] = {\n#include \"b.inc\"\n#include \"a.inc\"\n};\n",
    );
    becomes(
        "",
        "x.c",
        "static void set(Oid namespace) {\n#include \"b.inc\"\n#include \"a.inc\"\n}\n",
        "static void set(Oid namespace) {\n#include \"b.inc\"\n#include \"a.inc\"\n}\n",
    );
    becomes(
        "",
        "x.cpp",
        "inline namespace a {\n#include \"b.inc\"\n#include \"a.inc\"\n}\n",
        "inline namespace a {\n#include \"a.inc\"\n#include \"b.inc\"\n} // namespace a\n",
    );
}

#[test]
fn a_keyword_alone_opens_a_statement() {
    stays(
        "",
        "static\n#include \"b.inc\"\n#include \"a.inc\"\n    ;\n",
    );
    stays(
        "",
        "API int\n#include \"b.inc\"\n#include \"a.inc\"\n    x;\n",
    );
}

#[test]
fn a_template_with_a_call_in_its_base_keeps_its_semicolon() {
    stays(
        "RemoveSemicolon: true\n",
        "template <class T> struct Foo : decltype(b(std::declval<T>())) { int x; };\n",
    );
    stays(
        "RemoveSemicolon: true\n",
        "static struct Foo : decltype(b()) { int x; };\nstruct [[nodiscard]] Foo : decltype(b()) { int x; };\n",
    );
    becomes(
        "RemoveSemicolon: true\n",
        "x.cpp",
        "template <class T> Foo<T>::Foo(int a = b ? 1 : 2) : c(a) { g(); };\n",
        "template <class T> Foo<T>::Foo(int a = b ? 1 : 2) : c(a) { g(); }\n",
    );
}

#[test]
fn a_block_that_one_of_two_conditions_closes_is_closed_once() {
    stays(
        "",
        "int f(int x) {\n  while (x > 1) {\n    if (x > 2) {\n      x -= 5;\n#ifdef A\n    }\n#endif\n    x--;\n#ifndef A\n  }\n#endif\n}\n#include \"b.inc\"\n#include \"a.inc\"\nreturn x;\n}\n",
    );
}

#[test]
fn a_macro_that_opens_a_namespace_ends_its_header() {
    let code = "#define OPEN {\nnamespace a OPEN int f() {\n#include \"b.inc\"\n#include \"a.inc\"\nreturn r;\n}\n}\n";
    let text = formatted("BasedOnStyle: LLVM\n", "x.cpp", code, Limits::default());
    assert!(text.is_ok_and(|text| text.contains("#include \"b.inc\"\n#include \"a.inc\"\n")));
}

#[test]
fn an_arrow_in_the_arguments_of_a_class_does_not_hide_it() {
    becomes(
        "",
        "x.cpp",
        "struct F<auto(int) -> int> : B {\n  using B::g;\n  using B::B;\n};\n",
        "struct F<auto(int)->int> : B {\n  using B::B;\n  using B::g;\n};\n",
    );
}

#[test]
fn functions_with_two_heads_do_not_change_how_later_blocks_close() {
    stays(
        "",
        "#ifdef Q\nint g1(int a) {\n#else\nint g1(void) {\n#endif\n  return 1;\n}\n#ifdef Q\nint g2(int a) {\n#else\nint g2(void) {\n#endif\n  return 1;\n}\nint f(int x) {\n  while (x > 1) {\n    if (x > 2) {\n      x -= 5;\n#ifdef A\n    }\n#endif\n    x--;\n#ifndef A\n  }\n#endif\n}\n#include \"b.inc\"\n#include \"a.inc\"\nreturn x;\n}\n",
    );
}

#[test]
fn semicolons_go_behind_functions_with_types_in_their_parameters() {
    for (code, wanted) in [
        (
            "template <typename T = int> void f(T t) { g(); };\n",
            "template <typename T = int> void f(T t) { g(); }\n",
        ),
        (
            "template <typename T, typename = std::enable_if_t<X<T>>> void f(T t) { g(); };\n",
            "template <typename T, typename = std::enable_if_t<X<T>>> void f(T t) { g(); }\n",
        ),
        (
            "Foo::Foo(struct A *a, int l) : a_(a), l_(l) { init(); };\n",
            "Foo::Foo(struct A *a, int l) : a_(a), l_(l) { init(); }\n",
        ),
        (
            "template <template <class> class C> Foo::Foo(C<int> c) : x(c) { g(); };\n",
            "template <template <class> class C> Foo::Foo(C<int> c) : x(c) { g(); }\n",
        ),
        (
            "template <typename T, bool = X<T>()> struct P {\n  int x;\n};\n",
            "template <typename T, bool = X<T>()> struct P {\n  int x;\n};\n",
        ),
    ] {
        becomes("RemoveSemicolon: true\n", "x.cpp", code, wanted);
    }
}
