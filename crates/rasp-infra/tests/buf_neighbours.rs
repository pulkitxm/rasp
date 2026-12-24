use rasp_infra::buf::{COMPILE, Memory, Report, Unchecked, lint};

const GOOD: &str = "syntax = \"proto3\";\npackage x;\nmessage Good {\n  string A = 1;\n}\n";
const BROKEN: &str = "syntax = \"proto3\";\npackage x;\nimport \"missing.proto\";\nmessage Broken {\n  string A = 1;\n}\n";

fn uses(import: &str) -> String {
    format!(
        "syntax = \"proto3\";\npackage x;\nimport \"{import}\";\nmessage Uses {{\n  string A = 1;\n}}\n"
    )
}

fn run(files: &[(&str, &[u8])]) -> Result<Report, String> {
    let files: Memory = files
        .iter()
        .map(|(path, text)| ((*path).to_owned(), text.to_vec()))
        .collect();
    lint(&files, ".")
}

fn found(report: &Report) -> Vec<(&str, usize, usize, &str)> {
    let findings = report.findings.iter();
    findings
        .filter(|finding| !finding.rule.starts_with("PACKAGE_"))
        .map(|finding| {
            let range = finding.range;
            (
                finding.path.as_str(),
                range.start_line,
                range.start_column,
                finding.rule,
            )
        })
        .collect()
}

fn unchecked(path: &str, cause: &str, line: usize, message: &str) -> Unchecked {
    Unchecked {
        path: path.to_owned(),
        cause: cause.to_owned(),
        line,
        message: message.to_owned(),
    }
}

#[test]
fn files_beside_a_broken_one_get_every_rule() {
    let (uses, uses_uses) = (uses("x/broken.proto"), uses("x/uses.proto"));
    let report = run(&[
        ("x/good.proto", GOOD.as_bytes()),
        ("x/broken.proto", BROKEN.as_bytes()),
        ("x/uses.proto", uses.as_bytes()),
        ("x/far.proto", uses_uses.replace("Uses", "Far").as_bytes()),
    ])
    .unwrap();
    assert_eq!(
        found(&report),
        [
            ("x/broken.proto", 3, 1, COMPILE),
            ("x/good.proto", 4, 10, "FIELD_LOWER_SNAKE_CASE"),
        ]
    );
    let missing = "imported file does not exist";
    assert_eq!(
        report.unchecked,
        [
            unchecked("x/far.proto", "x/broken.proto", 3, missing),
            unchecked("x/uses.proto", "x/broken.proto", 3, missing),
        ]
    );
}

#[test]
fn unreadable_text_is_a_finding() {
    let uses = uses("x/odd.proto");
    let odd = b"syntax = \"proto3\";\n// \xc3\xa9 \xff\n";
    let report = run(&[
        ("x/good.proto", GOOD.as_bytes()),
        ("x/odd.proto", odd),
        ("x/uses.proto", uses.as_bytes()),
    ])
    .unwrap();
    let message = "input appears to be encoded with UTF-8, but found invalid byte";
    assert_eq!(
        found(&report),
        [
            ("x/good.proto", 4, 10, "FIELD_LOWER_SNAKE_CASE"),
            ("x/odd.proto", 2, 7, COMPILE),
        ]
    );
    assert_eq!(
        report.unchecked,
        [unchecked("x/uses.proto", "x/odd.proto", 2, message)]
    );
    assert_eq!(report.notices, []);
}

#[test]
fn text_that_is_nested_too_deeply_is_a_finding() {
    let deep = format!(
        "syntax = \"proto3\";\n{}{}\n",
        "message A {".repeat(150),
        "}".repeat(150)
    );
    let report = run(&[
        ("x/good.proto", GOOD.as_bytes()),
        ("x/deep.proto", deep.as_bytes()),
    ])
    .unwrap();
    assert_eq!(
        found(&report),
        [
            ("x/deep.proto", 2, 1111, COMPILE),
            ("x/good.proto", 4, 10, "FIELD_LOWER_SNAKE_CASE"),
        ]
    );
    assert_eq!(report.notices, []);
}

#[test]
fn a_broken_module_does_not_hide_another() {
    let config = "version: v2\nmodules:\n  - path: a\n  - path: b\n  - path: c\n";
    let report = run(&[
        ("buf.yaml", config.as_bytes()),
        ("a/x/broken.proto", BROKEN.as_bytes()),
        ("b/x/good.proto", GOOD.as_bytes()),
        ("c/x/other.proto", BROKEN.as_bytes()),
    ])
    .unwrap();
    assert_eq!(
        found(&report),
        [
            ("a/x/broken.proto", 3, 1, COMPILE),
            ("b/x/good.proto", 4, 10, "FIELD_LOWER_SNAKE_CASE"),
            ("c/x/other.proto", 3, 1, COMPILE),
        ]
    );
}

#[test]
fn a_symbol_in_two_files_is_an_error_of_one_of_them() {
    let again = GOOD.replace("message Good", "\nmessage Good");
    let report = run(&[
        ("x/a.proto", GOOD.as_bytes()),
        ("x/b.proto", again.as_bytes()),
    ])
    .unwrap();
    assert_eq!(
        found(&report),
        [
            ("x/a.proto", 3, 9, COMPILE),
            ("x/b.proto", 5, 10, "FIELD_LOWER_SNAKE_CASE"),
        ]
    );
}
