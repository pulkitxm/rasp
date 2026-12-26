use std::path::Path;
use std::process::Command;

const GOOD: &str = "syntax = \"proto3\";\npackage x;\nmessage Good { string A = 1; }\n";
const BROKEN: &str = "syntax = \"proto3\";\npackage x;\nimport \"missing.proto\";\nmessage Broken { string A = 1; }\n";
const USES_BROKEN: &str =
    "x/uses.proto: not reached, because it imports a file with an error (x/broken.proto)";
const USES: &str = "syntax = \"proto3\";\npackage x;\nimport \"x/broken.proto\";\nmessage Uses { string A = 1; }\n";

struct Report {
    code: Option<i32>,
    found: Vec<String>,
    failed: Vec<String>,
    skipped: Vec<String>,
}

fn lint(root: &Path, files: &[&str]) -> (Vec<String>, Vec<String>) {
    let report = report(root, files);
    (report.found, report.failed)
}

fn report(root: &Path, files: &[&str]) -> Report {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json"])
        .args(files)
        .env("RASP_CACHE_DIR", root.join("cache"))
        .current_dir(root)
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&output.stderr)));
    let mut found: Vec<String> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|found| {
            format!(
                "{} {}",
                found["path"].as_str().unwrap(),
                found["rule"].as_str().unwrap()
            )
        })
        .collect();
    found.sort();
    let failed = report["failed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|failed| failed["message"].as_str().unwrap().to_owned())
        .collect();
    let mut skipped: Vec<String> = report["skipped"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| {
            format!(
                "{}: {}",
                file["path"].as_str().unwrap(),
                file["reason"].as_str().unwrap()
            )
        })
        .collect();
    skipped.sort();
    Report {
        code: output.status.code(),
        found,
        failed,
        skipped,
    }
}

const SOURCES: &str = "src/main/proto";

fn built_by_gradle(files: &[(&str, &str)]) -> tempfile::TempDir {
    let project = tempfile::tempdir().unwrap();
    std::fs::write(project.path().join("build.gradle"), "").unwrap();
    for (name, body) in files {
        let path = project.path().join(SOURCES).join(name);
        let package = Path::new(name).parent().unwrap().to_str().unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text = format!("syntax = \"proto3\";\npackage {package};\n{body}");
        std::fs::write(path, text).unwrap();
    }
    project
}

fn is_waiting(report: &Report, name: &str) -> bool {
    let start = format!("{SOURCES}/{name}: waiting for an import that its build adds");
    report.skipped.iter().any(|file| file.starts_with(&start))
}

#[test]
fn a_file_that_does_not_compile_hides_no_findings_of_its_neighbours() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    std::fs::create_dir_all(root.join("x")).unwrap();
    for (name, text) in [("good", GOOD), ("broken", BROKEN), ("uses", USES)] {
        std::fs::write(root.join(format!("x/{name}.proto")), text).unwrap();
    }
    let good = [
        "x/good.proto buf/FIELD_LOWER_SNAKE_CASE",
        "x/good.proto buf/PACKAGE_VERSION_SUFFIX",
    ];

    let (found, failed) = lint(root, &["."]);
    let expected = [&["x/broken.proto buf/COMPILE"], &good[..]].concat();
    assert_eq!(found, expected);
    assert!(failed.is_empty(), "{failed:?}");
    assert_eq!(report(root, &["."]).skipped, [USES_BROKEN]);

    let (found, failed) = lint(root, &["x/good.proto"]);
    assert_eq!(found, good);
    assert!(failed.is_empty(), "{failed:?}");

    let (found, failed) = lint(root, &["x/uses.proto"]);
    assert!(found.is_empty(), "{found:?}");
    let [message] = &failed[..] else {
        panic!("{failed:?}")
    };
    assert_eq!(
        message,
        "buf could not lint x/uses.proto: it needs x/broken.proto, which has an error in line 3: imported file does not exist"
    );
}

