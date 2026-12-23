mod common;

use common::formatted;
use rasp_cfamily::budget::Limits;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

fn result(options: &str, name: &str, code: &str) -> Result<String, String> {
    let config = format!("BasedOnStyle: LLVM\n{options}");
    formatted(&config, name, code, Limits::default()).map_err(|failure| failure.to_string())
}

fn becomes(options: &str, name: &str, code: &str, wanted: &str) {
    assert_eq!(result(options, name, code), Ok(wanted.to_owned()), "{code}");
}

fn stays(options: &str, code: &str) {
    becomes(options, "x.cpp", code, code);
}

fn refused(options: &str, code: &str) {
    let reason = result(options, "x.cpp", code).expect_err(code);
    assert!(
        reason.starts_with("formatting would change the code"),
        "{code}: {reason}"
    );
}

#[test]
fn a_file_path_in_a_macro_keeps_its_bytes() {
    stays("", "#define P <my-x/b.h> /* c */\n");
    stays("", "#define P <freetype/types.h> // types\n");
    becomes(
        "",
        "x.cpp",
        "#define LESS(a, b) a<b/c>d\n",
        "#define LESS(a, b) a<b / c> d\n",
    );
    stays("", "#embed <my-data/logo.png>\n");
    stays("", "#include FIND(<my-x/b.h>)\n");
    refused("", "#define H(x) <x>\n#include H(sys/types.h)\n");
    stays("", "#include /* x */ <a/b-c.h>\n");
    stays("", "#pragma include_alias(<a-b/c.h>, <d.h>)\n");
}

#[test]
fn lines_of_assembly_are_never_joined() {
    refused("", "void f() {\n  __asm int 3\n  x = 1;\n}\n");
    refused("", "int f() {\n  __asm mov y, eax\n  return;\n}\n");
    refused("", "asm int foo() {\n  li r3, 1\n  blr\n}\n");
    stays(
        "",
        "void f() {\n  __asm {\n    mov eax, 1\n    mov ebx, 2\n  }\n}\n",
    );
    stays("", "void f() { __asm nop }\n");
    becomes(
        "",
        "x.cpp",
        "void f() { asm(\"nop\"); __asm__ volatile(\"nop\" : : : \"memory\"); }\n",
        "void f() {\n  asm(\"nop\");\n  __asm__ volatile(\"nop\" : : : \"memory\");\n}\n",
    );
}

#[test]
fn the_text_of_a_pragma_is_not_split() {
    let text = "a long text ".repeat(9);
    let code = format!("_Pragma(\"{text}\") int x;\n");
    let output = result("", "x.cpp", &code).unwrap();
    assert!(output.contains(&text), "{output}");
}

#[test]
fn a_trigraph_is_not_torn_apart() {
    refused("", "??=define X 1\nint y;\n");
}

#[test]
fn arguments_of_a_macro_keep_their_parentheses() {
    let options = "RemoveParentheses: ReturnStatement\n";
    stays(options, "MOCK_METHOD(int, Foo, (int), (override));\n");
    stays(options, "int a = ELEMENT(0, (a));\n");
    refused(options, "#define str(x) #x\nconst char *a = str((a));\n");
    becomes(
        options,
        "x.cpp",
        "int f() { return (a) /* c */; }\n",
        "int f() { return a /* c */; }\n",
    );
    becomes(
        options,
        "x.cpp",
        "decltype(auto) g() { return (y); }\nint f() { return (y); }\n",
        "decltype(auto) g() { return (y); }\nint f() { return y; }\n",
    );
}

#[test]
fn a_qualifier_does_not_split_a_class_key_from_its_name() {
    let options = "QualifierAlignment: Left\n";
    stays(options, "enum X const e = A;\n");
    stays(options, "union X const &e = b;\n");
    stays(options, "void f(enum N::X const e);\n");
    becomes(
        options,
        "x.cpp",
        "typename A<T>::template B<int> const &x;\n",
        "const typename A<T>::template B<int> &x;\n",
    );
    becomes(
        options,
        "x.cpp",
        "std::array<int, (3 > 2)> const a;\n",
        "const std::array<int, (3 > 2)> a;\n",
    );
}

