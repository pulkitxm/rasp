use rasp_java::lint::{checkstyle, pmd};
use rasp_java::{Options, format};

fn places(source: &str) -> Vec<(u32, u32, u32, u32, &'static str)> {
    let found = pmd::check("p/A.java", source).unwrap();
    found
        .into_iter()
        .map(|violation| {
            let (start, end) = (violation.start, violation.end);
            (start.0, start.1, end.0, end.1, violation.rule)
        })
        .collect()
}

const VARIABLE: &str = "UnusedLocalVariable";
const SEMICOLON: &str = "UnnecessarySemicolon";

#[test]
fn pmd_reads_an_escape_as_javac_does_and_reports_the_written_place() {
    let source = "package p;\n\nclass Cols {\n  void f() {\n    int \\u0061 = 1; int b\\u0062 = (2); ;\n    \\u0069nt c = 3; ;\n    int d = \\uuuu0031; ;\n  }\n}\n";
    assert_eq!(
        places(source),
        [
            (5, 9, 5, 10, VARIABLE),
            (5, 25, 5, 27, VARIABLE),
            (5, 35, 5, 38, "UselessParentheses"),
            (5, 40, 5, 41, SEMICOLON),
            (6, 14, 6, 15, VARIABLE),
            (6, 21, 6, 22, SEMICOLON),
            (7, 9, 7, 10, VARIABLE),
            (7, 24, 7, 25, SEMICOLON),
        ]
    );
}

#[test]
fn an_escaped_line_end_starts_code_for_pmd_on_the_same_line() {
    let source = "package p;\n\nclass Line {\n  void f() {\n    int a = 1;\\u000A    int b = 2; ;\n    // x \\u000A int z = 3; ;\n\\u0009int\\u0020d = 1;\\u000D\\u000A\\u000Cint e = 2\\u003b ;\n  }\n}\n";
    assert_eq!(
        places(source),
        [
            (5, 9, 5, 10, VARIABLE),
            (5, 29, 5, 30, VARIABLE),
            (5, 36, 5, 37, SEMICOLON),
            (6, 21, 6, 22, VARIABLE),
            (6, 28, 6, 29, SEMICOLON),
            (7, 16, 7, 17, VARIABLE),
            (7, 44, 7, 45, VARIABLE),
            (7, 56, 7, 57, SEMICOLON),
        ]
    );
}

#[test]
fn checkstyle_does_not_translate_escapes_in_comments() {
    for source in [
        "class A {\n  // x \\u000A int Z_ = 3;\n  int W_;\n}\n",
        "class A {\n  /* \\u002a/ int Z_ = 3; /* */\n  int W_;\n}\n",
    ] {
        let found = checkstyle::check("A.java", source).unwrap();
        let lines: Vec<u32> = found
            .iter()
            .filter(|finding| finding.rule == "GoogleNonConstantFieldName")
            .map(|finding| finding.line)
            .collect();
        assert_eq!(lines, [3], "{source}");
    }
}

#[test]
fn what_checkstyle_cannot_parse_is_refused() {
    for source in [
        "class A {\n  int \\u0061bc;\n}\n",
        "class A {\n  String s = \"a\\u0022;\n}\n",
    ] {
        assert!(checkstyle::check("A.java", source).is_err(), "{source}");
    }
}

#[test]
fn the_formatter_keeps_what_google_java_format_keeps() {
    for source in [
        "class E {\n  String s = \"a\\u0022;\n  int x;\n}\n",
        "class H {\n  char c = 'x\\u0027;\n  String t = \"\\u005c\"\";\n}\n",
        "class S {\n  String t = \"a\\u0041\\\\u0041\";\n}\n",
    ] {
        assert_eq!(format(source, &Options::default()).as_deref(), Ok(source));
    }
    let outside = "class A {\n  int \\u0061;\n}\n";
    let error = format(outside, &Options::default()).unwrap_err();
    assert!(error.message.contains("unicode escapes"), "{error:?}");
}
