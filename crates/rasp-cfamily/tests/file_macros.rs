mod common;

use common::formatted;
use rasp_cfamily::budget::Limits;
use std::fmt::Write as _;

fn becomes(options: &str, name: &str, code: &str, wanted: &str) {
    let config = format!("BasedOnStyle: LLVM\n{options}");
    let result = formatted(&config, name, code, Limits::default());
    assert_eq!(
        result.map_err(|failure| failure.to_string()),
        Ok(wanted.to_owned()),
        "{code}"
    );
}

fn stays(options: &str, code: &str) {
    becomes(options, "x.cpp", code, code);
}

const SEPARATOR: &str = "IntegerLiteralSeparator: {Decimal: 3}\n";
const CASE: &str = "NumericLiteralCase: {HexDigit: Upper, Suffix: Upper}\n";

#[test]
fn numbers_that_become_a_part_of_a_name_stay() {
    stays(
        SEPARATOR,
        "#define REG(n) reg_##n\nint REG(10000) = 10'000;\n",
    );
    stays(CASE, "#define REG(n) reg_##n\nint REG(0xab) = 0xAB;\n");
    stays(CASE, "#define REG(n) reg_##n\nint REG(10ul) = 10UL;\n");
    stays(
        SEPARATOR,
        "#define CAT_(a, b) a##b\n#define CAT(a, b) CAT_(a, b)\n#define N 10000\n\
         #define REG(n) CAT(reg_, n)\nint CAT(x, 20000), REG(N), REG(30000);\n",
    );
    stays(
        SEPARATOR,
        "#define REG(n) reg_##n\n#define CALL(m, n) m(n)\nint CALL(REG, 10000);\n",
    );
}

#[test]
fn numbers_in_other_arguments_get_their_separators() {
    becomes(
        SEPARATOR,
        "x.cpp",
        "#define SET(name, value) int v_##name = value\nSET(a, 10000);\nint b = 20000;\n",
        "#define SET(name, value) int v_##name = value\nSET(a, 10'000);\nint b = 20'000;\n",
    );
    becomes(
        SEPARATOR,
        "x.cpp",
        "#define LOG(f, ...) print(f, ##__VA_ARGS__)\nvoid f() { LOG(a, 10000); }\n",
        "#define LOG(f, ...) print(f, ##__VA_ARGS__)\nvoid f() { LOG(a, 10'000); }\n",
    );
}

const LEFT: &str = "QualifierAlignment: Left\n";
const RIGHT: &str = "QualifierAlignment: Right\n";

#[test]
fn a_qualifier_never_crosses_a_macro_that_is_no_plain_type() {
    stays(LEFT, "#define ptr int *\nptr const p = 0;\n");
    stays(RIGHT, "#define ptr int *\nconst ptr p = 0;\n");
    stays(
        LEFT,
        "#define pointer(t) t *\n#define ptr pointer(int)\nptr const p = 0;\n",
    );
    stays(RIGHT, "#define pointer(t) t *\nconst pointer(int) p = 0;\n");
    stays(RIGHT, "#define record struct\nconst record thing x = {};\n");
    stays(LEFT, "#define ptr int *\nunsigned ptr const p = 0;\n");
}

#[test]
fn a_qualifier_crosses_a_macro_that_is_a_plain_type() {
    becomes(
        LEFT,
        "x.cpp",
        "#define u32 unsigned int\nu32 const x = 1;\n",
        "#define u32 unsigned int\nconst u32 x = 1;\n",
    );
    becomes(
        RIGHT,
        "x.cpp",
        "#define u32 unsigned int\nconst u32 x = 1;\n",
        "#define u32 unsigned int\nu32 const x = 1;\n",
    );
}

const COMMA: &str = "EnumTrailingComma: Insert\nAllowShortEnumsOnASingleLine: true\n";

#[test]
fn no_comma_follows_a_macro_that_ends_with_one() {
    stays(COMMA, "#define COLORS RED, GREEN,\nenum C { COLORS };\n");
    stays(
        COMMA,
        "#define COLORS RED, GREEN,\nenum C { NONE, COLORS };\n",
    );
    stays(COMMA, "#define OPT , B,\nenum C { A OPT };\n");
    stays(COMMA, "#define OPT(x) , x,\nenum C { A OPT(B) };\n");
    stays(COMMA, "#define NOTHING\nenum C { NOTHING };\n");
    stays(
        COMMA,
        "#define COLORS RED, GREEN,\n#define ALL COLORS\nenum C { ALL };\n",
    );
    becomes(
        COMMA,
        "x.cpp",
        "#define LAST 3\n#define OLD __attribute__((deprecated))\nenum C { A = LAST };\nenum D { B OLD };\n",
        "#define LAST 3\n#define OLD __attribute__((deprecated))\nenum C {\n  A = LAST,\n};\nenum D {\n  B OLD,\n};\n",
    );
}

