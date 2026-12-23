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
    "// license\n\nsyntax = \"proto2\"; option java_package=\"b\";\noption go_package=\"a\";\nimport \"z.proto\"; // z\nimport public \"a.proto\";\npackage p;\n\n\n\nmessage A {}\n",
    "syntax = \"proto2\";\nmessage A {\n  optional group G = 1 { required int32 a = 1 [default=-1,(x).y={a:1 b:[1,2] c<d:\"e\" \"f\">}]; }\n  extensions 100 to max;\n  reserved 1,2 to 5;reserved \"a\",\"b\";\n  extend B { optional string s = 7; }\n}\n",
    "syntax = \"proto3\";\nmessage A {\n  // lead\n  oneof o { // open\n    int32 a = 1; /* one */ // two\n\n    // lead b\n    B b=2; };;\n  // last\n}\n// end\n",
    "syntax = \"proto3\";\r\noption (a.b).c = {\r\n  // in\r\n  k: 'v' // t\r\n  [x.y/z.W] { q: 1 }\r\n  l: [ {b: 1}, {c: 2} ],\r\n};\r\nenum E{option allow_alias=true;A=0;B=0x0 [deprecated=true];}\r\n",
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
        String::from_utf8_lossy(&output.stdout)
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
        "package  p;\nsyntax = \"proto3\";\n",
    ];
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), &texts);
    for (index, (text, line)) in texts.iter().zip(["3:", "2:", "2:"]).enumerate() {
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

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    (dir, root)
}

type ProtoFinding = (String, u64, u64, String);

fn buf_lint(buf: &Path, dir: &Path) -> Vec<ProtoFinding> {
    buf_findings(buf, dir, &["lint"])
}

fn buf_findings(buf: &Path, dir: &Path, args: &[&str]) -> Vec<ProtoFinding> {
    let output = Command::new(buf)
        .args(args)
        .arg("--error-format=json")
        .current_dir(dir)
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| {
            let v: serde_json::Value = serde_json::from_str(line).unwrap();
            (
                v["path"].as_str().unwrap().replace('\\', "/"),
                v["start_line"].as_u64().unwrap().max(1),
                v["start_column"].as_u64().unwrap().max(1),
                format!("buf/{}", v["type"].as_str().unwrap()),
            )
        })
        .collect()
}

fn proto_findings(root: &Path) -> Vec<ProtoFinding> {
    findings_and_code(root, &[Some(0), Some(1)])
}

