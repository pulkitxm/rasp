use rasp_kotlin::{Config, format, format_once};

fn config(properties: &[(&str, &str)]) -> Config {
    Config::from_properties(
        properties
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
    )
}

fn refused(source: &str, properties: &[(&str, &str)]) {
    let config = config(properties);
    assert_ne!(format_once(source, "A.kt", &config).unwrap(), source);
    assert!(format(source, "A.kt", &config).is_err());
}

#[test]
fn a_dropped_annotation_is_refused() {
    refused(
        "@[Z(\"x\")Y]\nclass A\n",
        &[("ktlint_experimental", "enabled")],
    );
}

#[test]
fn a_joined_import_is_refused() {
    refused(
        "package a\n\nimport b.B\nimport b.C;class X : B()\n",
        &[
            ("ktlint_standard", "disabled"),
            ("ktlint_standard_no-unused-imports", "enabled"),
        ],
    );
}

#[test]
fn rules_that_undo_each_other_still_give_one_result() {
    let config = config(&[("max_line_length", "55")]);
    let source = "fun a() {\n    items.forEach { (name: String, second: List<Pair<Long, Long>>) ->\n        println()\n    }\n}\n";
    let first = format_once(source, "A.kt", &config).unwrap();
    let second = format_once(&first, "A.kt", &config).unwrap();
    assert_ne!(first, second);
    assert_eq!(format_once(&second, "A.kt", &config).unwrap(), first);
    let settled = format(source, "A.kt", &config).unwrap();
    assert_eq!(format(&settled, "A.kt", &config).unwrap(), settled);
}

#[test]
fn an_invalid_file_is_refused_with_its_position() {
    let error = format("fun main( {\n", "A.kt", &config(&[])).unwrap_err();
    assert_eq!((error.line, error.column), (1, 10));
}
