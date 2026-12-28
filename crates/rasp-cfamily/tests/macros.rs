mod common;

use common::formatted;
use rasp_cfamily::budget::Limits;
use rasp_cfamily::presets::predefined_style;
use rasp_cfamily::style::{FormatStyle, LanguageKind};
use rasp_cfamily::verify::first_difference;

const REMOVE: &str = "RemoveBracesLLVM: true\n";
const INSERT: &str = "InsertBraces: true\n";
const TWO: &str = "#define TWO(x) a(x); b(x)\n";
const CHECK: &str = "#define CHECK(x) if (x) h()\n";

fn result(options: &str, code: &str) -> Result<String, String> {
    let config = format!("BasedOnStyle: LLVM\n{options}");
    formatted(&config, "x.cpp", code, Limits::default()).map_err(|failure| failure.to_string())
}

fn becomes(options: &str, code: &str, wanted: &str) {
    assert_eq!(result(options, code), Ok(wanted.to_owned()), "{code}");
}

fn stays(options: &str, code: &str) {
    becomes(options, code, code);
}

fn in_function(head: &str, body: &str) -> String {
    format!("{head}void f() {{\n{body}\n}}\n")
}

#[cfg(test)]
fn defined(head: &str) -> String {
    result("", head).unwrap()
}

#[test]
fn braces_around_a_macro_of_the_file_stay() {
    for (head, body) in [
        (TWO, "  if (c) {\n    TWO(x);\n  }"),
        (TWO, "  for (;;) {\n    TWO(x);\n  }"),
        (TWO, "  while (c) {\n    if (d)\n      TWO(x);\n  }"),
        (
            CHECK,
            "  if (a) {\n    CHECK(x);\n  } else {\n    g();\n  }",
        ),
        ("#define both a(); b()\n", "  if (c) {\n    both;\n  }"),
        (
            "#define two(x) a(x); b(x)\n",
            "  if (c) {\n    x = two(x);\n  }",
        ),
        (
            "#define two(x) a(x); b(x)\n#define again(x) two(x)\n",
            "  if (c) {\n    x = again(x);\n  }",
        ),
        ("#define END )\n", "  if (c) {\n    g(x END;\n  }"),
    ] {
        stays(REMOVE, &in_function(&defined(head), body));
    }
}

#[test]
fn no_braces_come_around_a_macro_of_the_file() {
    for (head, body) in [
        (TWO, "  if (c)\n    TWO(x);"),
        (TWO, "  for (;;)\n    TWO(x);"),
        (TWO, "  while (c)\n    if (d)\n      TWO(x);"),
        (CHECK, "  if (a)\n    CHECK(x);\n  else\n    CHECK(y);"),
        ("#define both a(); b()\n", "  if (c)\n    both;"),
        ("#define two(x) a(x); b(x)\n", "  if (c)\n    x = two(x);"),
    ] {
        stays(INSERT, &in_function(&defined(head), body));
    }
}

#[test]
fn a_macro_of_another_file_keeps_its_braces() {
    for call in [
        "CHECK(x);",
        "LOG(INFO) << x;",
        "BOTH;",
        "LOG(x)",
        "each(a, b) { c(); }",
        "run(a; b);",
    ] {
        stays(
            REMOVE,
            &in_function("", &format!("  if (c) {{\n    {call}\n  }}\n  g();")),
        );
        stays(
            INSERT,
            &in_function("", &format!("  if (c)\n    {call}\n  g();")),
        );
    }
}

#[test]
fn a_macro_after_an_attribute_keeps_its_braces() {
    stays(
        REMOVE,
        &in_function("", "  if (c) [[likely]] {\n    CHECK(x);\n  }\n  g();"),
    );
    stays(
        INSERT,
        &in_function("", "  if (c) [[likely]]\n    CHECK(x);\n  g();"),
    );
}

#[test]
fn a_call_without_a_semicolon_keeps_its_braces() {
    stays(
        REMOVE,
        &in_function("", "  if (c) {\n    list_add(x)\n  }\n  g();"),
    );
    stays(
        REMOVE,
        &in_function("", "  if (c) {\n    return LOG(x)\n  }\n  g();"),
    );
}