#[test]
fn numbers_stay_valid_when_they_are_formatted_again() {
    becomes(
        "IntegerLiteralSeparator: {Decimal: 3, Hex: 2}\nNumericLiteralCase: {Suffix: Upper}\n",
        "x.cpp",
        "auto a = 1i64;\nauto b = 1000i32;\nauto c = 0x123i64;\nauto d = 1000000ns;\n",
        "auto a = 1I64;\nauto b = 1'000I32;\nauto c = 0x1'23I64;\nauto d = 1'000'000ns;\n",
    );
}

#[test]
fn a_number_in_a_file_name_is_not_formatted() {
    stays(
        "NumericLiteralCase: {HexDigit: Upper, Suffix: Upper}\n",
        "#include <2geom/x.h>\n#include <3ds.h>\n",
    );
}

#[test]
fn a_struct_keeps_its_semicolon() {
    let options = "RemoveSemicolon: true\n";
    refused(options, "struct D : decltype(foo()) { int x; }; int y;\n");
    becomes(
        options,
        "x.cpp",
        "class C { C() : x{1} {}; int y{3}; };\n",
        "class C {\n  C() : x{1} {}\n  int y{3};\n};\n",
    );
    becomes(
        options,
        "x.cpp",
        "class C : D {\npublic:\n  void f() OVERRIDE { g(); };\n  int y;\n};\n",
        "class C : D {\npublic:\n  void f() OVERRIDE { g(); }\n  int y;\n};\n",
    );
}

#[test]
fn an_enum_gets_no_comma_after_a_macro_that_lists_values() {
    let options = "EnumTrailingComma: Insert\n";
    stays(options, "enum F { LIST(X) };\n");
    stays(options, "enum F { A, LIST(X) };\n");
    becomes(
        options,
        "x.cpp",
        "enum F { A = f(1) };\n",
        "enum F {\n  A = f(1),\n};\n",
    );
}

#[test]
fn only_headers_are_included_once() {
    stays("", "#include \"x.def\"\n#include \"x.def\"\n");
    becomes(
        "",
        "x.cpp",
        "#include \"x.h\"\n#include \"x.h\"\n#include <vector>\n#include <vector>\n",
        "#include \"x.h\"\n#include <vector>\n",
    );
}

#[test]
fn stars_around_words_of_a_comment_are_not_lost() {
    let long = "Some long enough first line of the comment that goes beyond the eighty columns.";
    refused(
        "",
        &format!("/* {long}\n   **Note** this is important */\n"),
    );
}

#[test]
fn code_inside_a_string_is_checked_too() {
    let google = "BasedOnStyle: Google\n";
    let text = |code: &str| {
        formatted(google, "x.cpp", code, Limits::default()).map_err(|failure| failure.to_string())
    };
    assert!(text("const char* a = R\"cc(int a = b <<< c;)cc\";\n").is_err());
    let words = "a comment that is longer than the limit of eighty columns and has to be broken";
    let output = text(&format!("const char* a = R\"cpp(\n// {words}\n)cpp\";\n")).unwrap();
    assert!(output.contains("\n  // broken\n"), "{output}");
}

