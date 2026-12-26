mod common;
#[path = "../../../tests/support/growth.rs"]
mod growth;

use common::formatted;
use rasp_cfamily::budget::Limits;
use rasp_cfamily::verify::first_difference;
use std::fmt::Write;
use std::time::Duration;

const INSERT: &str = "InsertBraces: true\n";
const REMOVE: &str = "RemoveBracesLLVM: true\n";

fn result(options: &str, code: &str) -> Result<String, String> {
    let config = format!("BasedOnStyle: LLVM\n{options}");
    let limits = Limits {
        time: Some(Duration::from_secs(60)),
        ..Limits::default()
    };
    formatted(&config, "x.cpp", code, limits).map_err(|failure| failure.to_string())
}

#[cfg(test)]
fn keeps(options: &str, code: &str, text: &str) {
    let output = result(options, code).unwrap_or_else(|reason| panic!("{code}: {reason}"));
    assert!(output.contains(text), "{code} became {output}");
    assert_eq!(result(options, &output).as_ref(), Ok(&output), "{code}");
}

#[test]
fn a_macro_that_quotes_is_seen_when_it_is_passed_on() {
    for (code, text) in [
        (
            "#define LIST(V) V(a-b) V(1<2) V(int*)\n#define NAME(x) #x,\nconst char *n[] = {LIST(NAME)};\n",
            "V(a-b) V(1<2) V(int*)",
        ),
        (
            "#define LIST(V, x) V(x) V(c-d)\n#define NAME(x) #x\nauto a = LIST(NAME, a+b);\n",
            "LIST(NAME, a+b)",
        ),
        (
            "#define CHECK_IMPL(...) puts(#__VA_ARGS__)\n#define CHECK CHECK_IMPL\nvoid f() { CHECK(a==b); }\n",
            "CHECK(a==b)",
        ),
        (
            "#define S(x) #x\n#define T S\n#define U T\nauto a = U(a+b);\n",
            "U(a+b)",
        ),
        (
            "#define S(x) #x\n#define EVAL(m, x) m(x)\nauto a = EVAL(S, a+b);\n",
            "EVAL(S, a+b)",
        ),
        (
            "#define S(x) #x\nauto a = FOR_EACH(S, a+b, c-d);\n",
            "a+b, c-d",
        ),
        (
            "#define S(x) #x\n#define T(x) S x\nauto a = T((a+b));\n",
            "T((a+b))",
        ),
    ] {
        keeps("", code, text);
    }
}

#[test]
fn asking_whether_a_macro_exists_does_not_pass_it_on() {
    let head = "#define S(x) #x\n#ifdef S\n#endif\n#if defined(S) && defined S\n#endif\n";
    let code = format!("{head}#define CALL(f, x) f(x)\nint a = CALL(g, a+b);\n#undef S\n");
    keeps("", &code, "CALL(g, a + b)");
}

#[test]
fn a_definition_is_found_in_every_form() {
    for head in [
        "\u{feff}#define S(x) #x\n",
        "\u{feff}#define S(x) #x\r\n",
        "/* c */ #define S(x) #x\n",
        "#/**/define S(x) #x\n",
        "#\\\ndefine S(x) #x\n",
        "#def\\\nine S(x) #x\n",
        "#define S(x) /* a\n b */ #x\n",
        "#define S(x) %:x\n",
        "%:define S(x) %:x\n",
        "#define S(x) \\\n#x\n",
        "#define S(x) \\\r\n#x\r\n",
    ] {
        for options in ["", "SkipMacroDefinitionBody: true\n"] {
            keeps(options, &format!("{head}auto a = S(a+b);\n"), "S(a+b)");
        }
    }
}

#[test]
fn a_word_after_a_joined_line_is_read() {
    let skip = "SkipMacroDefinitionBody: true\n";
    let head = "#define S(x) #x\n#define X(x) \\\nS(x)\n";
    keeps(skip, &format!("{head}auto a = X(a+b);\n"), "X(a+b)");
    keeps(
        "",
        "#define def(name) \\\n  { \\\n#name, (void **)&name \\\n  }\nstruct sy s[] = { def(name1) };\n",
        "#name,",
    );
    keeps("", "int a;int b =\\\n__LINE__;\n", "__LINE__");
    keeps("", "#define S(x) #x\nauto a = S(a\\\n+b);\n", "S(a");
    for body in [
        "#define two(x) a(x); b(x)\n#define again(x) \\\ntwo(x)\n",
        "#define again(x) a(x) \\\n; b(x)\n",
        "#define A_BODY a(); b()\n#define again(x) A##_BODY\n",
    ] {
        let code = format!("{body}void f() {{ if (c) {{ x = again(1); }} g(); }}\n");
        for options in [
            REMOVE,
            "RemoveBracesLLVM: true\nSkipMacroDefinitionBody: true\n",
        ] {
            keeps(options, &code, "if (c) {");
        }
    }
}