fn findings_and_code(root: &Path, codes: &[Option<i32>]) -> Vec<ProtoFinding> {
    let output = rasp(root, &["lint", "--output-format", "json", "."]);
    assert!(
        codes.contains(&output.status.code()),
        "rasp lint failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "rasp lint printed invalid JSON ({e}): {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    });
    let mut got: Vec<ProtoFinding> = value["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["path"].as_str().unwrap().to_owned(),
                d["line"].as_u64().unwrap(),
                d["column"].as_u64().unwrap(),
                d["rule"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    got.sort();
    got
}

#[test]
fn a_failing_buf_module_leaves_the_findings_of_the_others() {
    let Some(buf) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let message = "syntax = \"proto3\";\npackage demo.v1;\nmessage bad_name {}\n";
    for (module, rule) in [("broken", "NO_SUCH_RULE"), ("good", "MESSAGE_PASCAL_CASE")] {
        let module = dir.path().join(module);
        std::fs::create_dir_all(&module).unwrap();
        std::fs::write(module.join("a.proto"), message).unwrap();
        std::fs::write(
            module.join("buf.yaml"),
            format!("version: v2\nlint:\n  use:\n    - {rule}\n"),
        )
        .unwrap();
    }
    let expected: Vec<ProtoFinding> = buf_lint(&buf, &dir.path().join("good"))
        .into_iter()
        .map(|(path, line, column, rule)| (format!("good/{path}"), line, column, rule))
        .collect();
    assert_eq!(expected.len(), 1);
    assert_eq!(findings_and_code(dir.path(), &[Some(2)]), expected);
    let output = rasp(dir.path(), &["lint", "."]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("buf could not lint broken: \"NO_SUCH_RULE\" is not a known rule"),
        "{stderr}"
    );
}

#[test]
fn proto_lint_matches_buf_lint() {
    let Some(buf) = official() else {
        return;
    };
    let files = [
        (
            "buf.yaml",
            "version: v2\nmodules:\n  - path: proto\nlint:\n  use:\n    - STANDARD\n  except:\n    - PACKAGE_VERSION_SUFFIX\n",
        ),
        (
            "proto/demo/v1/user.proto",
            "syntax = \"proto3\";\n\npackage demo.v1;\n\nmessage user_info {\n  string Name = 1;\n}\n\nenum Kind {\n  ADMIN = 0;\n}\n",
        ),
        (
            "proto/other.proto",
            "syntax = \"proto3\";\n\npackage other;\n\nmessage Thing {\n  string id = 1;\n}\n",
        ),
    ];
    let (_dir, root) = project(&files);
    let mut want = buf_lint(&buf, &root);
    want.sort();
    assert!(want.len() >= 3, "{want:?}");
    assert_eq!(proto_findings(&root), want);
}

fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .args(["-c", "user.name=demo", "-c", "user.email=demo@example.com"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(root)
        .env_remove("GIT_DIR")
        .env_remove("GIT_INDEX_FILE")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "git {args:?}: {stderr}");
}

#[test]
fn proto_lint_against_a_commit_matches_buf_breaking() {
    let Some(buf) = official() else {
        return;
    };
    let config = "version: v2\nmodules:\n  - path: proto\n  - path: more\n    breaking:\n      use: [WIRE]\nlint:\n  use: [IMPORT_USED]\nbreaking:\n  use: [FILE, PACKAGE, WIRE_JSON]\n  except: [FIELD_SAME_JSON_NAME]\n";
    let old = "syntax = \"proto3\";\npackage demo.v1;\nimport \"kinds.proto\";\nmessage User {\n  string name = 1;\n  int32 age = 2;\n  Kind kind = 3;\n  oneof id {\n    string mail = 4;\n    int64 number = 5;\n  }\n}\nservice Users {\n  rpc Get(User) returns (User);\n  rpc Watch(User) returns (stream User);\n}\n";
    let new = "syntax = \"proto3\";\npackage demo.v1;\nimport \"kinds.proto\";\nmessage User {\n  string full_name = 1;\n  int64 age = 2;\n  repeated Kind kind = 3;\n  string mail = 4;\n}\nservice Users {\n  rpc Watch(User) returns (User);\n}\n";
    let old_kinds = "syntax = \"proto3\";\npackage demo.v1;\nenum Kind {\n  KIND_UNSPECIFIED = 0;\n  KIND_ADMIN = 1;\n}\n";
    let new_kinds = "syntax = \"proto3\";\npackage demo.v1;\nenum Kind {\n  KIND_UNSPECIFIED = 0;\n  KIND_OWNER = 1;\n}\n";
    let (_dir, root) = project(&[
        ("rasp.toml", "[lint.protobuf]\nagainst = \"main\"\n"),
        ("buf.yaml", config),
        ("proto/user.proto", old),
        ("more/kinds.proto", old_kinds),
    ]);
    git(&root, &["init", "-q", "-b", "main"]);
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "--no-verify", "-m", "old"]);
    std::fs::write(root.join("proto/user.proto"), new).unwrap();
    std::fs::write(root.join("more/kinds.proto"), new_kinds).unwrap();
    let args = ["breaking", "--against", ".git#branch=main"];
    let mut want = buf_findings(&buf, &root, &args);
    want.sort();
    assert!(want.len() >= 10, "{want:?}");
    assert_eq!(proto_findings(&root), want);
}

#[test]
fn a_registry_dependency_is_not_downloaded_and_a_warning_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(
        root.join("buf.yaml"),
        "version: v2\ndeps:\n  - buf.build/googleapis/googleapis\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("demo/v1")).unwrap();
    std::fs::write(
        root.join("demo/v1/user.proto"),
        "syntax = \"proto3\";\n\npackage demo.v1;\n\nimport \"google/type/date.proto\";\n\nmessage user_info {\n  google.type.Date date = 1;\n}\n",
    )
    .unwrap();
    let output = rasp(&root, &["lint", "."]);
    let shown = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(shown.contains("buf/MESSAGE_PASCAL_CASE"), "{shown}");
    assert!(!shown.contains("buf/COMPILE"), "{shown}");
    assert!(shown.contains("buf.build/googleapis/googleapis"), "{shown}");
}

#[test]
fn a_broken_file_outside_the_lint_matters_only_to_files_that_import_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(root.join("good.proto"), "syntax = \"proto3\";\n").unwrap();
    std::fs::create_dir_all(root.join("third_party")).unwrap();
    std::fs::write(
        root.join("third_party/broken.proto"),
        "syntax = \"proto3\";\n\nmessage A {\n  Missing b = 1;\n}\n",
    )
    .unwrap();
    let good = (
        "good.proto".to_owned(),
        1,
        1,
        "buf/PACKAGE_DEFINED".to_owned(),
    );
    assert_eq!(proto_findings(&root), std::slice::from_ref(&good));
    std::fs::write(
        root.join("uses.proto"),
        "syntax = \"proto3\";\nimport \"third_party/broken.proto\";\n",
    )
    .unwrap();
    assert_eq!(findings_and_code(&root, &[Some(2)]), [good]);
    let output = rasp(&root, &["lint", "."]);
    let shown = String::from_utf8_lossy(&output.stderr);
    let cause = "uses.proto: it needs third_party/broken.proto, which has an error in line 4";
    assert!(shown.contains(cause), "{shown}");
}

