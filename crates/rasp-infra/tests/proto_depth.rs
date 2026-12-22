use std::io;

use rasp_infra::buf::{Memory, lint};
use rasp_infra::proto::format;

const MEGABYTE: usize = 1 << 20;

fn on_small_stack<T: Send>(work: impl FnOnce() -> T + Send) -> io::Result<Option<T>> {
    std::thread::scope(|scope| {
        let builder = std::thread::Builder::new().stack_size(MEGABYTE);
        Ok(builder.spawn_scoped(scope, work)?.join().ok())
    })
}

fn nested(
    before: &str,
    open: &str,
    middle: &str,
    close: &str,
    after: &str,
    depth: usize,
) -> String {
    let (open, close) = (open.repeat(depth), close.repeat(depth));
    format!("syntax = \"proto2\";\npackage p;\n{before}{open}{middle}{close}{after}\n")
}

#[test]
fn deep_files_need_little_stack() {
    let descriptor = "import \"google/protobuf/descriptor.proto\";\nmessage O { repeated O s = 1; optional int32 n = 2; }\nextend google.protobuf.FileOptions { optional O o = 50000; }\n";
    let mut texts = Vec::new();
    for depth in [30, 31, 50, 63, 64, 90, 98, 99, 100, 101, 5_000, 100_000] {
        for (before, open, middle, close, after) in [
            ("", "message A {", "optional int32 a = 1;", "}", ""),
            ("message M {", "optional group G = 1 {", "", "}", "}"),
            (
                "message M {",
                "extend M { optional group G = 1 {",
                "",
                "}}",
                "}",
            ),
            ("message M {", "oneof o {", "", "}", "}"),
            ("", "{", "", "}", ""),
            ("option a = ", "{ a: ", "1", "}", ";"),
            ("option a = ", "{ a ", "{}", "}", ";"),
            ("option a = ", "[", "1", "]", ";"),
            ("option a = ", "{ a: [", "1", "]}", ";"),
            ("option a = ", "<a:", "1", ">", ";"),
            ("option a = ", "-", "1", "", ";"),
            ("option a = ", "1 to ", "1", "", ";"),
            ("option a = ", "a: ", "1", "", ";"),
            ("option a = ", "(", "1", ")", ";"),
            ("option ", "(a.", "b", ")", " = 1;"),
            ("option ", "(", "b", ")", " = 1;"),
            ("message M {", "optional ", "int32 a = 1;", "", "}"),
            ("message M { ", "map<int32, ", "int32", ">", " a = 1; }"),
            ("message M { ", "a<", "int32", ">", " a = 1; }"),
            ("message M { reserved ", "[", "1", "]", "; }"),
            ("message M { reserved ", "1 to ", "2", "", "; }"),
            ("service S { rpc A(", "stream ", "M", "", ") returns (M); }"),
            (
                "service S { rpc A(M) returns (M) ",
                "{ option a = {",
                "",
                "}; }",
                " }",
            ),
            (
                "message M { optional int32 a = 1 ",
                "[a = ",
                "1",
                "]",
                "; }",
            ),
            (descriptor, "", "", "", ""),
        ] {
            texts.push(nested(before, open, middle, close, after, depth));
            texts.push(nested(before, open, "", "", "", depth));
            texts.push(nested(before, "", "", close, "", depth));
        }
        for (open, close) in [("{ s: ", "}"), ("{ s ", "}"), ("{ s: [", "]}")] {
            let before = format!("{descriptor}option (o) = ");
            texts.push(nested(&before, open, "{ n: 1 }", close, ";", depth));
        }
        let path = ".s".repeat(depth);
        texts.push(nested(
            descriptor,
            "",
            &format!("option (o){path} = {{ n: 1 }};"),
            "",
            "",
            1,
        ));
    }
    let packages = texts.iter().enumerate().map(|(at, text)| {
        let package = format!("package p{at};");
        (
            format!("p{at}/a.proto"),
            text.replacen("package p;", &package, 1),
        )
    });
    let files: Memory = packages.collect();
    let failed: Vec<&str> = on_small_stack(|| {
        let report = lint(&files, ".");
        let missing = report.is_ok_and(|report| report.files != texts.len());
        let failed = texts
            .iter()
            .map(String::as_str)
            .filter(|text| format(text).is_ok_and(|once| format(&once).ok() != Some(once)));
        failed.chain(missing.then_some("missing files")).collect()
    })
    .ok()
    .flatten()
    .unwrap_or_else(|| vec!["the run failed"]);
    let shown: Vec<&str> = failed
        .iter()
        .map(|text| text.get(..90).unwrap_or(text))
        .collect();
    assert_eq!(shown, Vec::<&str>::new());
}