#[test]
fn a_macro_that_starts_with_else_keeps_its_if() {
    for head in [
        "#define ELSE else\n",
        "#define els else\n#define ELSE els\n",
        "#define ELSE else if (d)\n",
    ] {
        keeps(
            INSERT,
            &format!("{head}void f() {{\n  if (e)\n    if (c) a();\n    ELSE b();\n}}\n"),
            "if (e)\n    if (c)\n      a();",
        );
        keeps(
            REMOVE,
            &format!(
                "{head}void f() {{\n  if (e) {{\n    if (c)\n      a();\n  }}\n  ELSE b();\n}}\n"
            ),
            "if (e) {",
        );
    }
    keeps(
        INSERT,
        "#define CATCH catch (...)\nvoid f() {\n  if (c) try { a(); }\n  CATCH { b(); }\n}\n",
        "if (c)\n    try {",
    );
    keeps(
        INSERT,
        "void f() {\n  if (e)\n    if (c) a();\n    ELSE b();\n}\n",
        "if (e)\n    if (c)\n      a();",
    );
}

#[test]
fn a_call_without_a_semicolon_never_takes_the_next_statement() {
    for call in [
        "return LOG(x)",
        "this->EMIT(x)",
        "n::EMIT(x)",
        "p->emit(x)",
        "y = FOO(1)",
        "*p = GET(q)",
        "return DONE",
        "y = a(x) + b(x)",
        "LOG(x) LOG(y)",
        "log(x) ++y;\n    ++*z",
    ] {
        let bare = format!("void f() {{\n  if (a)\n    {call}\n  c();\n}}\n");
        let output = result(INSERT, &bare).unwrap();
        assert!(!output.contains("if (a) {"), "{bare} became {output}");
        for next in ["#ifdef X\n  c();\n#endif\n  d();", "  ++n;", "  ::c();"] {
            let code = format!("void f() {{\n  if (a)\n    {call}\n{next}\n}}\n");
            let output = result(INSERT, &code).unwrap_or_default();
            assert!(!output.contains("if (a) {"), "{code} became {output}");
        }
        let braced = format!("void f() {{\n  if (a) {{\n    {call}\n  }}\n  c();\n}}\n");
        keeps(REMOVE, &braced, "if (a) {");
        let braced = format!("void f() {{\n  if (a) {{\n    {call}\n    c();\n  }}\n}}\n");
        keeps(REMOVE, &braced, "if (a) {");
    }
}

#[test]
fn ordinary_statements_still_gain_and_lose_braces() {
    for body in [
        "return foo(b) and c;",
        "x = foo(b) ? bar(c) : d(e);",
        "x = y ? FOO : BAR;",
        "s.a(b).c(d)->e(f);",
        "x[a(b)] = c(d) * E;",
        "return FOO;",
        "static_cast<int>(b);",
        "throw std::runtime_error(s);",
        "a.count()++;",
        "m.at(k)--;",
        "auto g = [](int a) { return a; };",
    ] {
        let bare = format!("void f() {{\n  if (a)\n    {body}\n}}\n");
        keeps(INSERT, &bare, "if (a) {");
        let braced = format!("void f() {{\n  if (a) {{\n    {body}\n  }}\n}}\n");
        let output = result(REMOVE, &braced).unwrap();
        assert!(!output.contains("if (a) {"), "{braced} became {output}");
    }
}

