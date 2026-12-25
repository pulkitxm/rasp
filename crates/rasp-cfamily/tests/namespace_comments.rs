mod common;

use common::formatted;
use rasp_cfamily::budget::Limits;

const LLVM: &str = "BasedOnStyle: LLVM\n";
const COMPACT: &str = "BasedOnStyle: LLVM\nCompactNamespaces: true\n";
const MACROS: &str = "BasedOnStyle: LLVM\nNamespaceMacros: [TESTSUITE]\n";

#[cfg(test)]
fn settled(config: &str, code: &str) -> String {
    let once = formatted(config, "x.cpp", code, Limits::default()).unwrap();
    let twice = formatted(config, "x.cpp", &once, Limits::default()).unwrap();
    assert_eq!(once, twice, "{code}");
    once
}

fn body(open: &str, end: &str) -> String {
    format!("{open} {{\nint a;\nint b;\nint c;\n{end}\n")
}

fn kept(config: &str, open: &str, end: &str) {
    let text = settled(config, &body(open, end));
    assert!(text.ends_with(&format!("{end}\n")), "{end:?} in {text:?}");
}

fn becomes(config: &str, open: &str, end: &str, wanted: &str) {
    let text = settled(config, &body(open, end));
    assert!(
        text.ends_with(&format!("int c;\n{wanted}\n")),
        "{end:?} is {wanted:?} in {text:?}"
    );
}

#[test]
fn a_comment_that_a_person_wrote_stays() {
    for comment in [
        "// TODO: remove this once the old API is gone",
        "// NOLINT(google-readability-namespace-comments)",
        "// NOLINT",
        "// FIXME",
        "// see https://example.org/a",
        "// a and b are used by the parser",
        "// namespace a is deprecated, use b",
        "// namespace a, do not add code here",
        "// end of the generated part",
        "/* keep this last */",
        "// a::f() must stay inline",
        "// a (since 2.0)",
        "// a = 3",
        "// }}}",
        "/* }}} */",
        "// @}",
        "/* @} */",
        "// ---------",
        "// :-)",
        "// \u{1f680}",
        "// namespace a }}}",
        "// namespace a <-- !!!",
    ] {
        kept(LLVM, "namespace a", &format!("}} {comment}"));
        kept(LLVM, "namespace", &format!("}} {comment}"));
        kept(MACROS, "TESTSUITE(a)", &format!("}} {comment}"));
    }
}

#[test]
fn a_comment_that_names_the_namespace_is_corrected() {
    for comment in [
        "",
        " // namespace old",
        " // namespace",
        " //namespace a",
        " /* namespace a */",
        " // a",
        " // end of a",
        " // anonymous namespace",
    ] {
        becomes(
            LLVM,
            "namespace a",
            &format!("}}{comment}"),
            if comment == " /* namespace a */" {
                "} /* namespace a */"
            } else {
                "} // namespace a"
            },
        );
    }
    for comment in ["", " // namespace"] {
        becomes(LLVM, "namespace", &format!("}}{comment}"), "} // namespace");
    }
    becomes(
        MACROS,
        "TESTSUITE(a)",
        "} // TESTSUITE(b)",
        "} // TESTSUITE(a)",
    );
}

#[test]
fn other_ways_to_name_the_namespace_stay() {
    kept(LLVM, "namespace a", "} // end namespace a");
    kept(LLVM, "namespace a", "} // end of namespace a");
    kept(LLVM, "namespace", "} // anonymous namespace");
    kept(LLVM, "namespace", "} // unnamed namespace");
    becomes(
        LLVM,
        "namespace",
        "} // end anon namespace",
        "} // namespace",
    );
}

#[test]
fn a_comment_after_nested_namespaces_stays() {
    let code =
        "namespace a { namespace b {\nint a;\nint b;\nint c;\n}} // the public part ends here\n";
    let text = settled(COMPACT, code);
    assert!(text.contains("// the public part ends here"), "{text}");
    let code = "namespace a { namespace b {\nint a;\nint b;\nint c;\n}} // namespace old\n";
    let text = settled(COMPACT, code);
    assert!(text.ends_with("}} // namespace a::b\n"), "{text}");
}

#[test]
fn a_comment_after_a_short_namespace_stays() {
    let code = "namespace a {\nint b;\n} // TODO: remove\n";
    assert_eq!(settled(LLVM, code), code);
    assert_eq!(
        settled(LLVM, "namespace a {\nint b;\n} // namespace c\n"),
        "namespace a {\nint b;\n} // namespace a\n"
    );
}

#[test]
fn a_namespace_in_a_later_branch_gets_its_comment() {
    assert_eq!(
        settled(
            LLVM,
            "#if A\nint  one ;\n#else\nnamespace two {\nint  a;\nint  b;\n}\n#endif\n"
        ),
        "#if A\nint one;\n#else\nnamespace two {\nint a;\nint b;\n} // namespace two\n#endif\n"
    );
}

#[test]
fn a_brace_that_ends_a_block_in_one_branch_only_gets_no_comment() {
    assert_eq!(
        settled(
            LLVM,
            "#if A\nnamespace one { {\n#else\nnamespace two {\n#endif\nint  a;\nint  b;\n}\n"
        ),
        "#if A\nnamespace one {\n{\n#else\nnamespace two {\n#endif\n  int a;\n  int b;\n}\n"
    );
}

#[test]
fn using_declarations_in_a_later_branch_are_sorted() {
    assert_eq!(
        settled(
            LLVM,
            "#if A\nint  one ;\n#else\nusing b::z;\nusing b::y;\n#endif\nint  two;\n\
             #if A\nusing d::z;\n#endif\nusing d::y;\nusing d::x;\n"
        ),
        "#if A\nint one;\n#else\nusing b::y;\nusing b::z;\n#endif\nint two;\n\
         #if A\nusing d::z;\n#endif\nusing d::x;\nusing d::y;\n"
    );
}
