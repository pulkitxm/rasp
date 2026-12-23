use std::path::{Path, PathBuf};
use std::process::Command;

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("a project");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    (dir, root)
}

fn lint(root: &Path, args: &[&str]) -> (Option<i32>, Vec<String>, Vec<String>) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json"])
        .args(args)
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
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
                "{}:{} {}",
                found["path"].as_str().unwrap(),
                found["line"],
                found["rule"].as_str().unwrap()
            )
        })
        .collect();
    found.sort();
    let mut failed: Vec<String> = report["failed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|failed| failed["message"].as_str().unwrap().to_owned())
        .collect();
    failed.sort();
    (output.status.code(), found, failed)
}

const USER: &str = "syntax = \"proto3\";\r\npackage shop.v1;\r\nimport \"Shared.proto\";\r\nimport \"google/protobuf/any.proto\";\r\nmessage Order { Shared Total = 1; google.protobuf.Any extra = 2; }";

const SHARED: &str = "syntax = \"proto3\";\nimport \"deep/Money.proto\";\nmessage Shared { deep.Money amount = 1; }\n";

const MONEY: &str = "syntax = \"proto3\";\npackage deep;\nmessage Money { int64 cents = 1; }\n";

const NAME: &str = "FIELD_LOWER_SNAKE_CASE";

fn named<'a>(found: &'a [String], rule: &str) -> Vec<&'a str> {
    found
        .iter()
        .filter_map(|found| found.strip_suffix(rule)?.strip_suffix(" buf/"))
        .collect()
}

#[test]
fn an_import_from_another_source_folder_of_the_project_is_found() {
    for build in ["build.sbt", "notes.txt"] {
        let (_dir, root) = project(&[
            (build, ""),
            ("orders/src/main/protobuf/Order.proto", USER),
            ("base/src/main/protobuf/Shared.proto", SHARED),
            ("base/src/main/protobuf/deep/Money.proto", MONEY),
        ]);
        for args in [&["."][..], &["orders/src/main/protobuf/Order.proto"]] {
            let (code, found, failed) = lint(&root, args);
            assert_eq!(failed, Vec::<String>::new(), "{build} {args:?}");
            assert_eq!(code, Some(1), "{build} {args:?}");
            assert!(named(&found, "COMPILE").is_empty(), "{found:?}");
            assert_eq!(
                named(&found, NAME),
                ["orders/src/main/protobuf/Order.proto:5"],
                "{found:?}"
            );
        }
    }
}

#[test]
fn files_that_import_each_other_under_other_names_are_checked_apart() {
    let (_dir, root) = project(&[
        (
            "one/a.proto",
            "syntax = \"proto3\";\npackage one;\nimport \"b.proto\";\nmessage A { two.B Bad = 1; }\n",
        ),
        (
            "two/b.proto",
            "syntax = \"proto3\";\npackage two;\nimport \"c.proto\";\nmessage B { three.C Bad = 1; }\n",
        ),
        (
            "three/c.proto",
            "syntax = \"proto3\";\npackage three;\nmessage C { int32 Bad = 1; }\n",
        ),
    ]);
    let (_, found, failed) = lint(&root, &["."]);
    assert_eq!(failed, Vec::<String>::new());
    assert!(named(&found, "COMPILE").is_empty(), "{found:?}");
    assert_eq!(
        named(&found, NAME),
        ["one/a.proto:4", "three/c.proto:3", "two/b.proto:4"],
        "{found:?}"
    );
}

#[test]
fn the_folder_that_holds_the_most_imports_is_the_import_root() {
    let old = "syntax = \"proto3\";\npackage lib;\nmessage Other { int32 y = 1; }\n";
    let new = "syntax = \"proto3\";\npackage lib;\nmessage Base { int32 x = 1; }\n";
    let extra = "syntax = \"proto3\";\npackage lib;\nmessage Extra { int32 x = 1; }\n";
    let user = "syntax = \"proto3\";\npackage t;\nimport \"lib/base.proto\";\nimport \"lib/extra.proto\";\nmessage User { lib.Base Bad = 1; lib.Extra extra = 2; }\n";
    let (_dir, root) = project(&[
        ("pom.xml", "<project/>"),
        ("archive/lib/base.proto", old),
        ("src/lib/base.proto", new),
        ("src/lib/extra.proto", extra),
        ("java/src/test/proto/t/user.proto", user),
    ]);
    let (_, found, failed) = lint(&root, &["java"]);
    assert_eq!(failed, Vec::<String>::new());
    assert_eq!(
        named(&found, NAME),
        ["java/src/test/proto/t/user.proto:5"],
        "{found:?}"
    );
}

#[test]
fn an_import_that_is_nowhere_or_in_several_places_is_named() {
    let user = "syntax = \"proto3\";\npackage t;\n\nimport \"lib/base.proto\";\nmessage User { lib.Base base = 1; }\n";
    let base = |name: &str| {
        format!("syntax = \"proto3\";\npackage lib;\nmessage Base {{ int32 {name} = 1; }}\n")
    };
    let (_dir, root) = project(&[
        ("pom.xml", "<project/>"),
        ("java/src/main/proto/t/user.proto", user),
    ]);
    let (code, found, failed) = lint(&root, &["java"]);
    assert_eq!(code, Some(0));
    assert!(found.is_empty(), "{found:?}");
    assert_eq!(
        failed,
        [
            "buf could not lint java/src/main/proto/t/user.proto: line 4 imports lib/base.proto, which is not in the project"
        ]
    );
    for (folder, name) in [("one", "x"), ("two", "y")] {
        let path = root.join(folder).join("lib/base.proto");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, base(name)).unwrap();
    }
    let (_, _, failed) = lint(&root, &["java"]);
    assert_eq!(
        failed,
        [
            "buf could not lint java/src/main/proto/t/user.proto: line 4 imports lib/base.proto, which could be any of one/lib/base.proto, two/lib/base.proto; a buf.yaml says which"
        ]
    );
    std::fs::write(root.join("two/lib/base.proto"), base("x")).unwrap();
    let (_, _, failed) = lint(&root, &["java"]);
    assert_eq!(failed, Vec::<String>::new());
}

