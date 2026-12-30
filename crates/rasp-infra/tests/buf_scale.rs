use std::fmt::Write as _;
use std::time::{Duration, Instant};

use rasp_infra::buf::{Memory, Report, breaking, lint};
use rasp_infra::limit::within;
use rasp_infra::proto::format;
use rasp_write::processor_time;

const LATE: Duration = Duration::from_millis(1500);
const TRIES: usize = 8;

fn run(files: impl IntoIterator<Item = (String, String)>) -> (Report, Duration) {
    let config =
        "version: v2\nlint:\n  use: [STANDARD, COMMENTS, UNARY_RPC, PACKAGE_NO_IMPORT_CYCLE]\n";
    let mut files: Memory = files.into_iter().collect();
    files.add("buf.yaml", config);
    let start = Instant::now();
    let report = lint(&files, ".");
    (report.unwrap_or_default(), start.elapsed())
}

#[test]
fn a_dense_graph_of_packages_without_a_cycle_is_quick() {
    let files = (0..40).map(|at| {
        let mut text = format!("syntax = \"proto3\";\npackage p{at};\n");
        for other in at + 1..40 {
            _ = writeln!(text, "import \"p{other}/a.proto\";");
        }
        (format!("p{at}/a.proto"), text)
    });
    let (report, time) = run(files);
    assert_eq!(report.files, 40);
    assert!(time < Duration::from_secs(60), "{time:?}");
}

fn repeated(before: &str, line: impl Fn(usize) -> String, after: &str) -> String {
    let lines: Vec<String> = (0..60_000).map(line).collect();
    format!(
        "syntax = \"proto2\";\npackage p;\n{before}\n{}\n{after}\n",
        lines.join("\n")
    )
}

#[cfg(test)]
fn in_time(name: &str, limit: Duration, innocent: &str, work: impl Fn()) -> bool {
    let mut tries = Vec::new();
    for _ in 0..TRIES {
        let (start, worked) = (Instant::now(), processor_time());
        let over = within(Some(limit), &work).err().map(|over| over.path);
        let time = start.elapsed();
        let time = processor_time()
            .zip(worked)
            .map_or(time, |(now, before)| time.min(now.saturating_sub(before)));
        if time < limit + LATE && over.as_deref() != Some(innocent) {
            return over.is_some();
        }
        tries.push((time, over));
    }
    panic!("{name} with a limit of {limit:?}: {tries:?}");
}

#[test]
fn the_time_limit_ends_large_files() {
    let field = |at: usize| format!("optional string f{at} = {};", at + 20_000);
    let value = |at: usize| format!("E_{at} = {at};");
    let option = |at: usize| format!("option (o) = {{ s: [{at}] }};");
    let large = [
        repeated("message M {", field, "}"),
        repeated("enum E {", value, "}"),
        repeated(
            "",
            |at| format!("message M{at} {{ optional M{at} a = 1; }}"),
            "",
        ),
        repeated("", option, ""),
        repeated("message M {", |at| format!("reserved {};", at * 2 + 1), "}"),
        repeated("", |_| "// text".to_owned(), ""),
        repeated("message M {", |_| "] ) =".to_owned(), "}"),
        repeated("option a = {", |_| "[ {".to_owned(), "}"),
        repeated("option a =", |_| "\"text\"".to_owned(), ";"),
    ];
    for text in large {
        let shown = text.get(..80).unwrap_or(&text).to_owned();
        let start = Instant::now();
        drop(format(&text));
        let limit = Duration::from_millis(30).min(start.elapsed() / 4);
        assert!(
            in_time(&shown, limit, "a.proto", || drop(format(&text))),
            "{shown}"
        );
        let files: Memory = [("a.proto", "syntax = \"proto3\";\n"), ("big.proto", &text)]
            .into_iter()
            .collect();
        for limit in [limit, limit * 8] {
            _ = in_time(&shown, limit, "a.proto", || drop(lint(&files, ".")));
        }
    }
}

#[test]
fn many_files_that_repeat_names_are_quick() {
    let files = (0..3000).map(|at| {
        let name = at % 1500;
        let text = format!("syntax = \"proto3\";\npackage p;\nmessage M{name} {{}}\nenum E{name} {{ V{name} = 0; }}\n");
        (format!("p/f{at}.proto"), text)
    });
    let (report, time) = run(files);
    assert_eq!(report.files, 3000);
    let twice = |finding: &&rasp_infra::buf::Finding| finding.message.contains("multiple times");
    assert_eq!(report.findings.iter().filter(twice).count(), 3000);
    assert!(time < Duration::from_secs(60), "{time:?}");
}

#[test]
fn very_long_names_do_not_fill_the_memory() {
    let name = "a".repeat(200_000);
    let message = repeated(
        &format!("message {name} {{"),
        |at| format!("reserved {at};"),
        "}",
    );
    let fields = message.replace("reserved", "optional int32 x =");
    let package = format!("syntax = \"proto3\";\npackage a{};\n", ".a".repeat(500_000));
    for text in [fields, package] {
        let (report, _) = run([("a.proto".to_owned(), text)]);
        let found: Vec<&str> = report
            .findings
            .iter()
            .map(|found| found.message.as_str())
            .collect();
        assert_eq!(found, ["the names in this file are too long"]);
    }
}