const PARENTHESES: &str = "RemoveParentheses: MultipleParentheses\n";

#[test]
fn parentheses_that_keep_an_argument_in_one_piece_stay() {
    stays(PARENTHESES, "void f() { assert((v == F{1, 2})); }\n");
    stays(PARENTHESES, "void f() { assert((g<int, char>())); }\n");
    stays(
        PARENTHESES,
        "void f() {\n  assert(([a, b] { return a; }()));\n}\n",
    );
    becomes(
        PARENTHESES,
        "x.cpp",
        "void f() { assert(((v == F{1, 2}))); }\n",
        "void f() { assert((v == F{1, 2})); }\n",
    );
    becomes(
        PARENTHESES,
        "x.cpp",
        "int f() { return g((h(1, 2))); }\n",
        "int f() { return g(h(1, 2)); }\n",
    );
    becomes(
        PARENTHESES,
        "x.cpp",
        "int f() { return ((F{1, 2})); }\n",
        "int f() { return (F{1, 2}); }\n",
    );
}

#[test]
fn a_microsoft_character_argument_keeps_its_text() {
    stays(CASE, "#define CHAR(x) #@ x\nint a = CHAR(0xab);\n");
}

#[test]
fn a_comment_is_never_broken_after_a_backslash() {
    let word = "a".repeat(90);
    for code in [
        format!("// {word}\\ cc\nint x;\n"),
        format!("int x; /* {word}\\ cc\n        */\n"),
    ] {
        stays("", &code);
    }
    becomes(
        "",
        "x.cpp",
        &format!("// {word}\\ cc dd\nint x;\n"),
        &format!("// {word}\\ cc\n// dd\nint x;\n"),
    );
}

#[test]
fn blanks_after_a_backslash_become_one() {
    let blanks = " ".repeat(90);
    becomes(
        "",
        "x.cpp",
        &format!("// | \\{blanks}//\nint x;\n"),
        "// | \\ //\nint x;\n",
    );
}

#[test]
fn a_body_that_is_not_formatted_gets_no_braces() {
    let braces = "InsertBraces: true\n";
    stays(
        braces,
        "void f() {\n  if (a)\n    // clang-format off\n    b  ( );\n  // clang-format on\n  c();\n}\n",
    );
    stays(
        "InsertBraces: true\nOneLineFormatOffRegex: NOFMT\n",
        "void f() {\n  if (a)\n    b  ( ); // NOFMT\n  c();\n}\n",
    );
    becomes(
        braces,
        "x.cpp",
        "void f() {\n  // clang-format off\n  x  ( );\n  // clang-format on\n  if (a)\n    b();\n}\n",
        "void f() {\n  // clang-format off\n  x  ( );\n  // clang-format on\n  if (a) {\n    b();\n  }\n}\n",
    );
}

#[test]
fn an_else_stays_with_its_if_around_a_loop_macro() {
    let options = "RemoveBracesLLVM: true\n";
    stays(
        options,
        "void f() {\n  if (x) {\n    foreach (a, b)\n      if (a)\n        b();\n  } else\n    c();\n}\n",
    );
    stays(
        options,
        "void f() {\n  if (x)\n    for (;;) {\n      foreach (a, b)\n        if (a)\n          b();\n    }\n  else\n    c();\n}\n",
    );
}

#[test]
fn triple_parentheses_become_single_ones() {
    becomes(
        PARENTHESES,
        "x.cpp",
        "struct A {\n  A() : a(((1))), b(((2))) {}\n};\n",
        "struct A {\n  A() : a(1), b(2) {}\n};\n",
    );
}

#[test]
fn a_qualifier_never_crosses_a_comment() {
    stays(RIGHT, "const // b\n    int y = 1;\n");
    stays(LEFT, "int /* b */ const y = 1;\n");
}

#[test]
fn a_number_at_the_start_of_a_continued_line_gets_its_separators() {
    becomes(
        SEPARATOR,
        "x.cpp",
        "#define X \\\n10000\nint a = \\\n20000;\n",
        "#define X 10'000\nint a = 20'000;\n",
    );
}

#[test]
fn a_moved_qualifier_keeps_its_distance_to_the_name() {
    becomes(
        RIGHT,
        "x.cpp",
        "const std::vector<int>q9;\n",
        "std::vector<int> const q9;\n",
    );
}

#[test]
fn a_brace_and_its_partner_are_in_the_same_condition() {
    let options = "InsertBraces: true\n";
    stays(
        options,
        "void f() {\n  if (a)\n    if (b)\n#if X\n      c();\n#else\n      d();\n#endif\n  e();\n}\n",
    );
    stays(
        options,
        "void f() {\n  while (a)\n    for (;;)\n#ifdef X\n      c();\n#endif\n  e();\n}\n",
    );
    becomes(
        options,
        "x.cpp",
        "void f() {\n  if (a)\n    g(1\n#if X\n      ,\n      2\n#endif\n    );\n  e();\n}\n",
        "void f() {\n  if (a) {\n    g(1\n#if X\n      ,\n      2\n#endif\n    );\n  }\n  e();\n}\n",
    );
}