#[test]
fn a_macro_that_quotes_is_seen_when_its_name_is_put_together() {
    let paste = "#define CAT(a, b) a##b\n";
    for (code, text) in [
        (
            "#define SHOW_INT(x) printf(\"%s=%d\", #x, x)\n#define SHOW(t, x) SHOW_##t(x)\nvoid f() { SHOW(INT, c+d); }\n",
            "SHOW(INT, c+d)",
        ),
        (
            "#define INT_SHOW(x) #x\n#define SHOW(t, x) t##_SHOW(x)\nauto a = SHOW(INT, c+d);\n",
            "SHOW(INT, c+d)",
        ),
        (
            "#define A_B_C(x) #x\n#define SHOW(t, x) A_##t##_C(x)\nauto a = SHOW(B, c+d);\n",
            "SHOW(B, c+d)",
        ),
        (
            "#define SHOW(x) #x\n#define CALL(a, b, x) a##b(x)\nauto a = CALL(SH, OW, c+d);\n",
            "CALL(SH, OW, c+d)",
        ),
        (
            "#define STR(x) #x\n#define CAT(a, b) a##b\nauto a = CAT(ST, R)(c+d);\n",
            "CAT(ST, R)(c+d)",
        ),
        (
            "#define STR(x) #x\n#define CAT(a, b) a##b\n#define P(y, x) CAT(ST, y)(x)\nauto a = P(R, c+d);\n",
            "P(R, c+d)",
        ),
        (
            "#define S(x) #x\n#define X(x) S(x)\n#define CAT(a, b) a##b\n#define MK_A(n) n-rc\nauto a = X(CAT(MK_, A)(3));\n",
            "n-rc",
        ),
        (
            "#define STR(x) #x\n#define A_Q STR\n#define P(a) a##_Q\n#define WRAP(a) P(a)\nauto s = WRAP(A)(b+c);\n",
            "WRAP(A)(b+c)",
        ),
        (
            "#define ABXABC(y) #y\n#define P(x) x##AB##C\nauto t = P(ABX)(b+c);\n",
            "P(ABX)(b+c)",
        ),
        (
            "#define s1(x) #x\n#define eat(x) \"\"\n#define IF_1(t, f) t\n#define IF(c) IF_##c\nauto a = IF(1)(s1, eat)(a+b);\n",
            "(a+b)",
        ),
        (
            "#define PFX(n) lib_##n\n#define lib_str(x) #x\n#define str PFX(str)\nauto a = str(c+d);\n",
            "str(c+d)",
        ),
        (
            "#define F_n(x) #x\n#define CAT(a, b) a##b\n#define M CAT(F, _n)\n#define K M\nauto a = K(c+d);\n",
            "K(c+d)",
        ),
        (
            "#define F_n(x) #x\n#define CAT(a, b) a##b\n#define M CAT(F, _n)\n#define K(x) M(x)\nauto a = K(c+d);\n",
            "K(c+d)",
        ),
        (
            "#define Foo_name(x) #x\n#define ID(x) x\n#define NAME(x) ID(x##_name)\n#define N2 NAME(Foo)\nauto a = N2(c+d);\n",
            "N2(c+d)",
        ),
        (
            "#define F_n(x) #x\n#define CAT(a, b) a##b\n#define ID(f) f\n#define K(x) ID(CAT(F_, n))(x)\nauto a = K(c+d);\n",
            "K(c+d)",
        ),
        (
            "#define F_n(x) #x\n#define CAT(a, b) a##b\n#define ID(f) f\nauto a = ID(ID(CAT(F_, n)))(c+d);\n",
            "(c+d)",
        ),
        (
            "#define F_n(x) #x\n#define CAT(a, b) a##b\n#define CALL(f, x) f(x)\nauto a = CALL(CAT(F_, n), c+d);\n",
            "c+d)",
        ),
        (
            "#define S(x) #x\n#define ID(x) x\n#define G() S\nauto a = ID(G())(a+b);\n",
            "(a+b)",
        ),
        (
            "#define S(x) #x\n#define ID(x) x\n#define G() S\n#define M ID(G())\nauto a = M(a+b);\n",
            "M(a+b)",
        ),
        (
            "#define S(x) #x\n#define ID(x) x\n#define G() S\n#define K(x) ID(G())(x)\nauto a = K(a+b);\n",
            "K(a+b)",
        ),
        (
            "#define S(x) #x\n#define PROBE() ~, S\n#define SECOND(a, b, ...) b\n#define CHECK(...) SECOND(__VA_ARGS__, 0)\nauto a = CHECK(PROBE())(a+b);\n",
            "(a+b)",
        ),
        (
            "#define S(x, ...) #__VA_OPT__(x)\nauto a = S(a+b, c+d);\n",
            "S(a+b, c+d)",
        ),
        (
            "#define ST(x) #x\n#define F(x, ...) __VA_OPT__(S)##T(x)\nauto a = F(a+b, 1);\n",
            "F(a+b, 1)",
        ),
        (
            "#define S(x) #x\n#define I(x) x\n#define C(a, b) a##b\n#define F(m) I(m(C(S, )))(a+b)\nauto s = F(I);\n",
            "(a+b)",
        ),
        (
            "#define S(x) #x\n#define I(x) x\n#define C(a, b) a##b\n#define V(a, ...) I(__VA_OPT__(C(S, )))(a+b)\nauto s = V(1, 1);\n",
            "(a+b)",
        ),
        (
            "#define S(x) #x\n#define I(x) x\n#define C(a, b) a##b\n#define EX(x) x\n#define G2(q) I(E##q(C(S, )))(a+b)\nauto s = G2(X);\n",
            "(a+b)",
        ),
        (
            "#define S(x) #x\n#define I(x) x\n#define C(a, b) a##b\n#define F(m) I(m(S))(a+b)\nauto s = F(I);\n",
            "(a+b)",
        ),
        (
            "#define S(a, b) #b\n#define G(...) S(__VA_ARGS__)\nauto s = G(1, a+b);\n",
            "a+b)",
        ),
        (
            "#define S(a, ...) #__VA_ARGS__\n#define G(...) S(__VA_ARGS__)\nauto s = G(1, a+b);\n",
            "a+b)",
        ),
        (
            "#define S(a, b, c) #c\n#define G(x, ...) S(x, __VA_ARGS__)\nauto s = G(1, 2, a+b);\n",
            "a+b)",
        ),
        (
            "#define S(a, b) #b\n#define G(...) S(__VA_ARGS__)\n#define Y 1, c+d\nauto s = G(Y);\n",
            "1, c+d",
        ),
        (
            "#define S(a, b) #b\n#define G(x) S(x)\n#define Z() 1, a+b\nauto s = G(Z());\n",
            "1, a+b",
        ),
        (
            "#ifdef NOPE\n#define FAIL(...)\n#else\n#define FAIL(f, l, x) g(#x)\n#endif\nint z = FAIL(1, 2, c+d);\n",
            "c+d)",
        ),
        (
            "#define S(...) #__VA_ARGS__\n#define G(a, ...) S(a, ##__VA_ARGS__)\nauto s = G(a+b,c+d);\n",
            "G(a+b,c+d)",
        ),
        (
            "#define S2(x) #x\n#define AS() S##2(c*d)\nauto s = AS();\n",
            "S##2(c*d)",
        ),
        (
            "#define S(x) #x\n#define ID(x) x\n#define F(x) ID(x)(c+d)\nauto s = F(S);\n",
            "ID(x)(c+d)",
        ),
        (
            "#define S(...) #__VA_OPT__(a+b)\nauto s = S(1);\n",
            "#__VA_OPT__(a+b)",
        ),
        (
            "#define S(...) #__VA_OPT__(1,c+d __VA_ARGS__)\nauto s = S(a+b);\n",
            "#__VA_OPT__(1,c+d __VA_ARGS__)",
        ),
    ] {
        keeps("", code, text);
    }
    let code = format!("#define S(x) #x\n{paste}int CAT(a,b) = c+d;\n");
    keeps("", &code, "int CAT(a, b) = c + d;");
    let code = "#define S(x) #x\n#define NAME(t, x) other_##t(x)\nint a = NAME(b,c+d);\n";
    keeps("", code, "NAME(b, c + d)");
}