#[test]
fn proto_files_of_a_maven_or_gradle_module_match_buf_lint_in_their_source_folder() {
    let Some(buf) = official() else {
        return;
    };
    let address =
        "syntax = \"proto3\";\n\npackage demo;\n\nmessage Address {\n  string streetName = 1;\n}\n";
    let person = "syntax = \"proto3\";\n\npackage demo;\n\nimport \"demo/address.proto\";\nimport \"google/protobuf/timestamp.proto\";\n\nmessage Person {\n  Address homeAddress = 1;\n  google.protobuf.Timestamp born = 2;\n}\n";
    let flat = "syntax = \"proto3\";\n\npackage com.acme.orders;\n\nimport \"item.proto\";\n\nmessage Order {\n  Item firstItem = 1;\n}\n";
    let item = "syntax = \"proto3\";\n\npackage com.acme.orders;\n\nmessage Item {\n  string itemName = 1;\n}\n";
    let rooted = "syntax = \"proto3\";\n\npackage acme.v1;\n\nimport \"protos/acme/v1/kind.proto\";\n\nmessage Shape {\n  Kind shapeKind = 1;\n}\n";
    let kind =
        "syntax = \"proto3\";\n\npackage acme.v1;\n\nmessage Kind {\n  string kindName = 1;\n}\n";
    let folders: &[(&str, &[(&str, &str)])] = &[
        (
            "api/src/main/proto",
            &[
                ("demo/address.proto", address),
                ("demo/person.proto", person),
            ],
        ),
        (
            "store/src/main/proto",
            &[
                ("demo/address.proto", address),
                ("demo/person.proto", person),
            ],
        ),
        (
            "orders/src/test/protobuf",
            &[("item.proto", item), ("order.proto", flat)],
        ),
        (
            "definitions",
            &[
                ("demo/address.proto", address),
                ("demo/person.proto", person),
            ],
        ),
    ];
    let files: Vec<(String, &str)> = folders
        .iter()
        .flat_map(|(folder, files)| {
            files
                .iter()
                .map(move |(rel, text)| (format!("{folder}/{rel}"), *text))
        })
        .collect();
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(rel, text)| (rel.as_str(), *text))
        .collect();
    let (_dir, root) = project(&files);
    let mut want = Vec::new();
    for (folder, _) in folders {
        want.extend(
            buf_lint(&buf, &root.join(folder))
                .into_iter()
                .map(|(path, line, column, rule)| (format!("{folder}/{path}"), line, column, rule)),
        );
    }
    want.sort();
    assert!(want.iter().all(|(_, _, _, rule)| rule != "buf/COMPILE"));
    assert_eq!(proto_findings(&root), want);

    let (_dir, root) = project(&[
        ("protos/acme/v1/kind.proto", kind),
        ("protos/acme/v1/shape.proto", rooted),
    ]);
    let found = proto_findings(&root);
    assert!(
        found.iter().all(|(_, _, _, rule)| rule != "buf/COMPILE"),
        "{found:?}"
    );
}

#[test]
fn a_proto_import_that_only_the_build_provides_is_a_warning() {
    let broken = "syntax = \"proto3\";\n\npackage demo;\n\nimport \"validate/validate.proto\";\n\nmessage Person {\n  validate.Rules rules = 1;\n}\n";
    let (_dir, root) = project(&[
        ("pom.xml", "<project></project>\n"),
        ("src/main/proto/demo/person.proto", broken),
    ]);
    let output = rasp(&root, &["lint", "."]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(proto_findings(&root), []);
    assert_eq!(output.status.code(), Some(0), "{stderr}");
    assert!(
        stderr.contains(
            "buf could not lint src/main/proto/demo/person.proto: line 5 imports a file that is not in src/main/proto"
        ),
        "{stderr}"
    );
    std::fs::write(
        root.join("buf.yaml"),
        "version: v2\nmodules:\n  - path: src/main/proto\n",
    )
    .unwrap();
    assert!(
        proto_findings(&root)
            .iter()
            .any(|(_, line, _, rule)| *line == 5 && rule == "buf/COMPILE")
    );
}

#[test]
fn a_missing_proto_import_is_an_error_without_a_build_that_provides_it() {
    let Some(buf) = official() else {
        return;
    };
    let broken = "syntax = \"proto3\";\n\npackage demo;\n\nimport \"demo/missing.proto\";\n\nmessage Person {\n  demo.Gone gone = 1;\n}\n";
    let (_dir, root) = project(&[("demo/person.proto", broken)]);
    let mut want = buf_lint(&buf, &root);
    want.sort();
    assert!(
        want.iter()
            .any(|(_, line, _, rule)| *line == 5 && rule == "buf/COMPILE"),
        "{want:?}"
    );
    assert_eq!(proto_findings(&root), want);
}