#[test]
fn braces_around_other_statements_still_change() {
    for (braced, bare) in [
        (
            "  if (c) {\n    x = MAX(a, b);\n  }",
            "  if (c)\n    x = MAX(a, b);",
        ),
        ("  if (c) {\n    g(NULL);\n  }", "  if (c)\n    g(NULL);"),
        (
            "  if (c) {\n    return NULL;\n  }",
            "  if (c)\n    return NULL;",
        ),
        (
            "  if (c) {\n    FOO = c ? A(x) : B(y);\n  }",
            "  if (c)\n    FOO = c ? A(x) : B(y);",
        ),
        ("  if (c) {\n    a::B(x);\n  }", "  if (c)\n    a::B(x);"),
        (
            "  if (c) {\n    g([] { TWO(x); });\n  }",
            "  if (c)\n    g([] { TWO(x); });",
        ),
        ("  if (c) {\n    one(x);\n  }", "  if (c)\n    one(x);"),
    ] {
        let (braced, bare) = (in_function(TWO, braced), in_function(TWO, bare));
        let head = defined(TWO);
        let wanted = |code: &str| code.replacen(TWO, &head, 1);
        becomes(REMOVE, &braced, &wanted(&bare));
        becomes(INSERT, &bare, &wanted(&braced));
    }
}

#[test]
fn only_the_block_with_the_macro_keeps_its_braces() {
    becomes(
        REMOVE,
        "void f() {\n  if (a) {\n    for (;;) {\n      CHECK(x);\n    }\n  }\n  if (b) {\n    g();\n  }\n}\n",
        "void f() {\n  if (a) {\n    for (;;) {\n      CHECK(x);\n    }\n  }\n  if (b)\n    g();\n}\n",
    );
    becomes(
        INSERT,
        "void f() {\n  if (a)\n    CHECK(x);\n  else\n    g();\n}\n",
        "void f() {\n  if (a)\n    CHECK(x);\n  else {\n    g();\n  }\n}\n",
    );
}

#[cfg(test)]
fn style(change: impl Fn(&mut FormatStyle)) -> FormatStyle {
    let mut style = predefined_style("LLVM", LanguageKind::Cpp).unwrap();
    change(&mut style);
    style
}

fn differs(style: &FormatStyle, before: &str, after: &str) {
    for (before, after) in [(before, after), (after, before)] {
        assert!(
            first_difference(style, before, after).is_some(),
            "{before}{after}"
        );
    }
}

#[test]
fn the_guard_sees_braces_that_move_around_a_macro() {
    let removes = style(|style| style.remove_braces_llvm = true);
    let inserts = style(|style| style.insert_braces = true);
    for style in [&removes, &inserts] {
        for (head, braced, bare) in [
            (TWO, "if (c) { TWO(x); }", "if (c) TWO(x);"),
            (
                CHECK,
                "if (a) { CHECK(x); } else { g(); }",
                "if (a) CHECK(x); else g();",
            ),
            (
                "",
                "if (a) { CHECK(x); } else { g(); }",
                "if (a) CHECK(x); else g();",
            ),
            ("", "while (a) { LOG(x) }", "while (a) LOG(x)"),
        ] {
            differs(
                style,
                &format!("{head}void f() {{ {braced} g(); }}\n"),
                &format!("{head}void f() {{ {bare} g(); }}\n"),
            );
        }
        let same = first_difference(
            style,
            "void f() { if (c) { g(x); } }\n",
            "void f() { if (c) g(x); }\n",
        );
        assert_eq!(same, None);
    }
}

#[test]
fn the_guard_sees_a_joined_line_in_a_raw_string() {
    let style = style(|_| {});
    differs(&style, "auto a = R\"(b\\\nc)\";\n", "auto a = R\"(bc)\";\n");
    assert_eq!(first_difference(&style, "int a\\\nb;\n", "int ab;\n"), None);
}

#[test]
fn an_argument_that_becomes_text_keeps_its_spaces() {
    let head = "#define S(x) #x\n";
    for code in [
        "const char *a = S(a+b);\n",
        "const char *a = S(a + b) S(a+ b) S(f (x));\n",
        "const char *a = S((a,b), c);\n",
        "const char *a = S(<sys/types.h>);\n",
        "const char *a = S(a b  c);\n",
    ] {
        let wanted = code.replace("b  c", "b c");
        becomes("", &format!("{head}{code}"), &format!("{head}{wanted}"));
    }
    becomes(
        "",
        &format!("{head}int a=1+1;const char*b=S( a+b );\n"),
        &format!("{head}int a = 1 + 1;\nconst char *b = S(a+b);\n"),
    );
}