#[test]
fn a_paste_that_makes_no_quoting_macro_leaves_other_macros_alone() {
    let code = "#define LOG(x) f(#x)\n#define OP_LABEL(name) case name:\n#define ENTRY(name) &&OP_##name,\n#define OPS(V) V(A) V(B)\n#define LIMIT 4*1024\nvoid *table[] = {OPS(ENTRY)};\n";
    keeps("", code, "#define LIMIT 4 * 1024\n");
    let code =
        "#define S(x) #x\n#define M S\n#define T(l, x) log(l, M(x))\nvoid f() { T(a+b, c+d); }\n";
    keeps("", code, "T(a + b, c+d)");
}

#[test]
fn arguments_before_a_quoted_one_are_formatted() {
    for (code, text) in [
        (
            "#define CHECK(a, b) f(a, #b)\n#define ONE(p) CHECK(p*2, c)\nint x = ONE(a+b);\n",
            "#define ONE(p) CHECK(p * 2, c)\nint x = ONE(a + b);\n",
        ),
        (
            "#define EXPECT(cond, msg) if (!(cond)) fail(#msg)\n#define MAX(a, b) max(a, b)\n#define LIMIT(x) MAX(x, 10)\nvoid f() { EXPECT(LIMIT(a*b)+1<c*d, too big); }\n",
            "EXPECT(LIMIT(a * b) + 1 < c * d, too big)",
        ),
        (
            "#define CHECK(a, b) f(a, #b)\n#define LOG(...) printf(__VA_ARGS__)\n#define SET(a, b) (a) = (b)\n#define ONE(p) CHECK(SET(p, 1), c)\nint x = ONE(a+b);\n",
            "int x = ONE(a + b);\n",
        ),
    ] {
        keeps("", code, text);
    }
}

