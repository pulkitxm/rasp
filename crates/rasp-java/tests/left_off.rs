use rasp_java::{Options, format_reporting};

#[test]
fn what_the_formatter_leaves_off_is_said() {
    let options = Options::default();
    let source =
        "/**\n * {@code\n * a\n *\n * b\n * <pre>c</pre>\n * }\n */\nclass A {   int x;}\n";
    let formatted = format_reporting(source, &options).unwrap();
    assert_eq!(formatted.left_off, Some("Javadoc formatting"));
    assert!(formatted.text.ends_with("class A {\n  int x;\n}\n"));
    let again = format_reporting(&formatted.text, &options).unwrap();
    assert_eq!(again, formatted);
    let plain = format_reporting("class A {   int x;}\n", &options).unwrap();
    assert_eq!(plain.left_off, None);
    let without = Options {
        format_javadoc: false,
        ..options
    };
    assert_eq!(format_reporting(source, &without).unwrap().left_off, None);
}
