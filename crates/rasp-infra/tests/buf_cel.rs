use std::fmt::Write as _;
use std::io;
use std::time::{Duration, Instant};

use rasp_infra::buf::{Memory, Report, lint};
use rasp_infra::limit::within;

const UNCHECKED: &str = "Some CEL expressions or example values of the protovalidate rules in this file were not checked.";
const MEGABYTE: usize = 1 << 20;

fn on_small_stack<T: Send>(work: impl FnOnce() -> T + Send) -> io::Result<Option<T>> {
    std::thread::scope(|scope| {
        let builder = std::thread::Builder::new().stack_size(MEGABYTE);
        Ok(builder.spawn_scoped(scope, work)?.join().ok())
    })
}

fn files(rules: &[String]) -> Memory {
    let all = include_str!("buf_lint/protovalidate.txt");
    let start = all.split("validate.proto --\n").nth(1).unwrap_or_default();
    let validate = start.split("\n-- ").next().unwrap_or_default();
    let example = "min_len = 2;\n  repeated string example = 34;";
    let validate = validate.replace("min_len = 2;", example);
    let mut text = "syntax = \"proto3\";\npackage a.v1;\nimport \"buf/validate/validate.proto\";\nmessage M {\n".to_owned();
    for (at, rule) in rules.iter().enumerate() {
        let quoted = rule.replace('\\', "\\\\").replace('"', "\\\"");
        let number = at + 1;
        _ = writeln!(
            text,
            "  string a{number} = {number} [(buf.validate.field) = {{cel: {{id: \"x\", message: \"m\", expression: \"{quoted}\"}}, string: {{example: \"abc\"}}}}];"
        );
    }
    text.push_str("}\n");
    let mut files = Memory::default();
    files.add("buf.yaml", "version: v2\nmodules:\n  - path: api\n  - path: deps\n    lint:\n      use: [SYNTAX_SPECIFIED]\n");
    files.add("deps/buf/validate/validate.proto", validate);
    files.add("api/a/v1/a.proto", text);
    files
}

fn run(rule: &str) -> (Report, Duration) {
    let files = files(&[rule.to_owned()]);
    let start = Instant::now();
    let report = on_small_stack(|| lint(&files, "."));
    let report = report.ok().flatten().and_then(Result::ok);
    let failed = Report {
        plugins: vec!["the run failed".to_owned()],
        ..Report::default()
    };
    (report.unwrap_or(failed), start.elapsed())
}

fn assert_not_checked(rule: &str) {
    let (report, time) = run(rule);
    let shown = rule.get(..rule.len().min(80)).unwrap_or(rule);
    assert_eq!(report.findings, [], "{shown}");
    let messages: Vec<&str> = report
        .notices
        .iter()
        .map(|found| found.message.as_str())
        .collect();
    assert_eq!(messages, [UNCHECKED], "{shown}");
    assert!(time < Duration::from_secs(90), "{shown} {time:?}");
}

#[test]
fn a_value_that_doubles_at_each_step_is_not_compared() {
    let value = format!("[1]{}", ".map(y, [y, y])".repeat(60));
    let (report, time) = run(&format!("{value}.size() == 1"));
    assert_eq!((report.findings, report.notices), (vec![], vec![]));
    assert!(time < Duration::from_secs(90), "{time:?}");
    assert_not_checked(&format!("{value} == {value}"));
}

#[test]
fn a_type_that_doubles_at_each_step_is_not_checked() {
    let rule = format!("[1]{}.size() == 1", ".map(y, {y: y})".repeat(60));
    assert_not_checked(&rule);
}

#[test]
fn a_text_that_doubles_at_each_step_is_not_checked() {
    let rule = format!("['ab']{}.size() == 1", ".map(y, y + y)".repeat(60));
    assert_not_checked(&rule);
}

#[test]
fn loops_inside_loops_are_not_checked() {
    assert_not_checked(&loops());
}

#[test]
fn many_large_patterns_are_not_checked() {
    let patterns: Vec<String> = (0..300)
        .map(|at| format!("'^(\\\\pL{{1,200}}|a{at})$'"))
        .collect();
    let list = patterns.join(",");
    assert_not_checked(&format!("[{list}].all(y, 'abc'.matches(y) || true)"));
}

#[test]
fn deep_expressions_need_little_stack() {
    for rule in [
        "(".repeat(5000),
        "[".repeat(5000),
        "{1:".repeat(5000),
        "!".repeat(5000),
        "-".repeat(5000),
        "a.".repeat(5000),
        "a(".repeat(5000),
        "true?".repeat(5000),
        "M{a:".repeat(5000),
        format!("1{}", "+1".repeat(49_000)),
        format!("this{}", ".a".repeat(49_000)),
        format!("this{}", "[0]".repeat(33_000)),
        format!("this{}", ".a()".repeat(24_000)),
        format!("this{}", "?1:1".repeat(24_000)),
        format!("this{}", " && true".repeat(12_000)),
        format!("this{}", " == 1".repeat(19_000)),
        "(".repeat(99_000),
        "-".repeat(99_000),
        format!("{}1{} == 1", "(".repeat(15), ")".repeat(15)),
        format!("1{} == 1", "+1".repeat(145)),
        format!("[1]{} == 1", "[0]".repeat(14)),
        format!("this{} == 1", ".a".repeat(140)),
        format!("{}true", "!".repeat(290)),
        format!("true{}", "||true".repeat(40)),
        format!("true{}", "?true:true".repeat(16)),
        format!("[1]{}.size() == 1", ".map(y, [y])".repeat(12)),
    ] {
        assert_eq!(run(&rule).0.plugins, Vec::<String>::new());
    }
}

fn loops() -> String {
    let mut rule = "true".to_owned();
    for at in 0..12 {
        rule = format!("[1, 2, 3, 4, 5, 6, 7, 8].all(x{at}, {rule})");
    }
    rule
}

#[test]
fn the_time_limit_reaches_expressions() {
    let files = files(&vec![loops(); 200]);
    let limit = Duration::from_millis(1500);
    let start = Instant::now();
    let result = within(Some(limit), || lint(&files, "."));
    assert_eq!(result.unwrap_err().path, "api/a/v1/a.proto");
    let time = start.elapsed();
    assert!(time < limit + Duration::from_secs(20), "{time:?}");
}
