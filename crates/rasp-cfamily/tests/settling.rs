mod common;

use common::formatted;
use rasp_cfamily::budget::Limits;
use rasp_cfamily::safe::format_and_tell;
use rasp_cfamily::tool::Outcome;
use std::fmt::Write;

#[cfg(test)]
fn settled(config: &str, code: &str) -> String {
    let limits = Limits {
        time: Some(std::time::Duration::from_secs(20)),
        ..Limits::default()
    };
    let text = formatted(config, "x.cc", code, limits).unwrap();
    assert_eq!(formatted(config, "x.cc", &text, limits).unwrap(), text);
    text
}

#[test]
fn a_form_feed_before_a_comment_is_not_copied_into_it() {
    let code = "int a;\n\x0c\n/* Lock the lock named LFNAME if possible.\n   Return errno value if not.  */\nint b;\n";
    assert_eq!(settled("BasedOnStyle: GNU\n", code), code);
}

#[test]
fn lines_shared_by_many_branches_are_laid_out_like_the_first_time() {
    let mut code = String::new();
    let mut expected = String::new();
    for index in 0..60 {
        let _ = writeln!(
            code,
            "#if A{index}\nint  *a{index}  =  0;\n#else\nint * b{index}=1;\n#endif\nvoid f{index}() {{ if(x) {{ g( {index} ); }} }}"
        );
        let _ = writeln!(
            expected,
            "#if A{index}\nint *a{index} = 0;\n#else\nint *b{index} = 1;\n#endif\nvoid f{index}() {{\n  if (x) {{\n    g({index});\n  }}\n}}"
        );
    }
    assert_eq!(settled("BasedOnStyle: LLVM\n", &code), expected);
}

#[test]
fn a_comment_that_settles_after_some_runs_is_followed_to_its_place() {
    let comment = "/**2) 1. barbaz quite_long_word_here 1. ** + 1. 2) x: x: *\n   foo\n* x: barbaz foo 1. ** lock\n *\n * # b barbaz ** @param x:\n* */\nint a;\n";
    let text = settled("BasedOnStyle: LLVM\nColumnLimit: 40\n", comment);
    assert_ne!(text, comment);
}

#[test]
fn a_namespace_from_a_macro_of_the_style_is_closed_with_its_name() {
    for (start, name) in [("namespace q", "namespace q"), ("SUITE(q)", "SUITE(q)")] {
        let config =
            format!("BasedOnStyle: LLVM\nNamespaceMacros: [SUITE]\nMacros: ['BEG={start} {{']\n");
        for comment in ["// the namespace SUITE q\n", ""] {
            let code = format!("{comment}BEG\nint a;\nint b;\nint c;\n}}\n");
            let text = settled(&config, &code);
            assert!(text.ends_with(&format!("}} // {name}\n")), "{text}");
        }
    }
}

#[test]
fn a_wrong_call_around_a_call_of_the_same_macro_ends() {
    let config = "BasedOnStyle: LLVM\nMacros: ['T(x)=x']\n";
    for code in [
        "T(T(a);\n",
        "T(T(a){\n",
        "T(T(a), T(b);\nint  c;\n",
        "T(T(a), b);\n",
        "T(a, T(b));\n",
        "T(a, [&]{ T(b) ; });\n",
        "int a = T(1\n#define Z(x) b\n;\nint c;\n",
        "T(\n#define Z() b\n",
        "T(a,\n#define Z(x) b\nT(b));\nint c;\n",
    ] {
        let text = settled(config, code);
        let letters = |text: &str| text.replace(char::is_whitespace, "");
        assert_eq!(letters(&text), letters(code));
    }
}

#[test]
fn a_text_that_is_said_to_come_back_does() {
    let folder = tempfile::tempdir().unwrap();
    let style = "BasedOnStyle: LLVM\nReflowComments: Always\nColumnLimit: 40\n";
    std::fs::write(folder.path().join(".clang-format"), style).unwrap();
    let file = folder.path().join("a.c");
    let mut told = 0;
    for code in [
        "",
        "int a;\n",
        "int  a ;\n",
        "void f() { g( a,b ) ; /* a comment that goes on beyond the limit */ }\n",
        "int a; // one two three four five six seven eight nine ten\nint bcd; // x\n",
        "#define A(x)  do { x  ; } while(0)\nint * a , b;\n",
    ] {
        let first = format_and_tell(&file, code, Limits::default()).unwrap();
        let Outcome::Formatted(text) = first.outcome else {
            panic!("{code:?} was ignored");
        };
        let again = format_and_tell(&file, &text, Limits::default()).unwrap();
        if first.comes_back {
            told += 1;
            assert_eq!(again.outcome, Outcome::Formatted(text), "{code:?}");
        }
    }
    assert!(told >= 4, "{told}");
}
