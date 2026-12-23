use rasp_java::{Options, Style, format};

fn prints(source: &str, expected: &str) {
    let options = Options::default();
    let formatted = format(source, &options).unwrap();
    assert_eq!(formatted, expected, "{source:?}");
    assert_eq!(format(&formatted, &options).unwrap(), expected, "{source:?}");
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
