use std::path::Path;
use std::process::Command;

const GOOD: &str = "syntax = \"proto3\";\npackage x;\nmessage Good { string A = 1; }\n";
const BROKEN: &str = "syntax = \"proto3\";\npackage x;\nimport \"missing.proto\";\nmessage Broken { string A = 1; }\n";
const USES: &str = "syntax = \"proto3\";\npackage x;\nimport \"x/broken.proto\";\nmessage Uses { string A = 1; }\n";

const USES_BROKEN: &str = "buf could not lint x/uses.proto: it needs x/broken.proto, which has an error in line 3: imported file does not exist";

fn lint(root: &Path, files: &[&str]) -> (Vec<String>, Vec<String>) {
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
    (found, failed)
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
    assert_eq!(failed, [USES_BROKEN]);

    let (found, failed) = lint(root, &["x/good.proto"]);
    assert_eq!(found, good);
    assert!(failed.is_empty(), "{failed:?}");

    let (found, failed) = lint(root, &["x/uses.proto"]);
    assert!(found.is_empty(), "{found:?}");
    assert_eq!(failed, [USES_BROKEN]);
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
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    for name in ["shop", "web"] {
        std::fs::create_dir_all(root.join("src/main/proto").join(name)).unwrap();
    }
    std::fs::write(root.join("build.gradle"), "").unwrap();
    std::fs::write(
        root.join("src/main/proto/shop/cart.proto"),
        "syntax = \"proto3\";\npackage shop;\nimport \"google/api/annotations.proto\";\nmessage Cart { string id = 1; }\n",
    )
    .unwrap();
    std::fs::write(
        root.join("src/main/proto/web/page.proto"),
        "syntax = \"proto3\";\npackage web;\nimport \"shop/cart.proto\";\nmessage Page { shop.Cart cart = 1; }\n",
    )
    .unwrap();
    for folder in [".", "src/main/proto/web"] {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", folder])
            .env("RASP_CACHE_DIR", root.join("cache"))
            .current_dir(root)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "{folder}: {text}");
        assert!(
            text.replace('\\', "/")
                .contains("could not lint src/main/proto/web/page.proto"),
            "{folder}: {text}"
        );
    }
}

#[test]
fn a_syntax_error_next_to_an_import_that_the_build_adds_is_reported() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    std::fs::create_dir_all(root.join("src/main/proto/x")).unwrap();
    std::fs::write(root.join("build.gradle"), "").unwrap();
    let broken = "syntax = \"proto3\";\npackage x;\nimport \"google/api/annotations.proto\";\nmessage Broken { string id = 1 }\n";
    for (name, text) in [("broken", broken), ("uses", USES)] {
        std::fs::write(root.join(format!("src/main/proto/x/{name}.proto")), text).unwrap();
    }
    let (found, failed) = lint(root, &["."]);
    assert_eq!(found, ["src/main/proto/x/broken.proto buf/COMPILE"]);
    assert_eq!(failed.len(), 2, "{failed:?}");
    let (_, failed) = lint(root, &["src/main/proto/x/uses.proto"]);
    assert!(failed[0].contains("has an error in line 4"), "{failed:?}");
}

#[test]
fn an_unusual_import_of_a_broken_file_hides_no_findings_of_its_neighbours() {
    for uses in [
        "syntax = \"proto3\"; package x; import \"x/broken.proto\";\n",
        "edition = \"2024\";\npackage x;\nimport option \"x/broken.proto\";\n",
        "syntax = \"proto3\";\npackage x;\nimport \"x/bro\" \"ken.proto\";\n",
        "syntax = \"proto3\";\npackage x;\n/*\nimport \"x/broken.proto\";\n*/\n",
    ] {
        let project = tempfile::tempdir().unwrap();
        let root = project.path();
        std::fs::create_dir_all(root.join("x")).unwrap();
        for (name, text) in [("good", GOOD), ("broken", BROKEN), ("uses", uses)] {
            std::fs::write(root.join(format!("x/{name}.proto")), text).unwrap();
        }
        let (found, failed) = lint(root, &["."]);
        for rule in ["FIELD_LOWER_SNAKE_CASE", "PACKAGE_VERSION_SUFFIX"] {
            let finding = format!("x/good.proto buf/{rule}");
            assert!(found.contains(&finding), "{uses}: {found:?}");
        }
        let is_linted = found.iter().any(|found| found.starts_with("x/uses.proto"));
        assert_ne!(
            is_linted,
            failed == [USES_BROKEN],
            "{uses}: {found:?} {failed:?}"
        );
    }
}

#[test]
fn only_what_a_missing_import_causes_is_left_to_the_build() {
    let head =
        "syntax = \"proto3\";\npackage x;\nimport public \"google/api/annotations.proto\";\n";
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
        let project = tempfile::tempdir().unwrap();
        let root = project.path();
        let folder = root.join("src/main/proto/x");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(root.join("build.gradle"), "").unwrap();
        std::fs::write(folder.join("a.proto"), format!("{head}{body}")).unwrap();
        let (found, failed) = lint(root, &["."]);
        let is_found = found.contains(&"src/main/proto/x/a.proto buf/COMPILE".to_owned());
        assert_eq!(is_found, is_broken, "{body}: {found:?}");
        assert_eq!(failed.len(), 1, "{body}: {failed:?}");
    }
}

