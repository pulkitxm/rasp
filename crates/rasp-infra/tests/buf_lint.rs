use std::error::Error;
use std::fmt::Write as _;
use std::path::Path;

use rasp_infra::buf::{COMPILE, Disk, Memory, Report, Unchecked, has_rule, inputs, lint};

fn sections(text: &str) -> Vec<(String, String)> {
    let mut output: Vec<(String, String)> = Vec::new();
    for line in text.split_inclusive('\n') {
        let name = line
            .trim_end()
            .strip_prefix("-- ")
            .and_then(|line| line.strip_suffix(" --"));
        if let Some(name) = name {
            output.push((name.to_owned(), String::new()));
        } else if let Some((_, content)) = output.last_mut() {
            content.push_str(line);
        }
    }
    output
}

fn show(report: &Report) -> String {
    let mut output = String::new();
    for finding in &report.findings {
        let range = &finding.range;
        _ = writeln!(
            output,
            "{}:{}:{}-{}:{}: {}: {}",
            finding.path,
            range.start_line,
            range.start_column,
            range.end_line,
            range.end_column,
            finding.rule,
            finding.message
        );
    }
    output
}

type Outcome = Result<(), Box<dyn Error>>;

fn compare(name: &str, text: &str) -> Outcome {
    let mut files = sections(text);
    let (last, expected) = files.pop().ok_or("no sections")?;
    assert_eq!(last, "want");
    let memory: Memory = files.iter().cloned().collect();
    let report = lint(&memory, ".")?;
    let mut official = report.clone();
    if expected.contains(": COMPILE: ") {
        official.findings.retain(|finding| finding.rule == COMPILE);
    }
    assert_eq!(show(&official), expected, "{name}");

    let root = std::env::temp_dir().join(format!("rasp-buf-lint-{}-{name}", std::process::id()));
    _ = std::fs::remove_dir_all(&root);
    for (path, content) in &files {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().ok_or("no parent")?)?;
        std::fs::write(path, content)?;
    }
    let on_disk = lint(&Disk::new(&root), ".");
    std::fs::remove_dir_all(&root)?;
    assert_eq!(on_disk?, report, "{name}");
    Ok(())
}

macro_rules! official {
    ($($name:ident)+) => {
        $(#[test]
        fn $name() -> Outcome {
            compare(
                stringify!($name),
                include_str!(concat!("buf_lint/", stringify!($name), ".txt")),
            )
        })+
    };
}

official! {
    all_rules_v2
    cel
    beta_config
    damaged_names
    default_rules
    does_not_compile
    duplicates
    editions
    empty_option_name
    features
    ignores_v1
    import_option
    lifetimes
    lifetimes_unresolved
    protovalidate
    syntax_error
    visibility
    visibility_local
    workspace_v1
    workspace_v2
}

fn memory(files: &[(&str, &str)]) -> Memory {
    files.iter().copied().collect()
}

fn notices(report: &Report) -> Vec<(&str, &str)> {
    let notices = report.notices.iter();
    notices
        .map(|notice| (notice.path.as_str(), notice.message.as_str()))
        .collect()
}

const USES_REMOTE: &str = "syntax = \"proto3\";\npackage a.v1;\nimport \"google/api/http.proto\";\nmessage M {\n  google.api.Http http = 1;\n  string badName = 2 [(google.api.behavior) = REQUIRED];\n}\n";

#[test]
fn never_reports_from_a_dependency_that_is_not_here() {
    let files = memory(&[
        (
            "buf.yaml",
            "version: v2\ndeps:\n  - buf.build/googleapis/googleapis\n",
        ),
        ("a/v1/a.proto", USES_REMOTE),
    ]);
    let report = lint(&files, ".").unwrap();
    assert_eq!(
        show(&report),
        "a/v1/a.proto:6:10-6:17: FIELD_LOWER_SNAKE_CASE: Field name \"badName\" should be lower_snake_case, such as \"bad_name\".\n"
    );
    assert_eq!(
        notices(&report),
        [(
            "buf.yaml",
            "These dependencies are not downloaded, so names that come from them are not checked: buf.build/googleapis/googleapis."
        )]
    );
}