#[test]
fn many_uses_of_a_name_that_a_message_repeats_are_quick() {
    let text = repeated("message M {", |at| format!("a a = {};", at + 1), "}");
    let (report, time) = run([("p/a.proto".to_owned(), text)]);
    assert_ne!(report.findings.len(), 0);
    assert!(time < Duration::from_secs(60), "{time:?}");
}

#[test]
fn many_fields_with_one_large_enum_that_moves_are_compared() {
    let large = |last: usize| {
        let values: Vec<String> = (0..20_000).map(|at| format!("V{at} = {at};")).collect();
        let values = values.join("\n");
        format!("enum E {{\n{values}}}\nmessage M {{ optional E e = 1 [default = V{last}]; }}")
    };
    let fields = |ty: &str, last: usize| -> String {
        let field = |at: usize| format!("optional {ty} f{at} = {at} [default = V{last}];");
        let fields: Vec<String> = (1..4000).map(field).collect();
        fields.join("\n")
    };
    let side = |text: String| -> Memory {
        let config = "version: v2\nbreaking:\n  use: [FILE, WIRE, WIRE_JSON]\n".to_owned();
        let text = format!("syntax = \"proto2\";\npackage p;\n{text}\n");
        [
            ("buf.yaml".to_owned(), config),
            ("a.proto".to_owned(), text),
        ]
        .into_iter()
        .collect()
    };
    let old = format!(
        "message O {{\n{}\n}}\nmessage F {{\n{}}}",
        large(0),
        fields("O.E", 19_999)
    );
    let new = format!("{}\nmessage F {{\n{}}}", large(0), fields("E", 19_998));
    let report = breaking(&side(new), ".", &side(old), ".").unwrap();
    let count = |rule: &str| {
        let rules = report.findings.iter().map(|finding| finding.rule);
        rules.filter(|found| *found == rule).count()
    };
    assert_eq!(count("FIELD_SAME_DEFAULT"), 3999);
    assert_eq!(count("FIELD_SAME_TYPE"), 3999);
    assert_eq!(count("FIELD_WIRE_COMPATIBLE_TYPE"), 0);
}

#[test]
fn many_names_for_one_number_do_not_fill_the_memory() {
    let side = |name: &str| -> Memory {
        let values: Vec<String> = (0..20_000).map(|at| format!("{name}{at} = 0;")).collect();
        let text = format!(
            "syntax = \"proto3\";\npackage p;\nenum E {{\noption allow_alias = true;\n{}\n}}\n",
            values.join("\n")
        );
        std::iter::once(("a.proto".to_owned(), text)).collect()
    };
    let report = breaking(&side("B"), ".", &side("A"), ".").unwrap();
    let longest = report.findings.iter().map(|finding| finding.message.len());
    assert!(longest.max().unwrap() < 3000);
    let first = report
        .findings
        .iter()
        .find(|finding| finding.rule == "ENUM_VALUE_SAME_NAME");
    assert!(first.unwrap().message.contains(" and 19900 more to "));
}

#[test]
fn many_exports_from_a_message_with_many_reserved_numbers_are_quick() {
    let numbers: Vec<String> = (1..50_000).map(|number| number.to_string()).collect();
    let mut text = format!(
        "edition = \"2026\";\npackage p;\nlocal message M {{\nreserved {};\n",
        numbers.join(", ")
    );
    for at in 0..2000 {
        _ = writeln!(text, "export enum E{at} {{ E{at}_UNSPECIFIED = 0; }}");
    }
    text.push_str("}\n");
    let (report, time) = run([("p/a.proto".to_owned(), text)]);
    let text = "message type `p.M` does not reserve all field numbers";
    let found = report.findings.iter();
    assert_eq!(found.filter(|found| found.message == text).count(), 2000);
    assert!(time < Duration::from_secs(60), "{time:?}");
}

#[test]
fn shared_work_over_the_limit_names_no_file() {
    let mut files: Memory = (0..2000)
        .map(|at| {
            let mut text = format!("syntax = \"proto3\";\npackage p{at}.v1;\n");
            for step in 1..=10 {
                _ = writeln!(text, "import \"p{}/v1/a.proto\";", (at + step * 7) % 2000);
            }
            (format!("p{at}/v1/b.proto"), text)
        })
        .collect();
    for at in 0..2000 {
        let text = format!("syntax = \"proto3\";\npackage p{at}.v1;\n");
        files.add(format!("p{at}/v1/a.proto"), text);
    }
    files.add(
        "zz/v1/innocent.proto",
        "syntax = \"proto3\";\npackage zz.v1;\n",
    );
    files.add(
        "buf.yaml",
        "version: v2\nlint:\n  use: [PACKAGE_NO_IMPORT_CYCLE]\n",
    );
    for time in [400, 800, 1600] {
        let over = within(Some(Duration::from_millis(time)), || lint(&files, "."));
        let path = over.err().map(|over| over.path);
        assert_ne!(path.as_deref(), Some("zz/v1/innocent.proto"));
    }
}