#[test]
fn a_file_that_the_buf_config_leaves_out_stays_out() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    std::fs::create_dir_all(root.join("x/old")).unwrap();
    std::fs::write(root.join("x/broken.proto"), BROKEN).unwrap();
    std::fs::write(root.join("x/old/good.proto"), GOOD).unwrap();
    std::fs::write(
        root.join("buf.yaml"),
        "version: v2\nmodules:\n  - path: .\n    excludes:\n      - x/old\n",
    )
    .unwrap();
    let (found, failed) = lint(root, &["."]);
    assert_eq!(found, ["x/broken.proto buf/COMPILE"]);
    assert!(failed.is_empty(), "{failed:?}");
}

#[test]
fn an_import_that_the_build_adds_fails_no_file_that_needs_it() {
    let project = built_by_gradle(&[
        (
            "shop/cart.proto",
            "import \"google/api/annotations.proto\";\nmessage Cart { string id = 1; }\n",
        ),
        (
            "web/page.proto",
            "import \"shop/cart.proto\";\nmessage Page { shop.Cart cart = 1; }\n",
        ),
    ]);
    let cart = "src/main/proto/shop/cart.proto buf/PACKAGE_VERSION_SUFFIX";
    let page = "src/main/proto/web/page.proto buf/PACKAGE_VERSION_SUFFIX";
    for (folder, certain) in [(".", &[cart, page][..]), ("src/main/proto/web", &[page])] {
        let report = report(project.path(), &[folder]);
        assert_eq!(report.code, Some(1), "{folder}: {:?}", report.failed);
        assert!(report.failed.is_empty(), "{folder}: {:?}", report.failed);
        assert_eq!(report.found, certain, "{folder}");
        assert!(is_waiting(&report, "web/page.proto"), "{folder}");
        assert_eq!(is_waiting(&report, "shop/cart.proto"), folder == ".");
    }
}

#[test]
fn a_syntax_error_next_to_an_import_that_the_build_adds_is_reported() {
    let project = built_by_gradle(&[
        (
            "x/broken.proto",
            "import \"google/api/annotations.proto\";\nmessage Broken { string id = 1 }\n",
        ),
        (
            "x/uses.proto",
            "import \"x/broken.proto\";\nmessage Uses { string A = 1; }\n",
        ),
    ]);
    let all = report(project.path(), &["."]);
    assert_eq!(all.found, ["src/main/proto/x/broken.proto buf/COMPILE"]);
    assert!(is_waiting(&all, "x/broken.proto"), "{:?}", all.skipped);
    let uses = "src/main/proto/x/uses.proto: not reached, because it imports a file with an error (src/main/proto/x/broken.proto)";
    assert!(all.skipped.contains(&uses.to_owned()), "{:?}", all.skipped);
    assert_eq!(all.skipped.len(), 2, "{:?}", all.skipped);
    assert_eq!(all.code, Some(1));
    let alone = report(project.path(), &["src/main/proto/x/uses.proto"]);
    assert!(is_waiting(&alone, "x/uses.proto"), "{:?}", alone.skipped);
}

#[test]
fn an_unusual_import_of_a_broken_file_hides_no_findings_of_its_neighbours() {
    for (uses, needs_it) in [
        (
            "syntax = \"proto3\"; package x; import \"x/broken.proto\";\n",
            true,
        ),
        (
            "edition = \"2024\";\npackage x;\nimport option \"x/broken.proto\";\n",
            true,
        ),
        (
            "syntax = \"proto3\";\npackage x;\nimport \"x/bro\" \"ken.proto\";\n",
            true,
        ),
        (
            "syntax = \"proto3\";\npackage x;\n/*\nimport \"x/broken.proto\";\n*/\n",
            false,
        ),
    ] {
        let project = tempfile::tempdir().unwrap();
        let root = project.path();
        std::fs::create_dir_all(root.join("x")).unwrap();
        for (name, text) in [("good", GOOD), ("broken", BROKEN), ("uses", uses)] {
            std::fs::write(root.join(format!("x/{name}.proto")), text).unwrap();
        }
        let report = report(root, &["."]);
        for rule in ["FIELD_LOWER_SNAKE_CASE", "PACKAGE_VERSION_SUFFIX"] {
            let finding = format!("x/good.proto buf/{rule}");
            assert!(
                report.found.contains(&finding),
                "{uses}: {:?}",
                report.found
            );
        }
        let is_linted = |found: &String| found.starts_with("x/uses.proto");
        assert_eq!(!report.found.iter().any(is_linted), needs_it, "{uses}");
        assert_eq!(report.skipped == [USES_BROKEN], needs_it, "{uses}");
        assert!(report.failed.is_empty(), "{uses}: {:?}", report.failed);
    }
}