#[test]
fn inserted_braces_are_accepted_around_every_statement() {
    let options = "InsertBraces: true\n";
    for (code, wanted) in [
        (
            "if (x)\n  return; // nothing to do\n// the normal case\ng();\n",
            "if (x) {\n  return; // nothing to do\n}\n// the normal case\ng();\n",
        ),
        ("if (x)\n  [a b];\n", "if (x) {\n  [a b];\n}\n"),
        (
            "if (x) [[likely]]\n  g();\n",
            "if (x) [[likely]] {\n  g();\n}\n",
        ),
        (
            "foreach (int z, list)\n  g(z);\n",
            "foreach (int z, list) {\n  g(z);\n}\n",
        ),
        ("if (a)\n  LOG(x)\nc();\n", "if (a) {\n  LOG(x)\n}\nc();\n"),
        (
            "for (int i : b)\n  if (c) { };\n",
            "for (int i : b) {\n  if (c) {\n  };\n}\n",
        ),
    ] {
        let output = result(options, "x.mm", &format!("void f() {{\n{code}}}\n")).unwrap();
        let output: String = output.lines().skip(1).filter(|line| *line != "}").fold(
            String::new(),
            |mut out, line| {
                let _ = writeln!(out, "{}", line.strip_prefix("  ").unwrap_or(line));
                out
            },
        );
        assert_eq!(output, wanted, "{code}");
    }
}

#[test]
fn compact_namespaces_replace_the_labels_of_inner_ones() {
    let options = "CompactNamespaces: true\n";
    for label in ["// a::b", "// b", "// end a::b", "// namespace a::b"] {
        becomes(
            options,
            "x.cpp",
            &format!("namespace a {{ namespace b {{\nint x;\nint y;\n}}\n}} {label}\n"),
            "namespace a { namespace b {\nint x;\nint y;\n}} // namespace a::b\n",
        );
    }
}

#[test]
fn many_joined_strings_take_time_in_proportion_to_their_size() {
    let line = "    \"a word and another word and another one \\x41 end\\n\"\n";
    let code = format!("const char *a =\n{};\n", line.repeat(4_000));
    let started = Instant::now();
    assert!(result("", "x.cpp", &code).is_ok());
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_huge_comment_stops_at_the_time_limit() {
    let limits = Limits {
        time: Some(Duration::from_secs(1)),
        ..Limits::default()
    };
    let words = "word ".repeat(100_000);
    for code in [
        format!("/* {words}*/\nint a;\n"),
        format!("// {words}\nint a;\n"),
        format!("const char *a = \"{words}\";\n"),
    ] {
        let started = Instant::now();
        let failure = formatted("BasedOnStyle: LLVM\n", "x.cpp", &code, limits).unwrap_err();
        assert!(failure.to_string().contains("timed out"), "{failure}");
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "{:?}",
            started.elapsed()
        );
    }
}

#[test]
fn a_macro_without_semicolon_ends_where_the_code_is_less_indented() {
    let options = "InsertBraces: true\n";
    for next in ["c();", "++i;", "*i = 3;"] {
        becomes(
            options,
            "x.cpp",
            &format!("void f() {{\n  if (a)\n    LOG(x)\n  {next}\n}}\n"),
            &format!("void f() {{\n  if (a) {{\n    LOG(x)\n  }}\n  {next}\n}}\n"),
        );
    }
    refused(
        options,
        "void f() {\n  if (x)\n    WITH_LOCK(m)\n      g(i);\n  else\n    k();\n}\n",
    );
    refused(
        options,
        "void f() {\n  if (x)\n    FOR_EACH(i, n)\n      g(i);\n}\n",
    );
    refused(
        options,
        "void f() {\n  if (x)\n    __asm { int 3 }\n  g();\n}\n",
    );
    refused(
        "RemoveBracesLLVM: true\n",
        "#define LOG(a)\nvoid f() {\n  if (x) {\n    LOG(a)\n  }\n  g();\n}\n",
    );
}

#[test]
fn a_macro_with_a_body_is_one_statement() {
    let options = "InsertBraces: true\n";
    for body in [
        "list_for_each(a, b) { c(); }",
        "FOO(a) { b(); }",
        "@autoreleasepool {\n      b();\n    }",
        "Q_FOREACH (a, b) {\n      c();\n    }",
    ] {
        let wanted = format!("void f() {{\n  if (x) {{\n    {body}\n  }}\n  g();\n}}\n");
        let code = format!("void f() {{\n  if (x)\n    {body}\n  g();\n}}\n");
        becomes(options, "x.mm", &code, &wanted);
    }
}

