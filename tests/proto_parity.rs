use std::path::{Path, PathBuf};
use std::process::Command;

fn official() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("RASP_PARITY_BUF") {
        return Some(PathBuf::from(path));
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "RASP_PARITY_BUF must point at the official buf binary in CI"
    );
    None
}

fn rasp(root: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("RASP_OFFLINE", "1")
        .env("RASP_TOOLS_DIR", root.join("no-tools"))
        .output()
        .unwrap()
}

fn write(root: &Path, files: &[&str]) {
    for (index, text) in files.iter().enumerate() {
        std::fs::write(root.join(format!("{index}.proto")), text).unwrap();
    }
}

fn read(root: &Path, index: usize) -> String {
    std::fs::read_to_string(root.join(format!("{index}.proto"))).unwrap()
}

const FILES: &[&str] = &[
    "syntax=\"proto3\";\npackage demo.v1;\nimport \"google/protobuf/timestamp.proto\";\nmessage User{string name=1;google.protobuf.Timestamp created=2;\nenum Kind{KIND_UNSPECIFIED=0;KIND_ADMIN=1;}}\n",
    "syntax = \"proto3\";\npackage demo.v1;\nservice Users {   rpc Get(GetRequest) returns (GetResponse);rpc Watch(stream A)returns(stream B){option deprecated=true;}}\nmessage GetRequest{string id=1;}\nmessage GetResponse{string name=1;}\n",
    "// license\n\noption java_package=\"b\";\noption go_package=\"a\";\nimport \"z.proto\"; // z\nimport public \"a.proto\";\npackage p; syntax = \"proto2\";\n\n\n\nmessage A {}\n",
    "syntax = \"proto2\";\nmessage A {\n  optional group G = 1 { required int32 a = 1 [default=-1,(x).y={a:1 b:[1,2] c<d:\"e\" \"f\">}]; }\n  extensions 100 to max;\n  reserved 1,2 to 5;reserved \"a\",\"b\";\n  extend B { optional string s = 7; }\n}\n",
    "syntax = \"proto3\";\nmessage A {\n  // lead\n  oneof o { // open\n    int32 a = 1; /* one */ // two\n\n    // lead b\n    map<string,B> b=2; };;\n  // last\n}\n// end\n",
    "syntax = \"proto3\";\r\noption (a.b).c = {\r\n  // in\r\n  k: 'v' // t\r\n  [x.y/z.W] { q: 1 }\r\n  l: [ {b: 1}, {c: 2}, ],\r\n};\r\nenum E{option allow_alias=true;A=0;B=0x0 [deprecated=true];}\r\n",
    "edition = \"2023\";\noption features.field_presence = IMPLICIT;\nmessage A { reserved foo, bar; int32 x = 1 [features = { field_presence: EXPLICIT }, deprecated = true, (long.option.name) = \"value\"]; }\n",
];

#[test]
fn fmt_matches_buf_format() {
    let Some(buf) = official() else {
        return;
    };
    let dirs = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
    for dir in &dirs {
        write(dir.path(), FILES);
    }
    let status = Command::new(&buf)
        .args(["format", "--write"])
        .current_dir(dirs[0].path())
        .status()
        .unwrap();
    assert!(status.success(), "buf format failed");
    let output = rasp(dirs[1].path(), &["fmt", "."]);
    assert!(
        output.status.success(),
        "rasp fmt failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    for (index, text) in FILES.iter().enumerate() {
        let got = read(dirs[1].path(), index);
        assert_ne!(got, *text, "the file was reformatted");
        assert_eq!(got, read(dirs[0].path(), index), "{text}");
    }
    let output = rasp(dirs[1].path(), &["fmt", "--check", "."]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
}

#[test]
fn the_result_is_the_one_buf_format_settles_on() {
    let text = "syntax = \"proto3\";\n\noption (a) = {\n  b: true, // c\n  d: 1\n};\n";
    let settled = "syntax = \"proto3\";\n\noption (a) = {\n  b: true\n  /* c */\n  d: 1\n};\n";
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), &[text]);
    let output = rasp(dir.path(), &["fmt", "."]);
    assert!(
        output.status.success(),
        "rasp fmt failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(read(dir.path(), 0), settled);
    let Some(buf) = official() else {
        return;
    };
    write(dir.path(), &[text]);
    let mut results = Vec::new();
    for _ in 0..4 {
        let status = Command::new(&buf)
            .args(["format", "--write"])
            .current_dir(dir.path())
            .status()
            .unwrap();
        assert!(status.success(), "buf format failed");
        results.push(read(dir.path(), 0));
    }
    assert_ne!(
        results[0], settled,
        "buf format is stable now, so this difference can go"
    );
    assert_eq!(results[2..], [settled, settled]);
}

#[test]
fn a_file_with_a_syntax_error_is_reported_and_kept() {
    let texts = [
        "syntax = \"proto3\";\nmessage  A {\n  map<, int32> a = 1;\n}\n",
        "syntax = \"proto3\";\nmessage  {\n",
    ];
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), &texts);
    for (index, (text, line)) in texts.iter().zip(["3:", "2:"]).enumerate() {
        let output = rasp(dir.path(), &["fmt", &format!("{index}.proto")]);
        assert!(!output.status.success(), "syntax errors fail");
        let shown = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(shown.contains(line), "{shown}");
        assert_eq!(read(dir.path(), index), *text);
    }
}