#[test]
fn only_what_a_missing_import_causes_is_left_to_the_build() {
    for (body, is_broken) in [
        ("message A { string id = 1;\n", true),
        ("message A { string id; }\n", true),
        ("message A { string id = 1; string name = 1; }\n", true),
        ("enum E { E_A = 1; }\n", true),
        (
            "message A { google.api.Http a = 1; string id = 2 [(google.api.field) = REQUIRED]; }\n",
            false,
        ),
    ] {
        let text = format!("import public \"google/api/annotations.proto\";\n{body}");
        let project = built_by_gradle(&[("x/a.proto", &text)]);
        let report = report(project.path(), &["."]);
        let finding = "src/main/proto/x/a.proto buf/COMPILE".to_owned();
        assert_eq!(
            report.found.contains(&finding),
            is_broken,
            "{body}: {:?}",
            report.found
        );
        assert!(is_waiting(&report, "x/a.proto"), "{body}");
        assert!(report.failed.is_empty(), "{body}: {:?}", report.failed);
        assert_eq!(report.code, Some(1), "{body}");
    }
}

#[test]
fn what_a_missing_import_of_an_import_can_cause_is_left_to_the_build() {
    let project = built_by_gradle(&[
        ("x/shared.proto", "import public \"gen/price.proto\";\n"),
        (
            "x/cart.proto",
            "import \"x/shared.proto\";\nmessage Cart { gen.Price price = 1; }\n",
        ),
        (
            "x/rule.proto",
            "import \"google/protobuf/descriptor.proto\";\nimport \"gen/rule.proto\";\nextend google.protobuf.FieldOptions {\n  gen.Rule rule = 50001;\n}\nmessage Q {\n  string name = 1 [(rule).min = 1];\n  string nick = 2 [(rule) = {min: 1}];\n  repeated gen.Kind kinds = 3 [packed = true];\n}\n",
        ),
        (
            "x/user.proto",
            "import \"x/rule.proto\";\nmessage User {\n  string name = 1 [(rule).min = 1];\n}\n",
        ),
        (
            "x/page.proto",
            "import \"x/user.proto\";\nenum Page { bad = 0; }\n",
        ),
    ]);
    let report = report(project.path(), &["."]);
    let certain = [
        "cart.proto buf/PACKAGE_VERSION_SUFFIX",
        "page.proto buf/ENUM_VALUE_PREFIX",
        "page.proto buf/ENUM_VALUE_UPPER_SNAKE_CASE",
        "page.proto buf/ENUM_ZERO_VALUE_SUFFIX",
        "page.proto buf/IMPORT_USED",
        "page.proto buf/PACKAGE_VERSION_SUFFIX",
        "rule.proto buf/PACKAGE_VERSION_SUFFIX",
        "shared.proto buf/IMPORT_NO_PUBLIC",
        "shared.proto buf/PACKAGE_VERSION_SUFFIX",
        "user.proto buf/PACKAGE_VERSION_SUFFIX",
    ];
    assert_eq!(
        report.found,
        certain.map(|found| format!("src/main/proto/x/{found}"))
    );
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    for name in ["shared", "cart", "rule", "user", "page"] {
        let file = format!("x/{name}.proto");
        assert!(is_waiting(&report, &file), "{name}: {:?}", report.skipped);
    }
    assert_eq!(report.code, Some(1));
}