#[test]
fn a_file_name_keeps_its_digits_and_signs_in_every_directive() {
    let options = "NumericLiteralCase: {HexDigit: Lower, Prefix: Lower, Suffix: Lower}\n";
    for code in [
        "#if __has_include(<a/3D.h>)\n#endif\n",
        "#embed <a/0XAB.bin>\n",
        "#pragma include_alias(<0XAB.h>, <b.h>)\n",
        "#if __has_embed(<foo-bar/b.bin>)\n#endif\n",
        "#define PARAMS (3, (0, 10, <boost/my-lib/iter.hpp>))\n",
    ] {
        stays(options, code);
    }
}

#[test]
fn an_escape_with_braces_is_never_split() {
    becomes(
        "",
        "x.cpp",
        "const char *s = \"a letter that is written with its name and not as itself, as \\N{LATIN SMALL LETTER E} is\";\n",
        "const char *s = \"a letter that is written with its name and not as itself, as \"\n                \"\\N{LATIN SMALL LETTER E} is\";\n",
    );
}

#[test]
fn a_macro_in_front_of_a_body_keeps_its_semicolon() {
    let options = "RemoveSemicolon: true\n";
    stays(options, "auto g = KOKKOS_LAMBDA(int i) { return h(i); };\n");
    for code in [
        "STRUCT(A) { int a; };\n",
        "static STRUCT(A) { int a; };\n",
        "thread_local STRUCT(A) { int a; };\n",
        "__inline STRUCT(A) { int a; };\n",
        "extern \"C\" STRUCT(A) { int a; };\n",
        "template <class T> STRUCT(A) { int a; };\n",
        "STRUCT(A) ATTR(1) { int a; };\n",
        "int a = SUM(x) { return h(x); };\n",
    ] {
        stays(options, code);
    }
    becomes(
        options,
        "x.cpp",
        "std::vector<int> TEST(int a) { b(); };\n",
        "std::vector<int> TEST(int a) { b(); }\n",
    );
    becomes(
        options,
        "x.cpp",
        "void TEST(int a) { b(); };\n",
        "void TEST(int a) { b(); }\n",
    );
}

#[test]
fn list_macros_in_a_row_get_no_comma() {
    stays(
        "EnumTrailingComma: Insert\n",
        "enum F { LIST(X) LIST2(X) };\n",
    );
    becomes(
        "EnumTrailingComma: Remove\n",
        "x.cpp",
        "enum F { A, B(X), };\n",
        "enum F { A, B(X) };\n",
    );
}

#[test]
fn parentheses_that_make_a_variable_stay() {
    let options = "RemoveParentheses: ReturnStatement\n";
    stays(options, "Widget w((Gadget()));\n");
    for body in [
        "T a(1), b((A()));",
        "decltype(z) x((A()));",
        "alignas(8) T x((A()));",
        "T *p((A()));",
        "for (T x((A())); x;)\n    ;",
        "if (T x((A())); x)\n    ;",
        "std::array<char, N + 1> x((A()));",
        "Matrix<double, 'a'> x((A()));",
        "int n::y((A()));",
        "T x((A(b)[1]));",
        "STACK_OF(X) y((A()));",
        "T alignas(8) x((A()));",
        "__typeof_unqual__(z) x((A()));",
        "T n::m<int>::x((A()));",
        "T (&r)((A()));",
    ] {
        stays(options, &format!("void f() {{\n  {body}\n  g();\n}}\n"));
    }
    stays(
        options,
        "std::vector<int> d((read<int>(in)), read<int>());\n",
    );
    for (code, wanted) in [
        ("x = a * foo((b()));", "x = a * foo(b());"),
        ("foo((c()), (d));", "foo(c(), d);"),
        ("foo(x, b((c())));", "foo(x, b(c()));"),
        ("y = q(a * b((c())));", "y = q(a * b(c()));"),
        ("return foo((b()));", "return foo(b());"),
        ("std::foo((b()));", "std::foo(b());"),
        ("foo<int>((a()));", "foo<int>(a());"),
        ("(*fn)((a()));", "(*fn)(a());"),
        ("x = a > foo((b()));", "x = a > foo(b());"),
        ("return /* d */ (x);", "return /* d */ x;"),
    ] {
        becomes(
            options,
            "x.cpp",
            &format!("int f() {{ {code} }}\n"),
            &format!("int f() {{ {wanted} }}\n"),
        );
    }
}