#[test]
fn a_message_set_leaves_only_the_files_that_need_it_unchecked() {
    let (_dir, root) = project(&[
        (
            "old/set.proto",
            "syntax = \"proto2\";\npackage old;\nmessage Set {\n  option message_set_wire_format = true;\n  extensions 4 to max;\n}\n",
        ),
        (
            "old/uses.proto",
            "syntax = \"proto2\";\npackage old;\nimport \"old/set.proto\";\nmessage Uses { optional Set set = 1; }\n",
        ),
        (
            "new/fine.proto",
            "syntax = \"proto3\";\npackage new;\n//   option message_set_wire_format = true;\nmessage Fine { int32 Bad = 1; }\n",
        ),
    ]);
    for broken in [false, true] {
        if broken {
            std::fs::write(root.join("new/broken.proto"), "message {\n").unwrap();
        }
        let (_, found, failed) = lint(&root, &["."]);
        assert_eq!(named(&found, NAME), ["new/fine.proto:4"], "{found:?}");
        assert_eq!(!named(&found, "COMPILE").is_empty(), broken, "{found:?}");
        assert_eq!(
            failed,
            [
                "buf could not lint old/set.proto: it uses message_set_wire_format, which buf cannot read",
                "buf could not lint old/uses.proto: it needs old/set.proto, which uses message_set_wire_format, which buf cannot read",
            ]
        );
    }
}

#[test]
fn a_file_without_imports_belongs_to_the_folder_others_import_it_from() {
    let plain = |name: &str| format!("syntax = \"proto3\";\npackage shop;\nmessage {name} {{}}\n");
    let (_dir, root) = project(&[
        ("src/shop/api/item.proto", &plain("Item")),
        ("src/shop/api/alone.proto", &plain("Alone")),
        (
            "src/shop/cart.proto",
            "syntax = \"proto3\";\npackage shop;\nimport \"shop/api/item.proto\";\nmessage Cart { Item item = 1; }\n",
        ),
    ]);
    for args in [&["."][..], &["src/shop/api/alone.proto"]] {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--output-format", "concise"])
            .args(args)
            .current_dir(&root)
            .env("RASP_NO_CACHE", "1")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout);
        let line = text
            .lines()
            .find(|line| line.contains("alone.proto") && line.contains("PACKAGE_DIRECTORY_MATCH"))
            .unwrap_or_else(|| panic!("{text}"));
        assert!(line.contains(r#""shop/api""#), "{line}");
    }
}

#[test]
fn copies_of_a_file_do_not_break_each_other() {
    let shop = |name: &str| {
        format!(
            "syntax = \"proto3\";\npackage shop;\nenum Kind {{ KIND_UNSPECIFIED = 0; }}\nmessage Cart {{ Kind {name} = 1; }}\n"
        )
    };
    let user = "syntax = \"proto3\";\npackage app;\nimport \"shop.proto\";\nmessage App { shop.Cart Bad = 1; }\n";
    let (_dir, root) = project(&[
        ("one/shop.proto", &shop("kind")),
        ("two/shop.proto", &shop("Kind2")),
        ("three/shop.proto", &shop("Kind3")),
        ("three/app.proto", user),
        ("broken.proto", "message {\n"),
    ]);
    let (code, found, failed) = lint(&root, &["."]);
    assert_eq!(failed, Vec::<String>::new());
    assert_eq!(code, Some(1));
    assert_eq!(
        named(&found, "COMPILE"),
        ["broken.proto:1", "broken.proto:1"],
        "{found:?}"
    );
    assert_eq!(
        named(&found, NAME),
        [
            "three/app.proto:4",
            "three/shop.proto:4",
            "two/shop.proto:4"
        ],
        "{found:?}"
    );
}

#[test]
fn borrowed_files_with_unusual_bytes_are_linted_and_keep_them() {
    let shared = "\u{feff}syntax = \"proto3\";\r\npackage base;\r\n// größe 日本\r\nmessage Shared { int64 size = 1; }";
    let user = "\u{feff}syntax = \"proto3\";\r\npackage app;\r\nimport \"base/größe.proto\";\r\n// 日本\r\nmessage App { base.Shared Bad = 1; }";
    let (_dir, root) = project(&[
        ("a module/src/base/größe.proto", shared),
        ("a module/src/base/leaf.proto", MONEY),
        ("other/src/app/user.proto", user),
    ]);
    let (_, found, failed) = lint(&root, &["."]);
    assert_eq!(failed, Vec::<String>::new());
    assert!(named(&found, "COMPILE").is_empty(), "{found:?}");
    assert_eq!(
        named(&found, NAME),
        ["other/src/app/user.proto:5"],
        "{found:?}"
    );
    for (name, text) in [
        ("a module/src/base/größe.proto", shared),
        ("other/src/app/user.proto", user),
    ] {
        assert_eq!(std::fs::read_to_string(root.join(name)).unwrap(), text);
    }
}