#[test]
fn reports_a_missing_import_without_dependencies() {
    let report = lint(&memory(&[("a/v1/a.proto", USES_REMOTE)]), ".").unwrap();
    assert!(
        report
            .findings
            .iter()
            .all(|finding| finding.rule == COMPILE)
    );
    assert_eq!(report.findings.len(), 3);
    assert_eq!(notices(&report), []);
}

#[test]
fn says_which_rule_names_are_wrong() {
    let config = |rest: &str| {
        let text = format!("version: v2\n{rest}");
        let files = memory(&[
            ("buf.yaml", &text),
            ("a/v1/a.proto", "syntax = \"proto3\";\n"),
        ]);
        lint(&files, ".").err()
    };
    let unknown = |name: &str| Some(format!("\"{name}\" is not a known rule or category ID"));
    assert_eq!(config("breaking:\n  use: [X]\n"), unknown("X"));
    assert_eq!(
        config("breaking:\n  use: [WIRE, FIELD_SAME_LABEL]\n"),
        unknown("FIELD_SAME_LABEL")
    );
    assert_eq!(config("lint:\n  use: [FILE]\n"), unknown("FILE"));
    assert_eq!(
        config("lint:\n  except: [STANDARD]\n"),
        Some(
            "no lint rules are left, because \"except\" contains every rule of \"use\"".to_owned()
        )
    );
}

#[test]
fn names_the_files_with_plugins_or_policies() {
    let files = memory(&[
        (
            "buf.yaml",
            "version: v2\nplugins:\n  - plugin: buf-plugin-x\npolicies:\n  - policy: p.yaml\n",
        ),
        ("a/v1/a.proto", "syntax = \"proto3\";\npackage a.v1;\n"),
    ]);
    let report = lint(&files, ".").unwrap();
    assert_eq!(show(&report), "");
    assert_eq!(notices(&report), []);
    assert_eq!(report.plugins, ["buf.yaml"]);
    assert!(has_rule("ENUM_PASCAL_CASE") && !has_rule("STANDARD") && !has_rule("MY_RULE"));
}

#[test]
fn checks_the_examples() {
    let validate = sections(include_str!("buf_lint/protovalidate.txt"))
        .into_iter()
        .find(|(name, _)| name.ends_with("validate.proto"))
        .unwrap()
        .1
        .replace(
            "min_len = 2;",
            "min_len = 2;\n  repeated string example = 34;",
        );
    let check = |field: &str| {
        let source = format!(
            "syntax = \"proto3\";\npackage a.v1;\nimport \"buf/validate/validate.proto\";\nmessage M {{\n  string a = 1 [(buf.validate.field) = {{{field}}}];\n}}\n"
        );
        let files = memory(&[
            (
                "buf.yaml",
                "version: v2\nmodules:\n  - path: m\n  - path: deps\n    lint:\n      ignore: [deps]\n",
            ),
            ("m/a/v1/a.proto", &source),
            ("deps/buf/validate/validate.proto", &validate),
        ]);
        lint(&files, ".")
    };
    let report = check("string: {min_len: 2, example: \"a\", example: \"ab\"}").unwrap();
    assert_eq!(
        show(&report),
        "m/a/v1/a.proto:5:62-5:74: PROTOVALIDATE: \"a\" is an example value but does not satisfy rule \"string.min_len\": must be at least 2 characters\n"
    );
    assert_eq!(notices(&report), []);
    let report = check(
        "string: {example: \"a\"}, cel: {id: \"x\", expression: \"size(this) / int(size(this) - 1) == 1\"}",
    )
    .unwrap();
    assert_eq!(
        report.unchecked,
        [Unchecked {
            path: "m/a/v1/a.proto".to_owned(),
            cause: "m/a/v1/a.proto".to_owned(),
            line: 5,
            message: "unexpected error from protovalidate: runtime error: error evaluating x: division by zero".to_owned(),
        }]
    );
    let report = check(
        "string: {example: \"a\"}, cel: {id: \"x\", expression: \"timestamp(0).getHours(this) == 1\"}",
    )
    .unwrap();
    assert_eq!(show(&report), "");
    assert_eq!(
        notices(&report),
        [(
            "m/a/v1/a.proto",
            "Some CEL expressions or example values of the protovalidate rules in this file were not checked."
        )]
    );
}