#[test]
fn an_else_keeps_its_if_in_every_configuration() {
    let options = "InsertBraces: true\n";
    stays(
        options,
        "void f() {\n  if (a)\n    if (b) {\n      c();\n#ifdef X\n    } else {\n      d();\n#endif\n    }\n  else\n    e();\n}\n"
            .replace("  else\n    e();", "  else {\n    e();\n  }")
            .as_str(),
    );
    becomes(
        options,
        "x.cpp",
        "void f() {\n  if (a)\n    if (b) {\n#ifdef X\n      c();\n#endif\n    } else {\n      d();\n    }\n  else\n    e();\n}\n",
        "void f() {\n  if (a) {\n    if (b) {\n#ifdef X\n      c();\n#endif\n    } else {\n      d();\n    }\n  } else {\n    e();\n  }\n}\n",
    );
}

#[test]
fn a_number_beside_a_paste_stays() {
    stays(
        "IntegerLiteralSeparator: {Decimal: 3, Hex: 2}\nNumericLiteralCase: {HexDigit: Upper, Suffix: Upper}\n",
        "#define V(x) x##10000\n#define H(x) x##_##0xabcdef\n#define L(x) 10000ul##x\n",
    );
}

#[test]
fn numbers_of_directives_without_expressions_stay() {
    becomes(
        "IntegerLiteralSeparator: {Decimal: 3}\n",
        "x.cpp",
        "#line 10000 \"a.y\"\n#pragma warning(disable : 10000)\n#if A > 10000\nint b = 10000;\n#endif\n",
        "#line 10000 \"a.y\"\n#pragma warning(disable : 10000)\n#if A > 10'000\nint b = 10'000;\n#endif\n",
    );
}

#[test]
fn a_long_chain_of_macros_is_read_in_one_pass() {
    let count = 40_000;
    let mut code = String::new();
    for index in 0..count {
        let _ = writeln!(code, "#define A{index} A{}", index + 1);
    }
    let _ = write!(code, "#define A{count}\nenum E {{ B A0 }};\n");
    let strings = typed_arena::Arena::new();
    let style = rasp_cfamily::presets::llvm_style(rasp_cfamily::style::LanguageKind::Cpp);
    let lang = rasp_cfamily::kinds::LangOpts::new(&style);
    let started = std::time::Instant::now();
    let source = rasp_cfamily::macros::Source::read(&code, lang, &strings);
    assert!(source.names().ends_a_list("A0"));
    assert!(started.elapsed().as_secs() < 20);
}

#[test]
fn a_semicolon_after_a_type_behind_a_macro_stays() {
    let options = "RemoveSemicolon: true\n";
    let body = "{\n  int a;\n  int b;\n};\nEND(Foo, 8);\n";
    for start in [
        "ALIGNED16(struct) Foo",
        "STRUCT(4) Vec3 FINAL",
        "ALIGNED16(class)\nFoo",
        "ALIGNED16(class)\nFoo : public Bar",
    ] {
        stays(options, &format!("{start} {body}"));
    }
    becomes(
        options,
        "x.cpp",
        "void f() {\n  g();\n  h();\n};\n",
        "void f() {\n  g();\n  h();\n}\n",
    );
}

#[test]
fn an_included_list_of_values_gets_no_comma_before_it() {
    stays(
        "EnumTrailingComma: Insert\n",
        "enum A {\n  a\n#include \"list.def\"\n};\n",
    );
}

#[test]
fn braces_stay_when_one_of_them_is_not_formatted() {
    stays(
        "RemoveBracesLLVM: true\n",
        "void f() {\n  if (a) {\n    b(); // clang-format off\n  }\n  c();\n}\n",
    );
}

#[test]
fn parentheses_stay_when_another_branch_needs_them() {
    let code = "#if A\nint a;\n#else\nint b;\n#endif\nvoid f() {\n  if ((a && b)\n#if X\n      || c\n#endif\n  )\n    d();\n  if (\n#if X\n      c ||\n#endif\n      (a && b))\n    d();\n}\n";
    for style in ["ReturnStatement", "MultipleParentheses"] {
        stays(&format!("RemoveParentheses: {style}\n"), code);
        becomes(
            &format!("RemoveParentheses: {style}\n"),
            "x.cpp",
            "void f() {\n  if (/* a */ ((a)) /* b */)\n    d();\n}\n",
            "void f() {\n  if (/* a */ a /* b */)\n    d();\n}\n",
        );
    }
}