#[test]
fn a_wrong_name_beside_a_missing_import_is_never_called_checked() {
    for (import, body) in [
        (
            "google/api/annotations.proto",
            "Common c = 1; Cartt item = 2;",
        ),
        ("acme/public/base.proto", "Nonexistent money = 1;"),
    ] {
        let common = format!("import \"{import}\";\nmessage Common {{ string id = 1; }}\n");
        let cart = format!("import \"x/common.proto\";\nmessage Cart {{ {body} }}\n");
        let project = built_by_gradle(&[("x/common.proto", &common), ("x/cart.proto", &cart)]);
        let report = report(project.path(), &["."]);
        for name in ["x/common.proto", "x/cart.proto"] {
            assert!(is_waiting(&report, name), "{name}: {:?}", report.skipped);
        }
    }
}

#[test]
fn a_broken_file_in_another_module_leaves_out_only_the_files_that_need_it() {
    let except = "lint:\n  except: [PACKAGE_VERSION_SUFFIX]\n";
    let one = format!("version: v1\n{except}");
    let two = format!("version: v2\nmodules:\n  - path: a\n  - path: b\n{except}");
    let layouts: [&[(&str, &str)]; 2] = [
        &[("buf.yaml", &two)],
        &[
            ("buf.work.yaml", "version: v1\ndirectories: [a, b]\n"),
            ("a/buf.yaml", &one),
            ("b/buf.yaml", &one),
        ],
    ];
    for configs in layouts {
        let project = tempfile::tempdir().unwrap();
        let root = project.path();
        std::fs::create_dir_all(root.join("a/pa")).unwrap();
        std::fs::create_dir_all(root.join("b/pb")).unwrap();
        for (name, text) in configs {
            std::fs::write(root.join(name), text).unwrap();
        }
        for (name, body) in [
            ("b/pb/x", "package pb;\nmessage X { Nope a = 1; }\n"),
            ("a/pa/d", "package pa;\nimport \"pb/x.proto\";\n"),
            ("a/pa/e", "package pa;\noption go_package = \"one\";\n"),
            ("a/pa/f", "package pa;\noption go_package = \"two\";\n"),
        ] {
            let text = format!("syntax = \"proto3\";\n{body}");
            std::fs::write(root.join(format!("{name}.proto")), text).unwrap();
        }
        let report = report(root, &["."]);
        assert_eq!(
            report.found,
            [
                "a/pa/e.proto buf/PACKAGE_SAME_GO_PACKAGE",
                "a/pa/f.proto buf/PACKAGE_SAME_GO_PACKAGE",
                "b/pb/x.proto buf/COMPILE",
            ]
        );
        let left: Vec<String> = [report.failed, report.skipped].concat();
        let [message] = &left[..] else {
            panic!("{left:?}")
        };
        assert!(
            message.contains("a/pa/d.proto: ") && message.contains("b/pb/x.proto"),
            "{message}"
        );
        assert_eq!(report.code, Some(1));
    }
}

#[test]
fn an_import_is_read_from_the_root_of_the_module_first() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    std::fs::create_dir_all(root.join("shop")).unwrap();
    std::fs::write(root.join("buf.yaml"), "version: v1\n").unwrap();
    for (name, body) in [
        (
            "common",
            "package common;\nmessage Common { string id = 1; }\n",
        ),
        (
            "shop/common",
            "package shop;\nmessage Common { Nope id = 1; }\n",
        ),
        (
            "shop/cart",
            "package shop;\nimport \"common.proto\";\nmessage Cart { string A = 1; }\n",
        ),
    ] {
        let text = format!("syntax = \"proto3\";\n{body}");
        std::fs::write(root.join(format!("{name}.proto")), text).unwrap();
    }
    let report = report(root, &["."]);
    let finding = "shop/cart.proto buf/FIELD_LOWER_SNAKE_CASE".to_owned();
    assert!(report.found.contains(&finding), "{:?}", report.found);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
}

#[test]
fn a_public_import_that_only_the_project_holds_is_followed() {
    let project = built_by_gradle(&[
        ("x/money.proto", "message Money { string id = 1; }\n"),
        ("x/api.proto", "import public \"money.proto\";\n"),
        (
            "x/use.proto",
            "import \"x/api.proto\";\nmessage Use { Money money = 1; }\n",
        ),
    ]);
    let report = report(project.path(), &["."]);
    let is_broken = |found: &String| found.contains("COMPILE");
    assert!(!report.found.iter().any(is_broken), "{:?}", report.found);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
}