#[test]
fn rejects_a_wrong_configuration() {
    let proto = ("a.proto", "syntax = \"proto3\";\n");
    let failure = |config| lint(&memory(&[("buf.yaml", config), proto]), ".").unwrap_err();
    assert_eq!(
        failure("version: v2\nlint:\n  use: [NOPE]\n"),
        "\"NOPE\" is not a known rule or category ID"
    );
    assert_eq!(failure("# nothing\n"), "decode buf.yaml: EOF");
    assert_eq!(
        failure("lint: {}\n"),
        "decode buf.yaml: \"version\" is not set. Please add \"version: v2\""
    );
    assert!(failure("version: v2\nlint: [").starts_with("decode buf.yaml: yaml: "));
}

#[test]
fn finds_every_configured_directory() {
    let files = memory(&[
        ("one/buf.yaml", "version: v1\n"),
        ("one/a.proto", ""),
        ("two/buf.work.yaml", "version: v1\ndirectories: [x]\n"),
        ("two/x/buf.yaml", "version: v1\n"),
        ("two/x/b.proto", ""),
    ]);
    assert_eq!(inputs(&files), ["one", "two"]);
}

#[test]
fn survives_damaged_files() {
    let proto = sections(include_str!("buf_lint/all_rules_v2.txt"))
        .into_iter()
        .find(|(name, _)| name == "pay/v1/pay.proto")
        .unwrap()
        .1;
    for end in (0..proto.len())
        .step_by(11)
        .filter(|end| proto.is_char_boundary(*end))
    {
        let (start, rest) = proto.split_at(end);
        for text in [start, rest] {
            let report = lint(&memory(&[("pay.proto", text)]), ".").unwrap();
            assert_eq!(report.files, 1);
        }
    }
    let deep = format!(
        "syntax = \"proto3\";\noption x = {}1{};\n",
        "[".repeat(50_000),
        "]".repeat(50_000)
    );
    let nested = format!("{}{}", "message A {".repeat(20_000), "}".repeat(20_000));
    for text in [deep, nested, "\0\u{feff}".to_owned()] {
        lint(&memory(&[("a.proto", &text)]), ".").unwrap();
    }
    let config = format!("version: v2\nmodules: {}\n", "[".repeat(50_000));
    let files = memory(&[("buf.yaml", &config), ("a.proto", &proto)]);
    assert!(lint(&files, ".").unwrap_err().contains("nested too deeply"));
}

#[test]
fn stays_inside_the_root() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/buf_lint");
    assert!(lint(&Disk::new(root), "..").is_err());
}

#[test]
fn every_text_of_a_list_has_to_be_utf_8() -> Outcome {
    let text = r#"syntax = "proto3";
package p;
import "google/protobuf/descriptor.proto";
message Texts { repeated string many = 1; }
extend google.protobuf.FieldOptions { Texts texts = 50011; }
message Has { string a = 1 [(texts) = {many: ["ok", "\xc3\xa9", "\xc3("]}]; }
"#;
    let memory: Memory = [("p.proto".to_owned(), text.to_owned())]
        .into_iter()
        .collect();
    let shown = show(&lint(&memory, ".")?);
    let want = "p.proto:6:66-6:70: COMPILE: non-UTF-8 string literal\n";
    assert_eq!(shown, want);
    Ok(())
}

#[test]
fn an_import_inside_a_definition_is_only_reported_for_its_place() {
    for (body, places) in [
        ("message A {\n  import \"none.proto\";\n}", 1),
        ("service A {\n  import \"google/protobuf/any.proto\";\n}", 1),
        (
            "message A {\n  import \"a.proto\";\n  import \"/a.proto\";\n}",
            2,
        ),
        ("{ import \"none.proto\"; }", 1),
    ] {
        let text = format!("syntax = \"proto3\";\npackage a;\n{body}\n");
        let memory: Memory = [("a.proto", text.as_str())].into_iter().collect();
        let report = lint(&memory, ".").unwrap();
        let messages: Vec<&str> = report
            .findings
            .iter()
            .filter(|finding| finding.rule == COMPILE)
            .map(|finding| finding.message.as_str())
            .collect();
        assert_eq!(messages.len(), places, "{messages:?}");
        assert!(
            messages.iter().all(|text| text.starts_with("unexpected ")),
            "{messages:?}"
        );
    }
}