#[test]
fn only_the_function_with_decltype_auto_keeps_its_parentheses() {
    let options = "RemoveParentheses: ReturnStatement\nAllowShortLambdasOnASingleLine: All\n";
    becomes(
        options,
        "x.cpp",
        "decltype(auto) f() {\n  auto l = [](int x) { return (x); };\n  return (l);\n}\n",
        "decltype(auto) f() {\n  auto l = [](int x) { return x; };\n  return (l);\n}\n",
    );
    becomes(
        options,
        "x.cpp",
        "#define DA decltype(auto)\nint f() { return (x); }\n",
        "#define DA decltype(auto)\nint f() { return x; }\n",
    );
    refused(
        options,
        "#define DA decltype(auto)\nDA f() { return (x); }\n",
    );
}

#[test]
fn a_namespace_named_by_a_macro_gets_its_comment() {
    for name in [
        "std _GLIBCXX_VISIBILITY(default)",
        "NS(b)::c",
        "a [[deprecated]]",
    ] {
        let code = format!("namespace {name} {{\nint x;\nint y;\n}}\n");
        assert!(result("", "x.cpp", &code).is_ok(), "{name}");
    }
}

#[test]
fn equal_includes_with_equal_comments_become_one() {
    becomes(
        "",
        "x.cpp",
        "#include <vector> // keep\n#include <vector> // keep\n",
        "#include <vector> // keep\n",
    );
    becomes(
        "",
        "x.cpp",
        "#include <vector> /* keep */\n#include <vector> /* keep */\n",
        "#include <vector> /* keep */\n",
    );
    stays(
        "",
        "#include <vector> /* one */\n#include <vector> /* two */\n",
    );
}

#[test]
fn raw_strings_without_a_known_name_are_compared_as_they_are() {
    let config = "BasedOnStyle: Google\nInsertBraces: true\nRemoveSemicolon: true\n";
    for (code, wanted) in [
        (
            "auto a = PARSE_TEXT_PROTO(R\"(a: 1)\");\n",
            "auto a = PARSE_TEXT_PROTO(R\"pb(a: 1)pb\");\n",
        ),
        (
            "struct A {\n  std::string f() { return R\"({)\"; };\n  int x;\n};\n",
            "struct A {\n  std::string f() { return R\"({)\"; }\n  int x;\n};\n",
        ),
        (
            "void f() {\n  if (x) foo(R\"(if (a) b; else c)\");\n}\n",
            "void f() {\n  if (x) {\n    foo(R\"(if (a) b; else c)\");\n  }\n}\n",
        ),
    ] {
        let output = formatted(config, "x.cpp", code, Limits::default());
        assert_eq!(
            output.map_err(|failure| failure.to_string()),
            Ok(wanted.to_owned())
        );
    }
}

#[test]
fn parentheses_that_hold_template_arguments_together_stay() {
    let options = "RemoveParentheses: MultipleParentheses\n";
    stays(options, "A<b, (c > d), e> x;\n");
    stays(options, "using X = B<int, (N > 1), int>;\n");
    becomes(
        options,
        "x.cpp",
        "void f() { h(1, (a > b), 2); }\n",
        "void f() { h(1, a > b, 2); }\n",
    );
}