#[test]
fn a_call_that_starts_in_each_branch_keeps_its_text() {
    let code =
        "#define Q(x) #x\nconst char *s =\n#if 1\n    Q(a+b\n#else\n    Q(c+d\n#endif\n    );\n";
    keeps("", code, "Q(a+b\n#else\n    Q(c+d\n");
}

#[test]
fn a_path_that_a_macro_puts_into_an_include_keeps_its_spelling() {
    for (code, text) in [
        (
            "#define HDR(x) <foo/x.h>\n#define HH HDR(a-b)\n#include HH\n",
            "HDR(a-b)",
        ),
        (
            "#define HDR(x) <foo-x/x.h>\n#include HDR(a-b)\n",
            "HDR(a-b)",
        ),
        ("#define HDR <a-b/c-d.h>\n#  include HDR\n", "<a-b/c-d.h>"),
    ] {
        keeps("", code, text);
    }
}

#[test]
fn a_name_put_together_for_a_class_does_not_keep_the_spaces_of_other_macros() {
    let code = "#define NAME(x) #x\n#define CLASS(a, b) a##_##b##_Test\n#define TEST(a, b) struct CLASS(a, b) { CLASS(a, b)(int x=1); }\n";
    keeps("", code, "CLASS(a, b)(int x = 1);");
}

#[test]
fn an_else_behind_a_macro_keeps_its_if() {
    for (head, alternative) in [
        ("#define NOP(x)\n", "NOP(c) else g(2);"),
        ("#define NOTHING\n", "NOTHING else g(2);"),
        ("#define nothing\n", "nothing else g(2);"),
        ("#define NOTHING\n#define E NOTHING else\n", "E g(2);"),
        ("#define NOP(x)\n#define E NOP(1) else\n", "E g(2);"),
        ("#define EE(k) k\n", "EE(else) g(2);"),
    ] {
        for start in ["if (a)", "while (a)"] {
            let code = format!(
                "{head}void f() {{\n  {start}\n    if (b)\n      g(1);\n  {alternative}\n}}\n"
            );
            let output = result(INSERT, &code).unwrap_or_default();
            assert!(!output.contains(&format!("{start} {{")), "{output}");
        }
    }
}

#[test]
fn a_nested_body_before_a_macro_for_else_is_accepted() {
    let head = "#define ELSE else\n";
    let body = "if (a) { while (b) { g(1); } } ELSE { c = d; }";
    keeps(
        REMOVE,
        &format!("{head}void f() {{ {body} }}\n"),
        "if (a) {",
    );
}

#[test]
fn a_macro_of_the_file_keeps_the_parentheses_of_its_arguments() {
    let head = "#define check(x) g(x)\n";
    for kind in ["MultipleParentheses", "ReturnStatement"] {
        let options = format!("RemoveParentheses: {kind}\n");
        for body in ["check((va));", "va = check((va));", "check((va), 1);"] {
            keeps(&options, &format!("{head}void f() {{ {body} }}\n"), body);
        }
    }
}