#[test]
fn text_is_kept_through_other_macros_of_the_file() {
    let head = "#define S(x) #x\n#define X(x) S(x)\n";
    stays(
        "",
        &format!("{head}#define VERSION 3-rc1\nauto a = X(VERSION);\n"),
    );
    stays(
        "",
        &format!("{head}#define BASE 3-rc1\n#define ALL BASE-x\nauto a = X(ALL);\n"),
    );
    becomes(
        "",
        &format!("{head}#define VERSION 3-rc1\nauto a = S(VERSION);\n"),
        &format!("{head}#define VERSION 3 - rc1\nauto a = S(VERSION);\n"),
    );
    stays(
        "",
        "#define L(...) log(#__VA_ARGS__)\nvoid f() { L(a,b, c==d); }\n",
    );
    stays(
        "",
        "#define L(a, rest...) log(#rest)\nvoid f() { L(a + b, c,d==e); }\n",
    );
    becomes(
        "",
        "#define L(a, b) log(a, #b)\nvoid f() { L(a+b, a+b); }\n",
        "#define L(a, b) log(a, #b)\nvoid f() { L(a + b, a+b); }\n",
    );
}

#[test]
fn a_string_or_block_that_becomes_text_is_left_alone() {
    let words = "a word ".repeat(16);
    stays(
        "",
        &format!("#define S(x) #x\nauto a = S(\n    \"{words}\");\n"),
    );
    stays("", "#define S(x) #x\nauto a = S([]{ a+b; c(); });\n");
}

#[test]
fn a_long_argument_breaks_only_where_a_space_was() {
    let sum = vec!["value"; 20].join("+");
    let spaced = vec!["value"; 20].join(" + ");
    let head = "#define S(x) #x\n";
    let output = result("", &format!("{head}auto a = S({sum});\n")).unwrap();
    assert!(output.contains(&sum), "{output}");
    let output = result("", &format!("{head}auto a = S({spaced});\n")).unwrap();
    assert!(output.lines().all(|line| line.len() <= 80), "{output}");
}

#[test]
fn the_guard_sees_changed_text_of_an_argument() {
    let style = style(|_| {});
    let head = "#define S(x) #x\n";
    differs(
        &style,
        &format!("{head}S(a+b);\n"),
        &format!("{head}S(a + b);\n"),
    );
    differs(
        &style,
        &format!("{head}S(\"ab\");\n"),
        &format!("{head}S(\"a\" \"b\");\n"),
    );
    let same = first_difference(
        &style,
        &format!("{head}S(a + b);\n"),
        &format!("{head}S( a  +\n  b );\n"),
    );
    assert_eq!(same, None);
}

#[cfg(test)]
fn moves_a_line(code: &str) {
    let reason = result("", code).expect_err(code);
    assert!(reason.contains("__LINE__"), "{code}: {reason}");
}

#[test]
fn a_file_that_reads_its_line_numbers_keeps_them() {
    moves_a_line("int a;\n\n\n\nint b = __LINE__;\n");
    moves_a_line("#define WHERE __LINE__\nint a;\n\n\n\nint b = WHERE;\n");
    moves_a_line(
        "#define AT(x) x, __LINE__\n#define LOG(x) f(AT(x))\n\n\n\nvoid g() { LOG(1); }\n",
    );
    moves_a_line("#define LOG(x) f(x, __LINE__)\nvoid g() {\n  LOG(1);  LOG(2);\n}\n");
    becomes(
        "",
        "int b = __LINE__;\nint a;\n\n\n\nint c;\n",
        "int b = __LINE__;\nint a;\n\nint c;\n",
    );
    becomes(
        "",
        "int a;\n\n\n\n#define WHERE __LINE__\n",
        "int a;\n\n#define WHERE __LINE__\n",
    );
    stays("", "int a;\n\nint b = __LINE__;\n");
}

