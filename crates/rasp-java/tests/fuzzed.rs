use rasp_java::lint::{checkstyle, pmd};
use rasp_java::{Options, Style, format};

fn prints(source: &str, expected: &str) {
    let options = Options::default();
    let formatted = format(source, &options).unwrap();
    assert_eq!(formatted, expected, "{source:?}");
    assert_eq!(format(&formatted, &options).unwrap(), expected, "{source:?}");
}

#[test]
fn drops_the_comments_inside_an_import_it_removes() {
    prints("import serialization.Serializer/** k */;\n", "\n");
    prints("import javanio./*\n k\n*/fileWatchEvent;", "\n");
    prints(
        "import org.// k\napache;class A{B(C d){}}",
        "class A {\n  B(C d) {}\n}\n",
    );
    prints("import static /* k */ a.B.c;\nclass D {}\n", "class D {}\n");
    prints(
        "import x.Y; // one\nimport a.B /* two */; // three\nimport x.Z;\nclass A { Y y; Z z; }\n",
        "import x.Y; // one\n// three\nimport x.Z;\n\nclass A {\n  Y y;\n  Z z;\n}\n",
    );
}

#[test]
fn trims_wide_whitespace_in_comments_as_google_java_format_does() {
    prints(
        "enum Scope{\n    // available only to requests from an operator user\u{3000}\n}\n",
        "enum Scope {\n// available only to requests from an operator user\n}\n",
    );
    prints(
        "class A {\n  // a\u{a0}\n  int a;\n}\n",
        "class A {\n  // a\n  int a;\n}\n",
    );
    prints(
        "/**\n * a\u{3000}\n * b\u{3000}c \u{3000}\n *\u{3000}\n * @param x\u{3000} y\u{3000}\n\u{3000}*/\nclass A {}\n",
        "/**\n * a\u{3000} b\u{3000}c\n *\n * @param x\u{3000} y\n */\nclass A {}\n",
    );
    let words = "aaaaaaaaaa bbbbbbbbbb cccccccccc dddddddddd eeeeeeeeee ffffffffff gggggggggg hhhhhhhhhh";
    prints(
        &format!("class A {{\n  // {words}\u{3000}\u{3000}iiiiiiiiii jjjjjjjjjj\n  int a;\n}}\n"),
        &format!("class A {{\n  // {words}\n  // \u{3000}iiiiiiiiii jjjjjjjjjj\n  int a;\n}}\n"),
    );
}

#[test]
fn refuses_the_form_feed_that_google_java_format_cannot_print() {
    for source in [
        "interface UnaryFunctionInterface{}\n\u{c}",
        "class Adapter3{publicmarshal(PolymorphismType value){}}\n\u{c}",
        "class A {}\n\u{c}\n",
        "class A {}\n\u{c};",
        "// k\n\u{c}",
        "\n\u{c}",
    ] {
        for style in [Style::Google, Style::Aosp] {
            let options = Options {
                style,
                ..Options::default()
            };
            let error = format(source, &options).unwrap_err();
            assert_eq!(
                error.message, "the form feed at the end of this file cannot be formatted",
                "{source:?}"
            );
            assert_eq!(
                Some(error.offset as usize),
                source.rfind('\u{c}'),
                "{source:?}"
            );
        }
    }
    prints("class A {}\u{c}", "class A {}\n");
    prints("class A {}\u{c}\n", "class A {}\n");
    prints("class A {}\n\u{c}// k\n", "class A {}\n\u{c}// k\n");
}

#[test]
fn keeps_a_method_without_a_return_type() {
    prints(
        "class BucketLeapArray extends LeapArray<MetricBucket>{newEmptyBucket(long time){}}",
        "class BucketLeapArray extends LeapArray<MetricBucket> {\n  newEmptyBucket(long time) {}\n}\n",
    );
}

#[test]
fn lints_type_variables_that_bound_themselves() {
    for source in [
        "class A<T extends T> { void g(T x) { x.foo(); x.close(); T y = x; y += 1; } }\n",
        "class A<T extends U, U extends T> { void f(T a, U b) { a.equals(b); String s = a + \"\" + b; a.compareTo(b); } }\n",
        "class A<T extends T & Runnable> { void g(T x) { x.run(); x.foo(); } }\n",
        "class A<T extends U & Runnable, U extends V, V extends T> { void g(T x, U y, V z) { x.run(); y.close(); z.equals(x); } }\n",
        "class A { <T extends U, U extends T> T g(T x, U y) { x.foo(); g(y, x).bar(); return x; } }\n",
    ] {
        assert!(checkstyle::check("A.java", source).is_ok(), "{source}");
        assert!(pmd::check("A.java", source).is_ok(), "{source}");
    }
}