#[test]
fn a_macro_that_ends_a_loop_keeps_the_braces_before_it() {
    let head = "#define UNTIL(c) while (!(c))\n";
    for (options, body, text) in [
        (INSERT, "if (e) do a(); UNTIL(x); g();", "do\n"),
        (
            INSERT,
            "if (e) do { a(); } UNTIL(x); g();",
            "if (e)\n    do {",
        ),
        (REMOVE, "do { a(); } UNTIL(x); g();", "do {"),
    ] {
        keeps(options, &format!("{head}void f() {{ {body} }}\n"), text);
    }
}

#[test]
fn options_that_rewrite_code_leave_quoted_text_alone() {
    let head = "#define S(...) f(#__VA_ARGS__, __VA_ARGS__)\n";
    for (options, text) in [
        ("NumericLiteralCase:\n  HexDigit: Lower\n", "0XAB"),
        ("IntegerLiteralSeparator:\n  Decimal: 3\n", "1000000"),
        ("QualifierAlignment: Right\n", "const int"),
        ("QualifierAlignment: Left\n", "int const x"),
        (INSERT, "[&] { if (a) b(); c(); }"),
        (INSERT, "[&] { if (a) b(); }"),
        (REMOVE, "({ if (a) { b+c; } })"),
        (
            "RemoveParentheses: ReturnStatement\n",
            "[&] { return (a); }",
        ),
        ("RemoveSemicolon: true\n", "[&] { a();; }"),
    ] {
        keeps(options, &format!("{head}void f() {{ S({text}); }}\n"), text);
    }
    keeps(
        "NumericLiteralCase:\n  HexDigit: Lower\n",
        &format!("{head}int a = 0xAB;\nint b = S(0xAB);\n"),
        "int a = 0xab;\nint b = S(0xAB);",
    );
}

#[test]
fn no_line_ends_inside_a_quoted_word_pair() {
    let head = "#define L(f, ...) printf(f, #__VA_ARGS__)\n#define X(x) #x\n";
    let options = "ColumnLimit: 0\nBinPackArguments: false\n";
    keeps(
        options,
        &format!("{head}void f() {{ L(\"%s\",\na,b); }}\n"),
        "a,b",
    );
    keeps(
        "ColumnLimit: 0\n",
        &format!("{head}auto a = X(a\n?b:c);\n"),
        "?b:c",
    );
}

#[test]
fn a_block_may_end_with_a_directive() {
    for options in [INSERT, REMOVE] {
        for directive in ["#pragma foo\n", "#ifdef A\n#endif\n"] {
            let code =
                format!("void f() {{\n  for (;;) if (y) {{ b();\n{directive}}}\n  g();\n}}\n");
            keeps(options, &code, "g();");
        }
    }
}

#[test]
fn a_loop_whose_condition_is_a_macro_call_keeps_its_block() {
    for options in [INSERT, REMOVE] {
        let code = "void f() {\n  while LIKELY(x) {\n    g();\n    h();\n  }\n}\n";
        assert_eq!(result(options, code), result("", code));
    }
}

#[test]
fn many_macros_that_quote_are_read_once() {
    let macros = |count: usize| {
        let mut code = String::new();
        for index in 0..count {
            let _ = writeln!(code, "#define Q{index}(x) #x");
        }
        for index in 0..count {
            let _ = writeln!(code, "#define A{index}(a, b) a##_mid{index}_##b(a)");
            let _ = writeln!(code, "#define q_mid{index}_r(x) #x");
        }
        code.push_str("#define ALL(p)");
        for index in 0..count {
            let _ = write!(code, " Q{index}(p)");
        }
        code.push('\n');
        code
    };
    let style =
        rasp_cfamily::presets::predefined_style("LLVM", rasp_cfamily::style::LanguageKind::Cpp)
            .unwrap();
    growth::in_a_straight_line("macros", 1500, macros, |code| {
        let difference = first_difference(&style, code, &code.replace("(p)", "( p )"));
        assert_eq!(difference.map(|_| ()), None);
    });
}

#[test]
fn the_first_line_of_a_kept_body_keeps_its_backslash_in_the_column_of_the_others() {
    let code = "#define S(x) \"%\" #x\n#define PART(f, n) Part##f(S, n)\n#define TESTF(n, code) \\\n  void n() {           \\\n    use(code);         \\\n  }\n#define ONE(F) TESTF(F, PART(F, type))\nONE(Int)\n";
    keeps("", code, code);
}