#[test]
fn a_lambda_with_decltype_auto_keeps_its_parentheses() {
    let options = "RemoveParentheses: ReturnStatement\n";
    stays(
        options,
        "auto l = [](auto x) -> decltype(auto) { return (x); };\n",
    );
    becomes(
        options,
        "x.cpp",
        "auto l = [](auto x) -> int { return (x); };\n",
        "auto l = [](auto x) -> int { return x; };\n",
    );
}

#[test]
fn names_in_includes_do_not_shift_the_calls_of_a_macro() {
    let options = "InsertBraces: true\n";
    let head = "#include <LOG.h>\nusing base::LOG;\nvoid f() {\n";
    becomes(
        options,
        "x.cpp",
        &format!("{head}  if (a)\n    LOG(x)\n  c();\n}}\n"),
        &format!("{head}  if (a) {{\n    LOG(x)\n  }}\n  c();\n}}\n"),
    );
    refused(
        options,
        "#include <util/LOCK.h>\nvoid g() {\n  LOCK(m)\n}\nvoid f() {\n  if (a)\n    LOCK(m)\n      c();\n}\n",
    );
}

#[test]
fn nested_calls_with_bodies_are_checked_once() {
    let code = format!(
        "void g() {{\n{}x();{}\n}}\n",
        "if (a) f([] { ".repeat(60),
        " });".repeat(60)
    );
    let started = Instant::now();
    assert!(result("InsertBraces: true\n", "x.cpp", &code).is_ok());
    assert!(started.elapsed() < Duration::from_secs(20));
}