#[test]
fn a_type_from_the_import_of_an_import_is_left_to_the_build() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    let folder = root.join("src/main/proto/x");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(root.join("build.gradle"), "").unwrap();
    std::fs::write(
        folder.join("shared.proto"),
        "syntax = \"proto3\";\npackage x;\nimport public \"gen/price.proto\";\n",
    )
    .unwrap();
    std::fs::write(
        folder.join("cart.proto"),
        "syntax = \"proto3\";\npackage x;\nimport \"x/shared.proto\";\nmessage Cart { gen.Price price = 1; }\n",
    )
    .unwrap();
    let (found, failed) = lint(root, &["."]);
    assert!(found.is_empty(), "{found:?}");
    assert_eq!(failed.len(), 2, "{failed:?}");
    assert!(
        failed[0].contains("cart.proto: it needs src/main/proto/x/shared.proto"),
        "{failed:?}"
    );
}

#[test]
fn options_of_a_type_from_a_missing_import_are_left_to_the_build() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    let folder = root.join("src/main/proto/x");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(root.join("build.gradle"), "").unwrap();
    std::fs::write(
        folder.join("rule.proto"),
        "syntax = \"proto3\";\npackage x;\nimport \"google/protobuf/descriptor.proto\";\nimport \"gen/rule.proto\";\nextend google.protobuf.FieldOptions {\n  gen.Rule rule = 50001;\n}\nmessage Q {\n  string name = 1 [(rule).min = 1];\n  string nick = 2 [(rule) = {min: 1}];\n  repeated gen.Kind kinds = 3 [packed = true];\n}\n",
    )
    .unwrap();
    std::fs::write(
        folder.join("user.proto"),
        "syntax = \"proto3\";\npackage x;\nimport \"x/rule.proto\";\nmessage User {\n  string name = 1 [(rule).min = 1];\n}\n",
    )
    .unwrap();
    std::fs::write(
        folder.join("page.proto"),
        "syntax = \"proto3\";\npackage x;\nimport \"x/user.proto\";\nenum Page { bad = 0; }\n",
    )
    .unwrap();
    let (found, failed) = lint(root, &["."]);
    assert!(found.is_empty(), "{found:?}");
    for name in ["rule", "user", "page"] {
        let file = format!("could not lint src/main/proto/x/{name}.proto:");
        assert!(
            failed.iter().any(|failed| failed.contains(&file)),
            "{name}: {failed:?}"
        );
    }
}

#[test]
fn a_broken_file_in_another_module_fails_only_the_files_that_need_it() {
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
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "."])
            .env("RASP_CACHE_DIR", root.join("cache"))
            .current_dir(root)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        let (found, failed) = lint(root, &["."]);
        assert_eq!(
            found,
            [
                "a/pa/e.proto buf/PACKAGE_SAME_GO_PACKAGE",
                "a/pa/f.proto buf/PACKAGE_SAME_GO_PACKAGE",
                "b/pb/x.proto buf/COMPILE",
            ]
        );
        let [message] = &failed[..] else {
            panic!("{failed:?}")
        };
        assert!(
            message.contains("a/pa/d.proto: it needs b/pb/x.proto"),
            "{message}"
        );
    }
}

#[test]
fn a_wrong_name_is_reported_when_the_missing_import_cannot_cause_it() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    let folder = root.join("src/main/proto/x");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(root.join("build.gradle"), "").unwrap();
    for (name, body) in [
        (
            "common",
            "import \"google/api/annotations.proto\";\nmessage Common { string id = 1; }\n",
        ),
        (
            "cart",
            "import \"x/common.proto\";\nmessage Cart { Common c = 1; Cartt item = 2; }\n",
        ),
    ] {
        let text = format!("syntax = \"proto3\";\npackage x;\n{body}");
        std::fs::write(folder.join(format!("{name}.proto")), text).unwrap();
    }
    let (found, failed) = lint(root, &["."]);
    assert_eq!(found, ["src/main/proto/x/cart.proto buf/COMPILE"]);
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert!(failed[0].contains("common.proto"), "{failed:?}");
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
    let (found, failed) = lint(root, &["."]);
    let finding = "shop/cart.proto buf/FIELD_LOWER_SNAKE_CASE".to_owned();
    assert!(found.contains(&finding), "{found:?}");
    assert!(failed.is_empty(), "{failed:?}");
}

#[test]
fn a_public_import_that_buf_does_not_find_is_missing_although_a_file_has_its_name() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    let folder = root.join("src/main/proto/x");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(root.join("build.gradle"), "").unwrap();
    for (name, body) in [
        ("money", "message Money { string id = 1; }\n"),
        ("api", "import public \"money.proto\";\n"),
        (
            "use",
            "import \"x/api.proto\";\nmessage Use { Money money = 1; }\n",
        ),
    ] {
        let text = format!("syntax = \"proto3\";\npackage x;\n{body}");
        std::fs::write(folder.join(format!("{name}.proto")), text).unwrap();
    }
    let (found, failed) = lint(root, &["."]);
    assert!(
        !found.iter().any(|found| found.contains("COMPILE")),
        "{found:?}"
    );
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert!(failed[0].contains("use.proto: it needs"), "{failed:?}");
}

#[test]
fn an_import_with_public_in_its_path_is_not_a_public_import() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    let folder = root.join("src/main/proto/x");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(root.join("build.gradle"), "").unwrap();
    for (name, body) in [
        ("api", "import \"acme/public/base.proto\"; // public\n"),
        (
            "use",
            "import \"x/api.proto\";\nmessage Use { Nonexistent money = 1; }\n",
        ),
    ] {
        let text = format!("syntax = \"proto3\";\npackage x;\n{body}");
        std::fs::write(folder.join(format!("{name}.proto")), text).unwrap();
    }
    let (found, _) = lint(root, &["."]);
    assert!(
        found.contains(&"src/main/proto/x/use.proto buf/COMPILE".to_owned()),
        "{found:?}"
    );
}