#[test]
fn a_directive_that_only_names_a_macro_reads_no_line_number() {
    let head = "#define WHERE(x) f(x, __LINE__)\n";
    for directive in [
        "#ifdef WHERE",
        "#ifndef WHERE",
        "#if defined(WHERE)",
        "#if defined WHERE && A",
        "#if A || !defined(WHERE)",
        "#if A\n#elif defined(WHERE)",
        "#if A\n#elifdef WHERE",
        "#if A\n#elifndef WHERE",
        "#if A\n#undef WHERE",
    ] {
        becomes(
            "",
            &format!("{head}int a;\n\n\n\n{directive}\nint b;\n#endif\n"),
            &format!("{head}int a;\n\n{directive}\nint b;\n#endif\n"),
        );
        moves_a_line(&format!(
            "{head}int a;\n\n\n\n{directive}\nint b = WHERE(1);\n#endif\n"
        ));
    }
    moves_a_line("#define WHERE __LINE__\nint a;\n\n\n\n#if WHERE > 5\nint b;\n#endif\n");
    moves_a_line(
        "#define WHERE __LINE__\nint a;\n\n\n\n#if defined(A) && WHERE > 5\nint b;\n#endif\n",
    );
    moves_a_line("#define WHERE(x) __LINE__\nint a;\n\n\n\nint b = defined(WHERE(1));\n");
}

#[test]
fn the_spaces_around_a_paste_never_become_text() {
    let head = "#define S(x) #x\n#define T(x) S(x)\n";
    for (written, wanted) in [
        ("T(a## _ ##b)", "T(a##_##b)"),
        ("T(y[a  ##  b])", "T(y[a##b])"),
        ("T(y a ## b+c)", "T(y a##b+c)"),
    ] {
        becomes(
            "",
            &format!("{head}#define M(a, b) {written}\n"),
            &format!("{head}#define M(a, b) {wanted}\n"),
        );
    }
    stays("", &format!("{head}char s[] = T(a## _ ##b);\n"));
    stays(
        "",
        "#define S(...) #__VA_ARGS__\n#define T(...) S(__VA_ARGS__)\n#define M(a, ...) T(a, ## __VA_ARGS__)\n",
    );
}

#[test]
fn a_quoting_macro_that_is_passed_on_by_name_gets_its_own_layout() {
    let list = "#define LIST(HOW) HOW(a+b) HOW(c)\n";
    let written = "#define SHOW(x) case x: return #x;\n";
    let wanted = "#define SHOW(x)                                                                \\\n  \
         case x:                                                                      \\\n    \
         return #x;\n";
    for head in [list, "#include \"list.h\"\n"] {
        becomes(
            "",
            &format!("{head}{written}LIST(SHOW)\n"),
            &format!("{head}{wanted}LIST(SHOW)\n"),
        );
    }
    let passed_as_a_list = "#define PAIR(x) x, #x\nLIST(PAIR)\n";
    becomes(
        "",
        &format!("{list}{passed_as_a_list}{written}LIST(SHOW)\n"),
        &format!("{list}{passed_as_a_list}{wanted}LIST(SHOW)\n"),
    );
    stays("", "LIST(SHOW, a+b)\n#define SHOW(x) f(#x)\n");
    let quoting = "#define S(x) #x\n#define T(x) S(x)\n#define SHOW(x) x+1\n";
    for head in [
        "#define LIST(HOW) T(HOW(a))\n",
        "#define LIST(...) T(__VA_ARGS__(a))\n",
        "#define NEXT(HOW) T(HOW(a))\n#define LIST(HOW) NEXT(HOW)\n",
    ] {
        stays("", &format!("{quoting}{head}char s[] = LIST(SHOW);\n"));
    }
    stays("", &format!("{quoting}char s[] = T(SHOW(a+b));\n"));
}

#[test]
fn only_a_macro_that_can_hand_a_name_on_protects_the_calls_around_it() {
    let show = "#define SHOW(x) f(#x)\n";
    becomes(
        "",
        &format!("{show}EVENT(a+b, PRINT(c+d, LIST(e+f, SHOW)));\n"),
        &format!("{show}EVENT(a + b, PRINT(c + d, LIST(e+f, SHOW)));\n"),
    );
    let pick = "#define PICK(x) x\n";
    stays("", &format!("{pick}{show}EVENT(a+b, PICK(SHOW));\n"));
    becomes(
        "",
        &format!("{pick}{show}EVENT(a+b, PICK(SHOW) + 1);\n"),
        &format!("{pick}{show}EVENT(a + b, PICK(SHOW) + 1);\n"),
    );
}