#[test]
fn a_chain_of_macros_is_followed_in_one_walk() {
    let chain: String = (0..20_000).fold(String::new(), |mut code, index| {
        let _ = writeln!(code, "#define A{} A{index}", index + 1);
        code
    });
    let code = format!("#define A0 decltype(auto)\n{chain}A20000 f() {{ return (x); }}\n");
    let started = Instant::now();
    refused("RemoveParentheses: ReturnStatement\n", &code);
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_macro_defined_in_the_file_still_ends_where_the_line_ends() {
    let options = "InsertBraces: true\n";
    let head = "#define LOG(x) puts(x);\n#define TWICE(x) LOG(x) LOG(x)\nvoid f() {\n";
    becomes(
        options,
        "x.cpp",
        &format!("{head}  if (a)\n    LOG(x)\n  c();\n}}\n"),
        &format!("{head}  if (a) {{\n    LOG(x)\n  }}\n  c();\n}}\n"),
    );
}

#[test]
fn a_macro_after_a_wrapped_condition_is_measured_from_its_first_line() {
    let options = "InsertBraces: true\n";
    refused(
        options,
        "void f() {\n  if (a &&\n      b) EACH(i)\n    n++;\n}\n",
    );
    becomes(
        options,
        "x.cpp",
        "void f() {\n  if (a &&\n      b) LOG(i)\n  n++;\n}\n",
        "void f() {\n  if (a && b) {\n    LOG(i)\n  }\n  n++;\n}\n",
    );
}

#[test]
fn a_macro_inside_a_statement_never_takes_the_next_statement() {
    let options = "InsertBraces: true\n";
    for code in [
        "LOG(x) LOG(y)",
        "return LOG(x)",
        "this->EMIT(x)",
        "n::EMIT(x)",
    ] {
        refused(
            options,
            &format!("void f() {{\n  if (a)\n    {code}\n  c();\n}}\n"),
        );
    }
    for next in ["#ifdef X\n  c();\n#endif\n  d();", "  ++n;", "  ::c();"] {
        refused(
            options,
            &format!("void f() {{\n  if (a)\n    this->EMIT(x)\n{next}\n}}\n"),
        );
    }
    let code = "void f() {\n  if (a) return foo(b)\n  and c;\n  g();\n}\n";
    assert!(result(options, "x.cpp", code).is_ok());
}

#[test]
fn a_call_that_goes_on_in_the_next_line_is_not_ended() {
    let options = "InsertBraces: true\n";
    for rest in ["|| bar();", "<< \"m\";", ".m();"] {
        let code = format!("void f() {{\n  if (a) foo(b)\n  {rest}\n  g();\n}}\n");
        assert!(result(options, "x.cpp", &code).is_ok(), "{rest}");
    }
    refused(
        options,
        "void f() {\n  if (a)\n    LOG(x)\n  {\n    b();\n  }\n}\n",
    );
}

#[test]
fn braces_go_around_whole_statements() {
    for (code, wanted) in [
        ("[[fallthrough]];", "[[fallthrough]];"),
        ("decltype(x){}.f();", "decltype(x){}.f();"),
        (
            "__try { b(); } __except (1) { c(); }",
            "__try {\n      b();\n    } __except (1) {\n      c();\n    }",
        ),
    ] {
        becomes(
            "InsertBraces: true\n",
            "x.cpp",
            &format!("void f() {{\n  if (a) {code}\n  g();\n}}\n"),
            &format!("void f() {{\n  if (a) {{\n    {wanted}\n  }}\n  g();\n}}\n"),
        );
    }
}

#[test]
fn other_functions_inside_or_near_decltype_auto_lose_their_parentheses() {
    let options = "RemoveParentheses: ReturnStatement\n";
    for (code, wanted) in [
        (
            "decltype(auto) f() {\n  auto l = [&] mutable { return (x); };\n  return (l);\n}\n",
            "decltype(auto) f() {\n  auto l = [&] mutable { return x; };\n  return (l);\n}\n",
        ),
        (
            "int f(decltype(auto) x) { return (x); }\n",
            "int f(decltype(auto) x) { return x; }\n",
        ),
    ] {
        becomes(options, "x.cpp", code, wanted);
    }
    stays(
        options,
        "auto x = g([](auto x) -> decltype(auto) { return (x); });\n",
    );
}

#[test]
fn a_path_before_a_comment_or_a_joined_line_keeps_its_bytes() {
    for code in [
        "#define P F(<my-x/b.h> /* c */, y)\n",
        "#define P F(<my-x/b.h> z)\n",
    ] {
        stays("", code);
    }
    becomes(
        "",
        "x.cpp",
        "#define P F(<my-x/b.h> \\\n  , y)\n",
        "#define P F(<my-x/b.h>, y)\n",
    );
}

#[test]
fn a_loop_macro_keeps_its_body_in_every_brace_style() {
    let options = "InsertBraces: true\n";
    for code in [
        "if (a) {\n    g();\n  }\n  else EACH(i)\n  {\n    n++;\n  }\n  h();",
        "if (a) WITH_LOCK(m)\n  {\n    n++;\n  }\n  h();",
        "if (a) EACH(i) { n++; }\n  [[maybe_unused]] int k = 0;",
        "if (a) EACH(i) { n++; }\n  [&] { g(); }();",
        "if (a) EACH(i) { if (b) { c(); } }\n  [[maybe_unused]] int k = 0;",
    ] {
        let code = format!("void f() {{\n  {code}\n}}\n");
        let formatted = result(options, "x.cpp", &code);
        assert!(formatted.is_ok(), "{code}{formatted:?}");
    }
}

#[test]
fn blocks_with_attributes_belong_to_their_decltype_auto_function() {
    let options = "RemoveParentheses: ReturnStatement\n";
    let code = "decltype(auto) f(int a) {\n  switch (a) {\n  case 2: [[likely]] { return (y); }\n  default: [[unlikely]] { return (z); }\n  }\n  struct A {\n    int g() { return (x); }\n  };\n  return (l);\n}\n";
    let formatted = result(options, "x.cpp", code).unwrap();
    for kept in ["return (y);", "return (z);", "return (l);"] {
        assert!(formatted.contains(kept), "{formatted}");
    }
}
