use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "support/work.rs"]
mod work;

const MOST_SECONDS: u64 = 60;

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
    let output = work::output(
        MOST_SECONDS,
        Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--output-format", "json"])
            .args(args)
            .env("RASP_NO_CACHE", "1")
            .env_remove("GITHUB_ACTIONS")
            .current_dir(root),
    );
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

fn skipped(root: &Path, args: &[&str]) -> Vec<String> {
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
    let mut skipped: Vec<String> = report["skipped"]
        .as_array()
        .unwrap()
        .iter()
        .map(|skipped| {
            format!(
                "{}: {}",
                skipped["path"].as_str().unwrap(),
                skipped["reason"].as_str().unwrap()
            )
        })
        .collect();
    skipped.sort();
    skipped
}

fn waiting(root: &Path, args: &[&str]) -> Vec<String> {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json"])
        .args(args)
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .current_dir(root)
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stderr)
        .lines()
        .filter_map(|line| line.strip_suffix(" and will be checked when its errors are fixed"))
        .map(|line| line.trim_start_matches("warning: ").to_owned())
        .collect()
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
    assert_eq!(code, Some(1));
    assert_eq!(
        found,
        ["java/src/main/proto/t/user.proto:2 buf/PACKAGE_VERSION_SUFFIX"]
    );
    assert_eq!(failed, Vec::<String>::new());
    let left = skipped(&root, &["java"]);
    let [left] = &left[..] else {
        panic!("{left:?}")
    };
    assert!(
        left.starts_with("java/src/main/proto/t/user.proto: ")
            && left.contains("line 4 imports lib/base.proto, which is not in the project"),
        "{left}"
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
fn every_build_that_can_add_an_import_makes_its_files_wait() {
    let user = part(
        "t",
        &["lib/base.proto"],
        "message User { lib.Base base = 1; }",
    );
    let file = "java/src/main/proto/t/user.proto";
    for build in [
        "pom.xml",
        "build.gradle",
        "build.gradle.kts",
        "build.sbt",
        "MODULE.bazel",
        "WORKSPACE",
        "WORKSPACE.bazel",
    ] {
        let (_dir, root) = project(&[(build, ""), (file, &user)]);
        let (code, found, failed) = lint(&root, &["java"]);
        let certain = vec![format!("{file}:2 buf/PACKAGE_VERSION_SUFFIX")];
        assert_eq!((code, found, failed), (Some(1), certain, vec![]), "{build}");
        let left = skipped(&root, &["java"]);
        assert!(
            matches!(&left[..], [left] if left.contains("line 3 imports lib/base.proto, which is not in the project")),
            "{build}: {left:?}"
        );
    }
    let (_dir, root) = project(&[("BUILD.txt", ""), (file, &user)]);
    let (code, found, _) = lint(&root, &["."]);
    assert_eq!(code, Some(1));
    assert_eq!(
        named(&found, "COMPILE"),
        [format!("{file}:3"), format!("{file}:4")],
        "{found:?}"
    );
}

#[test]
fn a_build_file_counts_for_the_files_below_it() {
    let far = part("y", &["far/away.proto"], "message Y { far.Away a = 1; }");
    let near = part("x", &["a/y.proto"], "message X { y.Y y = 1; }");
    let (_dir, root) = project(&[("a/pom.xml", ""), ("a/y.proto", &far), ("b/x.proto", &near)]);
    let (code, found, failed) = lint(&root, &["."]);
    let certain = [
        "a/y.proto:2 buf/PACKAGE_DIRECTORY_MATCH",
        "a/y.proto:2 buf/PACKAGE_VERSION_SUFFIX",
        "b/x.proto:2 buf/PACKAGE_DIRECTORY_MATCH",
        "b/x.proto:2 buf/PACKAGE_VERSION_SUFFIX",
    ];
    assert_eq!(found, certain);
    assert_eq!((code, failed), (Some(1), vec![]));
    let left = skipped(&root, &["."]);
    let [first, second] = &left[..] else {
        panic!("{left:?}")
    };
    assert!(
        first.starts_with("a/y.proto: waiting for ")
            && first.contains("line 3 imports far/away.proto, which is not in the project"),
        "{first}"
    );
    assert!(
        second.starts_with("b/x.proto: waiting for ")
            && second.contains("it needs a/y.proto, where line 3 imports far/away.proto"),
        "{second}"
    );
}

#[test]
fn an_import_of_a_file_that_git_ignores_is_found_in_another_source_root() {
    let user = part("a.v1", &["gen/v1/h.proto"], "message A { gen.v1.H h = 1; }");
    let made = part("gen.v1", &["xx/v1/x.proto"], "message H { xx.v1.X x = 1; }");
    let (_dir, root) = project(&[
        (".gitignore", "gen/\n"),
        ("proto/a/v1/a.proto", &user),
        ("proto/gen/v1/h.proto", &made),
    ]);
    let (code, _, failed) = lint(&root, &["."]);
    assert_eq!(code, Some(2), "{failed:?}");
    assert!(
        matches!(&failed[..], [failed] if failed.contains("proto/a/v1/a.proto") && failed.contains("imported file does not exist")),
        "{failed:?}"
    );
    std::fs::create_dir_all(root.join("other/xx/v1")).unwrap();
    std::fs::write(
        root.join("other/xx/v1/x.proto"),
        proto("xx.v1", "message X {}"),
    )
    .unwrap();
    for target in [".", "proto/a/v1/a.proto"] {
        let (code, found, failed) = lint(&root, &[target]);
        assert_eq!((code, found, failed), (Some(0), vec![], vec![]), "{target}");
        assert_eq!(skipped(&root, &[target]), Vec::<String>::new());
    }
}

#[test]
fn a_message_set_and_the_files_that_need_it_are_checked() {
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
        assert_eq!(failed, Vec::<String>::new());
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
        assert!(line.replace('\\', "/").contains(r#""shop/api""#), "{line}");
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

#[test]
fn an_import_that_leaves_its_root_writes_nothing_outside() {
    let away = tempfile::tempdir().unwrap();
    let away = away.path().canonicalize().unwrap();
    let outside = away.join("types.proto");
    std::fs::write(&outside, "mine").unwrap();
    let absolute = outside.to_string_lossy().replace('\\', "/");
    let temp = away.join("temp");
    std::fs::create_dir_all(&temp).unwrap();
    let user = |import: &str| {
        format!(
            "syntax = \"proto3\";\npackage app;\nimport \"{import}\";\nimport \"base/money.proto\";\nmessage App {{ deep.Money m = 1; }}\n"
        )
    };
    let (_dir, root) = project(&[
        ("one/src/base/money.proto", MONEY),
        ("one/src/base/other.proto", MONEY),
        ("two/deep/up.proto", &user("../types.proto")),
        ("two/types.proto", "syntax = \"proto3\";\npackage theirs;\n"),
        ("two/deep/absolute.proto", &user(&absolute)),
    ]);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--no-cache", "."])
        .current_dir(&root)
        .env("TMPDIR", &temp)
        .env("TMP", &temp)
        .env("TEMP", &temp)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    assert!(output.status.code().is_some());
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "mine");
    assert_eq!(std::fs::read_dir(&temp).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn an_import_that_leaves_its_root_is_not_opened() {
    use std::os::unix::fs::PermissionsExt as _;

    let away = tempfile::tempdir().unwrap();
    let outside = away.path().canonicalize().unwrap().join("types.proto");
    std::fs::write(&outside, "mine").unwrap();
    std::fs::set_permissions(&outside, std::fs::Permissions::from_mode(0o000)).unwrap();
    let text = format!("syntax = \"proto3\";\nimport \"{}\";\n", outside.display());
    let (_dir, root) = project(&[("a.proto", &text)]);
    let (code, found, failed) = lint(&root, &["."]);
    assert_eq!(failed, Vec::<String>::new());
    assert_eq!(code, Some(1));
    assert_eq!(named(&found, "COMPILE").len(), 1, "{found:?}");
}

#[test]
fn a_name_declared_twice_in_one_folder_stays_an_error() {
    let twice = "syntax = \"proto3\";\npackage shop.v1;\nmessage Cart { int64 size = 1; }\n";
    let (_dir, root) = project(&[
        ("shop/v1/a.proto", twice),
        ("shop/v1/b.proto", twice),
        ("copy/shop/v1/a.proto", twice),
    ]);
    let (code, found, failed) = lint(&root, &["."]);
    assert_eq!(failed, Vec::<String>::new());
    assert_eq!(code, Some(1));
    assert_eq!(named(&found, "COMPILE").len(), 1, "{found:?}");
    assert!(
        named(&found, "COMPILE")[0].starts_with("shop/v1/"),
        "{found:?}"
    );
}

#[test]
fn the_package_of_a_file_says_more_about_its_root_than_imports_of_its_name() {
    let (_dir, root) = project(&[
        (
            "a/main.proto",
            "syntax = \"proto3\";\npackage a;\nimport \"types.proto\";\nmessage M { T t = 1; }\n",
        ),
        (
            "a/types.proto",
            "syntax = \"proto3\";\npackage a;\nmessage T { int64 size = 1; }\n",
        ),
        (
            "b/acme/v1/types.proto",
            "syntax = \"proto3\";\npackage acme.v1;\nmessage T { int64 size = 1; }\n",
        ),
    ]);
    let (_, found, failed) = lint(&root, &["."]);
    assert_eq!(failed, Vec::<String>::new());
    let folders = named(&found, "PACKAGE_DIRECTORY_MATCH");
    assert!(
        !folders.iter().any(|item| item.starts_with("b/")),
        "{found:?}"
    );
}

#[test]
fn a_file_of_another_project_with_the_imported_name_is_not_an_error() {
    let (_dir, root) = project(&[
        ("pom.xml", "<project/>\n"),
        (
            "svc/src/main/proto/main.proto",
            "syntax = \"proto3\";\npackage svc;\nimport \"common.proto\";\nmessage M { dep.Money money = 1; }\n",
        ),
        (
            "other/src/test/resources/common.proto",
            "syntax = \"proto3\";\npackage unrelated;\nmessage Thing { int64 size = 1; }\n",
        ),
    ]);
    let (_, found, failed) = lint(&root, &["."]);
    assert!(named(&found, "COMPILE").is_empty(), "{found:?}");
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert!(
        failed[0].contains("svc/src/main/proto/main.proto: with the imports found in the project, line 4 has an error"),
        "{failed:?}"
    );
}

#[test]
fn the_import_that_is_missing_is_the_one_that_is_named() {
    let (_dir, root) = project(&[
        ("pom.xml", "<project/>\n"),
        (
            "lib/src/main/proto/lib/x.proto",
            "syntax = \"proto3\";\npackage lib;\nimport \"far/away.proto\";\nmessage X { far.Away a = 1; }\n",
        ),
        (
            "svc/src/main/proto/one.proto",
            "syntax = \"proto3\";\npackage svc;\n/*\nimport \"old/gone.proto\";\n*/\nimport \"base/money.proto\";\nimport \"gone/y.proto\";\nmessage One { deep.Money m = 1; }\n",
        ),
        (
            "svc/src/main/proto/two.proto",
            "syntax = \"proto3\";\npackage svc;\nimport \"lib/x.proto\";\nmessage Two { lib.X x = 1; }\n",
        ),
        ("money/src/main/proto/base/money.proto", MONEY),
    ]);
    let left = skipped(&root, &["."]);
    for (path, expected) in [
        (
            "svc/src/main/proto/one.proto: ",
            "line 7 imports gone/y.proto, which is not in the project",
        ),
        (
            "svc/src/main/proto/two.proto: ",
            "it needs lib/src/main/proto/lib/x.proto, where line 3 imports far/away.proto, which is not in the project",
        ),
    ] {
        assert!(
            left.iter()
                .any(|left| left.starts_with(path) && left.contains(expected)),
            "{left:?}"
        );
    }
}

#[test]
fn copies_and_one_broken_file_hide_nothing() {
    let shop = "syntax = \"proto3\";\npackage shop;\nmessage Cart { int64 size = 1; }\n";
    let user = |at: usize, kind: &str| {
        format!(
            "syntax = \"proto3\";\npackage app;\nimport \"base/money.proto\";\nmessage App{at} {{ deep.{kind} m = 1; }}\n"
        )
    };
    let mut files = vec![("lib/src/base/money.proto".to_owned(), MONEY.to_owned())];
    for at in 0..10 {
        files.push((format!("copy{at}/shop.proto"), shop.to_owned()));
        files.push((
            format!("copy{at}/more.proto"),
            "syntax = \"proto3\";\npackage shop;\nmessage More { int64 size = 1; }\n".to_owned(),
        ));
    }
    for at in 0..40 {
        let kind = if at == 20 { "Gold" } else { "Money" };
        files.push((format!("app/src/app/a{at}.proto"), user(at, kind)));
    }
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    let (_dir, root) = project(&files);
    let (_, found, failed) = lint(&root, &["."]);
    assert_eq!(failed, Vec::<String>::new());
    assert_eq!(
        named(&found, "COMPILE"),
        ["app/src/app/a20.proto:4"],
        "{found:?}"
    );
}

#[test]
fn a_file_that_imports_two_copies_is_the_one_that_is_named() {
    let copy = "syntax = \"proto3\";\npackage m;\nmessage M { string BadName = 1; }\n";
    let mut files = vec![
        ("a/m.proto".to_owned(), copy.to_owned()),
        ("b/m.proto".to_owned(), copy.to_owned()),
        (
            "c/c.proto".to_owned(),
            "syntax = \"proto3\";\npackage c;\nimport \"a/m.proto\";\nmessage C { m.M BadC = 1; }\n"
                .to_owned(),
        ),
    ];
    for at in 0..8 {
        files.push((
            format!("0/x{at}.proto"),
            format!(
                "syntax = \"proto3\";\npackage x;\nimport \"b/m.proto\";\nimport \"a/m.proto\";\nmessage X{at} {{ m.M m = 1; }}\n"
            ),
        ));
    }
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    let (_dir, root) = project(&files);
    let (_, found, failed) = lint(&root, &["."]);
    assert_eq!(named(&found, "COMPILE"), Vec::<&str>::new(), "{found:?}");
    assert_eq!(
        named(&found, NAME),
        ["a/m.proto:3", "b/m.proto:3", "c/c.proto:4"]
    );
    assert_eq!(failed.len(), 8, "{failed:?}");
    for (at, reason) in failed.iter().enumerate() {
        assert!(reason.contains(&format!("0/x{at}.proto")), "{reason}");
        assert!(reason.contains("declare the same names"), "{reason}");
    }
}

#[test]
fn rules_that_compare_files_see_the_neighbours_of_a_borrowing_file() {
    let (_dir, root) = project(&[
        (
            "inc/dep/d.proto",
            "syntax = \"proto3\";\npackage dep;\nmessage D {}\n",
        ),
        (
            "k/v1/a.proto",
            "syntax = \"proto3\";\npackage k.v1;\noption go_package = \"one\";\nimport \"dep/d.proto\";\nmessage A { dep.D d = 1; }\n",
        ),
        (
            "k/v1/b.proto",
            "syntax = \"proto3\";\npackage k.v1;\noption go_package = \"two\";\nmessage B {}\n",
        ),
    ]);
    let (_, found, failed) = lint(&root, &["."]);
    assert_eq!(failed, Vec::<String>::new());
    assert_eq!(
        named(&found, "PACKAGE_SAME_GO_PACKAGE"),
        ["k/v1/a.proto:3", "k/v1/b.proto:3"],
        "{found:?}"
    );
}

#[test]
fn a_broken_file_of_the_same_name_does_not_hide_the_files_that_import_another() {
    for config in ["buf.yaml", "readme.txt"] {
        let (_dir, root) = project(&[
            (config, "version: v1\n"),
            (
                "common.proto",
                "syntax = \"proto3\";\npackage common;\nmessage Common { string s = 1; }\n",
            ),
            (
                "a/common.proto",
                "syntax = \"proto3\";\npackage other;\nmessage Broken { string s = ; }\n",
            ),
            (
                "a/x.proto",
                "syntax = \"proto3\";\npackage a;\nimport \"common.proto\";\nmessage X { common.Common BadX = 1; }\n",
            ),
        ]);
        let (_, found, failed) = lint(&root, &["."]);
        assert_eq!(failed, Vec::<String>::new(), "{config}");
        assert_eq!(named(&found, NAME), ["a/x.proto:4"], "{config} {found:?}");
    }
}

#[test]
fn a_name_or_number_used_twice_is_an_error_where_it_stands() {
    let twice = [
        ("proto3", "message M { string a = 1; string b = 1; }"),
        ("proto3", "message M {}\nmessage M {}"),
        ("proto3", "enum A { X = 0; }\nenum B { X = 0; }"),
        ("proto3", "message M { string a = 1; string a = 2; }"),
        (
            "proto2",
            "message M { optional string a = 1; optional string b = 1; }",
        ),
        ("proto3", "enum A { X = 0; Y = 1; Z = 1; }"),
        ("proto3", "message M { message N {} message N {} }"),
        (
            "proto3",
            "message M {}\nservice S { rpc R(M) returns (M); rpc R(M) returns (M); }",
        ),
    ];
    for (syntax, text) in twice {
        let text = format!("syntax = \"{syntax}\";\npackage x.v1;\n{text}\n");
        let (_dir, root) = project(&[
            ("x/v1/one.proto", &text),
            (
                "x/v1/two.proto",
                "syntax = \"proto3\";\npackage x.v1;\nimport \"x/v1/one.proto\";\nmessage Two {}\n",
            ),
        ]);
        for (args, unchecked) in [
            (".", &["1 file needs x/v1/one.proto"][..]),
            ("x/v1/one.proto", &[]),
        ] {
            let (code, found, failed) = lint(&root, &[args]);
            let errors = named(&found, "COMPILE");
            let least = usize::from(text.contains("string a = 2")) + 1;
            assert!(errors.len() >= least, "{text} {found:?}");
            assert!(
                errors
                    .iter()
                    .all(|error| error.starts_with("x/v1/one.proto:"))
            );
            assert_eq!(failed, Vec::<String>::new(), "{text}");
            assert_eq!(waiting(&root, &[args]), unchecked, "{text}");
            assert_eq!(code, Some(1), "{text}");
        }
    }
}

#[test]
fn an_extension_declared_by_two_files_of_one_folder_stays_an_error() {
    let extend = |number: u32| {
        format!(
            "syntax = \"proto3\";\npackage a.v1;\nimport \"google/protobuf/descriptor.proto\";\nextend google.protobuf.MessageOptions {{ string same = {number}; }}\n"
        )
    };
    let (_dir, root) = project(&[
        ("a/v1/one.proto", &extend(50001)),
        ("a/v1/two.proto", &extend(50002)),
    ]);
    let (code, found, failed) = lint(&root, &["."]);
    assert_eq!(named(&found, "COMPILE").len(), 1, "{found:?}");
    assert_eq!(failed, Vec::<String>::new());
    assert_eq!(code, Some(1));
}

#[test]
fn an_option_of_two_packages_with_one_number_is_no_clash() {
    let base = |package: &str| {
        format!(
            "syntax = \"proto2\";\npackage {package};\nmessage Foo {{ extensions 100 to max; }}\nextend Foo {{ optional string more = 100; }}\n"
        )
    };
    let copy = "syntax = \"proto3\";\npackage m;\nmessage M {}\n";
    let main = |at: u8, imports: &str| {
        format!(
            "syntax = \"proto3\";\npackage main;\nimport \"a/x.proto\";\nimport \"b/x.proto\";\n{imports}message Main{at} {{ string BadName = 1; }}\n"
        )
    };
    let (_dir, root) = project(&[
        ("a/x.proto", &base("a")),
        ("b/x.proto", &base("b")),
        ("c/z.proto", copy),
        ("d/z.proto", copy),
        (
            "main1.proto",
            &main(1, "import \"c/z.proto\";\nimport \"d/z.proto\";\n"),
        ),
        ("main2.proto", &main(2, "")),
    ]);
    let (_, found, failed) = lint(&root, &["."]);
    assert_eq!(named(&found, NAME), ["main2.proto:5"], "{found:?}");
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert!(failed[0].contains("main1.proto"), "{failed:?}");
}

#[test]
fn a_package_and_a_message_of_one_folder_with_one_name_are_checked() {
    let (_dir, root) = project(&[
        (
            "x/one.proto",
            "syntax = \"proto3\";\npackage a.b;\nmessage M { string BadName = 1; }\n",
        ),
        (
            "x/two.proto",
            "syntax = \"proto3\";\npackage a;\nmessage b {}\n",
        ),
    ]);
    let (_, found, failed) = lint(&root, &["."]);
    assert_eq!(named(&found, NAME), ["x/one.proto:3"], "{found:?}");
    assert_eq!(failed, Vec::<String>::new());
}

fn proto(package: &str, rest: &str) -> String {
    format!("syntax = \"proto3\";\npackage {package};\n{rest}\n")
}

#[test]
fn an_error_of_a_file_stays_when_it_imports_a_broken_file() {
    let bad = proto("p.v1", "message Bad { reserved 5; int32 a = 5; }");
    let user = proto(
        "p.v1",
        "import \"p/v1/bad.proto\";\nmessage Good { Bad bad = 1; int32 one = 2; int32 two = 2; }",
    );
    let (_dir, root) = project(&[("p/v1/bad.proto", &bad), ("p/v1/user.proto", &user)]);
    for args in [".", "p/v1/user.proto"] {
        let (code, found, _) = lint(&root, &[args]);
        let errors = named(&found, "COMPILE");
        assert!(errors.contains(&"p/v1/user.proto:4"), "{args} {found:?}");
        assert_eq!(code, Some(1), "{args}");
    }
}

#[test]
fn a_name_that_two_files_of_one_folder_declare_is_an_error_for_one_file_too() {
    let twice = proto("p.v1", "message D {}");
    let (_dir, root) = project(&[("p/v1/one.proto", &twice), ("p/v1/two.proto", &twice)]);
    let (code, found, _) = lint(&root, &["p/v1/one.proto"]);
    assert_eq!(named(&found, "COMPILE"), ["p/v1/one.proto:3"]);
    assert_eq!(code, Some(1));

    let bad = proto("p.v1", "message Bad { reserved 5; int32 a = 5; }");
    let uses = proto(
        "p.v1",
        "import \"p/v1/bad.proto\";\nmessage D { Bad e = 1; }",
    );
    let (_dir, root) = project(&[
        ("p/v1/a.proto", &twice),
        ("p/v1/bad.proto", &bad),
        ("p/v1/z.proto", &uses),
    ]);
    let (_, found, _) = lint(&root, &["."]);
    let errors = named(&found, "COMPILE");
    assert!(errors.contains(&"p/v1/bad.proto:3"), "{found:?}");
    assert!(
        errors.contains(&"p/v1/a.proto:3") || errors.contains(&"p/v1/z.proto:4"),
        "{found:?}"
    );
}

#[test]
fn copies_do_not_keep_an_import_from_another_source_root_from_being_found() {
    let (_dir, root) = project(&[
        (
            "a/one.proto",
            &proto(
                "p.v1",
                "import \"p2/v1/z.proto\";\nmessage D { p2.v1.Z z = 1; }",
            ),
        ),
        ("b/one.proto", &proto("p.v1", "message D {}")),
        ("other/p2/v1/z.proto", &proto("p2.v1", "message Z {}")),
    ]);
    let (_, found, failed) = lint(&root, &["."]);
    assert_eq!(named(&found, "COMPILE"), Vec::<&str>::new(), "{found:?}");
    assert_eq!(failed, Vec::<String>::new());
}

#[test]
fn a_copy_in_a_folder_that_git_ignores_is_no_error() {
    let text = proto("p.v1", "message D { string BadName = 1; }");
    let (_dir, root) = project(&[
        (".gitignore", "build/\n"),
        ("build/include/p/v1/one.proto", &text),
        ("src/p/v1/one.proto", &text),
    ]);
    let (_, found, failed) = lint(&root, &["."]);
    assert_eq!(named(&found, "COMPILE"), Vec::<&str>::new(), "{found:?}");
    assert_eq!(named(&found, NAME), ["src/p/v1/one.proto:3"]);
    assert_eq!(failed, Vec::<String>::new());
}

#[test]
fn a_file_with_a_comma_in_its_name_is_linted() {
    let text = proto("p.v1", "message D { string BadName = 1; }");
    let bad = proto("p.v1", "message B { int32 a = 1; int32 b = 1; }");
    let (_dir, root) = project(&[("p/v1/x,y.proto", &text), ("p/v1/bad, too.proto", &bad)]);
    let (_, found, failed) = lint(&root, &["."]);
    assert_eq!(named(&found, NAME), ["p/v1/x,y.proto:3"], "{found:?}");
    assert_eq!(named(&found, "COMPILE"), ["p/v1/bad, too.proto:3"]);
    assert_eq!(failed, Vec::<String>::new());
}

#[test]
fn a_name_that_an_imported_file_declares_too_is_an_error() {
    let base = proto("p.v1", "message D { reserved 5; int32 a = 5; }");
    let (_dir, root) = project(&[
        ("a/f0.proto", &proto("p.v1", "message D {}")),
        (
            "b/f1.proto",
            &proto("p.v1", "import \"a/f0.proto\";\nmessage D {}"),
        ),
        ("c/base.proto", &base),
    ]);
    let (code, found, _) = lint(&root, &["."]);
    let errors = named(&found, "COMPILE");
    assert!(
        errors.contains(&"a/f0.proto:3") || errors.contains(&"b/f1.proto:4"),
        "{found:?}"
    );
    assert!(errors.contains(&"c/base.proto:3"), "{found:?}");
    assert_eq!(code, Some(1));
}

const ZED: &str = "syntax = \"proto3\";\npackage z;\nmessage Z { string ok = 1; }\n";

fn borrowing(package: &str, rest: &str) -> String {
    proto(package, &format!("import \"zed/z.proto\";\n{rest}"))
}

#[test]
fn a_package_that_is_a_message_too_is_checked_when_the_files_borrow_an_import() {
    let (_dir, root) = project(&[
        ("d/src/zed/z.proto", ZED),
        ("p/f.proto", &borrowing("x", "message y { z.Z z = 1; }")),
        ("p/g.proto", &borrowing("x.y", "message K { z.Z z = 1; }")),
    ]);
    let (_, found, failed) = lint(&root, &["."]);
    assert_eq!(failed, Vec::<String>::new());
    assert_eq!(named(&found, "COMPILE"), Vec::<&str>::new());
}

#[test]
fn borrowing_files_of_a_folder_stay_together_when_there_are_copies() {
    let message = |name: &str| format!("message {name} {{ z.Z z = 1; }}");
    let (first, second) = (message("M0"), message("M1"));
    let (_dir, root) = project(&[
        ("d/src/zed/z.proto", ZED),
        ("a/f0.proto", &borrowing("x", &first)),
        ("a/f1.proto", &borrowing("x", &second)),
        ("a/f2.proto", &borrowing("x", &message("M2"))),
        ("a/f3.proto", &borrowing("y", &message("M3"))),
        ("b/f0.proto", &borrowing("x", &first)),
        ("b/f1.proto", &borrowing("x", &second)),
        ("c/u.proto", &borrowing("c", &message("U"))),
        ("c/v.proto", &proto("other", "message V {}")),
    ]);
    let (code, found, failed) = lint(&root, &["."]);
    assert_eq!(failed, Vec::<String>::new());
    assert!(named(&found, "COMPILE").is_empty(), "{found:?}");
    assert_eq!(
        named(&found, "DIRECTORY_SAME_PACKAGE"),
        [
            "a/f0.proto:2",
            "a/f1.proto:2",
            "a/f2.proto:2",
            "a/f3.proto:2",
            "c/u.proto:2",
            "c/v.proto:2"
        ],
        "{found:?}"
    );
    assert_eq!(code, Some(1));
}

#[test]
fn a_missing_import_does_not_hide_an_import_that_is_found() {
    let user = borrowing(
        "c",
        "import \"no/where.proto\";\nmessage U {\n  z.Z z = 1;\n  no.N n = 2;\n}",
    );
    let (_dir, root) = project(&[("d/src/zed/z.proto", ZED), ("c/u.proto", &user)]);
    let (code, found, failed) = lint(&root, &["."]);
    assert_eq!(failed, Vec::<String>::new());
    assert_eq!(
        named(&found, "COMPILE"),
        ["c/u.proto:4", "c/u.proto:7"],
        "{found:?}"
    );
    assert_eq!(code, Some(1));
}

#[test]
fn an_import_with_several_candidates_is_named_without_a_build_file() {
    let (_dir, root) = project(&[
        ("d/src/zed/z.proto", ZED),
        (
            "e/src/zed/z.proto",
            &proto("z", "message Z { int32 no = 1; }"),
        ),
        ("c/u.proto", &borrowing("c", "message U { z.Z z = 1; }")),
    ]);
    let (_, found, failed) = lint(&root, &["."]);
    assert!(named(&found, "COMPILE").is_empty(), "{found:?}");
    assert_eq!(
        failed,
        [
            "buf could not lint c/u.proto: line 3 imports zed/z.proto, which could be any of d/src/zed/z.proto, e/src/zed/z.proto; a buf.yaml says which"
        ]
    );
}

#[test]
fn a_message_set_that_is_ignored_by_git_or_follows_a_comment_is_read() {
    let set = "syntax = \"proto2\";\npackage s;\nmessage S { /* x */ option message_set_wire_format = true; extensions 4 to max; }\n";
    let (_dir, root) = project(&[
        (".gitignore", "gen/\n"),
        ("gen/s.proto", set),
        ("a/s.proto", &set.replace("package s", "package t")),
        (
            "a/u.proto",
            &proto("a", "import \"gen/s.proto\";\nmessage U { s.S s = 1; }"),
        ),
        (
            "a/ok.proto",
            &proto("a", "message O { string BadName = 1; }"),
        ),
    ]);
    let (_, found, failed) = lint(&root, &["."]);
    assert_eq!(named(&found, "COMPILE"), Vec::<&str>::new());
    assert_eq!(named(&found, NAME), ["a/ok.proto:3"], "{found:?}");
    assert_eq!(failed, Vec::<String>::new());
}

#[test]
fn one_borrowing_file_gets_the_findings_that_its_neighbours_cause() {
    let own = |package: &str, option: &str, rest: &str| {
        format!(
            "syntax = \"proto3\";\npackage {package};\noption go_package = \"{option}\";\n{rest}"
        )
    };
    let (_dir, root) = project(&[
        ("inc/dep/d.proto", &proto("dep", "message D {}\n")),
        (
            "k/v1/a.proto",
            &own(
                "k.v1",
                "one",
                "import \"dep/d.proto\";\nmessage A { dep.D d = 1; }\n",
            ),
        ),
        (
            "k/v1/b.proto",
            &own("k.v1", "two", "message B { string BadB = 1; }\n"),
        ),
        (".gitignore", "generated/\n"),
        (
            "generated/k/v1/c.proto",
            &own("k.v1", "three", "message C {}\n"),
        ),
    ]);
    let (code, found, failed) = lint(&root, &["k/v1/a.proto"]);
    assert_eq!(failed, Vec::<String>::new());
    assert_eq!(
        named(&found, "PACKAGE_SAME_GO_PACKAGE"),
        ["k/v1/a.proto:3"],
        "{found:?}"
    );
    assert!(
        found.iter().all(|found| found.starts_with("k/v1/a.proto:")),
        "{found:?}"
    );
    assert_eq!(code, Some(1));
}

#[test]
fn one_file_gets_the_findings_of_its_neighbours_when_another_file_is_broken() {
    let own = |option: &str, name: &str| {
        format!(
            "syntax = \"proto3\";\npackage k.v1;\noption go_package = \"{option}\";\nmessage {name} {{}}\n"
        )
    };
    for config in ["buf.yaml", "readme.txt"] {
        let (_dir, root) = project(&[
            (config, "version: v1\n"),
            ("k/v1/a.proto", &own("one", "A")),
            ("k/v1/b.proto", &own("two", "B")),
            ("other/v1/broken.proto", "syntax = \"proto3\";\nmessage {\n"),
        ]);
        let (_, found, failed) = lint(&root, &["k/v1/a.proto"]);
        assert_eq!(failed, Vec::<String>::new(), "{config}");
        assert_eq!(
            named(&found, "PACKAGE_SAME_GO_PACKAGE"),
            ["k/v1/a.proto:3"],
            "{config} {found:?}"
        );
    }
}

#[test]
fn two_source_folders_that_import_each_other_in_a_circle_are_named_with_the_error() {
    let (_dir, root) = project(&[
        (
            "a/v1/x.proto",
            &proto(
                "a.v1",
                "import \"b/v1/y.proto\";\nmessage X { b.v1.Y y = 1; }\n",
            ),
        ),
        (
            "src2/b/v1/y.proto",
            &proto(
                "b.v1",
                "import \"a/v1/x.proto\";\nmessage Y { a.v1.X x = 1; }\n",
            ),
        ),
    ]);
    let (_, found, failed) = lint(&root, &["."]);
    let text = format!("{found:?} {failed:?}");
    assert!(!named(&found, "COMPILE").is_empty(), "{text}");
    assert!(
        text.contains("a/v1/x.proto") && text.contains("src2/b/v1/y.proto"),
        "{text}"
    );
    for message in &failed {
        let file = message
            .strip_prefix("buf could not lint ")
            .and_then(|rest| rest.split(": ").next())
            .unwrap();
        assert!(!message.contains(&format!("it needs {file},")), "{text}");
    }
}

#[test]
fn many_files_beside_a_broken_one_are_linted_in_every_module() {
    let count = if cfg!(windows) { 300 } else { 700 };
    let modules = "version: v2\nmodules:\n  - path: one\n  - path: two\n  - path: broken\n";
    for (config, package) in [("version: v1\n", "one."), (modules, "")] {
        let mut files = vec![
            ("buf.yaml".to_owned(), config.to_owned()),
            (
                "broken/v1/broken.proto".to_owned(),
                "syntax = \"proto3\";\nmessage {\n".to_owned(),
            ),
        ];
        for at in 0..count {
            let module = if at % 2 == 0 { "one" } else { "two" };
            let package = package.replace("one", module);
            files.push((
                format!("{module}/a_folder_with_a_long_name{at}/v1/a_file_with_a_long_name.proto"),
                proto(
                    &format!("{package}a_folder_with_a_long_name{at}.v1"),
                    "message M { string badName = 1; }\n",
                ),
            ));
        }
        let files: Vec<(&str, &str)> = files
            .iter()
            .map(|(path, text)| (&**path, &**text))
            .collect();
        let (_dir, root) = project(&files);
        let (_, found, failed) = lint(&root, &["."]);
        assert_eq!(failed, Vec::<String>::new());
        assert_eq!(named(&found, NAME).len(), count, "{config}");
        assert!(
            named(&found, "PACKAGE_DIRECTORY_MATCH").is_empty(),
            "{config}"
        );
        let mut errors = named(&found, "COMPILE");
        errors.dedup();
        assert_eq!(errors, ["broken/v1/broken.proto:2"]);
    }
}

#[test]
fn one_file_of_a_module_is_compared_with_its_package_when_another_is_broken() {
    let (_dir, root) = project(&[
        ("buf.yaml", "version: v1\n"),
        ("one/a.proto", &proto("s.v1", "message A {}\n")),
        ("two/b.proto", &proto("s.v1", "message B {}\n")),
        ("broken.proto", "syntax = \"proto3\";\nmessage {\n"),
    ]);
    for args in [&["."][..], &["one/a.proto"]] {
        let (_, found, failed) = lint(&root, args);
        assert_eq!(failed, Vec::<String>::new(), "{args:?}");
        let same = named(&found, "PACKAGE_SAME_DIRECTORY");
        assert!(same.contains(&"one/a.proto:2"), "{args:?} {found:?}");
    }
}

#[test]
fn the_reason_of_an_unchecked_file_is_the_same_each_time() {
    let (_dir, root) = project(&[
        ("buf.yaml", "version: v1\n"),
        (
            "d.proto",
            "syntax = \"proto3\";\n\nimport \"e.proto\";\nmessage {\n",
        ),
        (
            "e.proto",
            "syntax = \"proto3\";\nimport \"d.proto\";\nmessage E {}\n",
        ),
    ]);
    let first = lint(&root, &["."]);
    let needs = waiting(&root, &["."]);
    assert_eq!(needs, ["1 file needs d.proto"], "{first:?}");
    for _ in 0..10 {
        assert_eq!(lint(&root, &["."]), first);
    }
}

#[test]
fn a_circle_of_imports_is_blamed_on_the_same_file_each_time() {
    let part = |own: &str, other: &str| {
        proto(
            "p",
            &format!("import \"p/{other}.proto\";\nmessage {own} {{}}\n"),
        )
    };
    let (_dir, root) = project(&[
        ("p/a.proto", &part("A", "b")),
        ("p/b.proto", &part("B", "c")),
        ("p/c.proto", &part("C", "a")),
        ("p/user.proto", &part("U", "c")),
    ]);
    for _ in 0..8 {
        let (_, found, failed) = lint(&root, &["."]);
        assert_eq!(found, ["p/a.proto:3 buf/COMPILE"], "{failed:?}");
        assert_eq!(failed, Vec::<String>::new());
        assert_eq!(waiting(&root, &["."]), ["3 files need p/a.proto"]);
    }
}

#[test]
fn files_of_one_folder_with_two_packages_are_found_when_one_borrows() {
    let (_dir, root) = project(&[
        (
            "a/x/v1/x.proto",
            &proto(
                "x.v1",
                "import \"c/v1/c.proto\";\nmessage X { c.v1.C c = 1; }\n",
            ),
        ),
        ("a/x/v1/w.proto", &proto("w.v1", "message W {}\n")),
        ("li/c/v1/c.proto", &proto("c.v1", "message C {}\n")),
    ]);
    for args in [&["."][..], &["a/x/v1/w.proto", "a/x/v1/x.proto"]] {
        let (_, found, failed) = lint(&root, args);
        assert_eq!(failed, Vec::<String>::new(), "{args:?}");
        assert_eq!(
            named(&found, "DIRECTORY_SAME_PACKAGE"),
            ["a/x/v1/w.proto:2", "a/x/v1/x.proto:2"],
            "{args:?} {found:?}"
        );
    }
}

#[test]
fn files_of_a_circle_that_use_each_other_get_the_same_report_each_time() {
    let part = |package: &str, import: &str, rest: &str| {
        proto(package, &format!("import \"{import}\";\n{rest}\n"))
    };
    let modules = "version: v2\nmodules:\n  - path: common\n  - path: billing\n";
    for (config, one, two) in [
        ("version: v1\n", "", ""),
        ("", "", ""),
        (modules, "common/", "billing/"),
    ] {
        let (first, second) = (format!("{one}a/v1/a.proto"), format!("{two}b/v1/b.proto"));
        let (user, own) = (format!("{two}z/v1/z.proto"), format!("{two}y/v1/y.proto"));
        let name = if config.is_empty() {
            "readme.txt"
        } else {
            "buf.yaml"
        };
        let (_dir, root) = project(&[
            (name, config),
            (
                &first,
                &part("a.v1", "b/v1/b.proto", "message A { b.v1.B b = 1; }"),
            ),
            (
                &second,
                &part("b.v1", "a/v1/a.proto", "message B { a.v1.A a = 1; }"),
            ),
            (
                &user,
                &part("z.v1", "a/v1/a.proto", "message Z { a.v1.A a = 1; }"),
            ),
            (&own, &proto("y.v1", "message Y { Nope badName = 1; }\n")),
            (
                &format!("{two}b/v1/a/v1/a.proto"),
                &proto("other", "message O {}\n"),
            ),
        ]);
        let reports: Vec<_> = (0..12).map(|_| lint(&root, &["."])).collect();
        let (_, found, failed) = &reports[0];
        let errors: Vec<&str> = named(found, "COMPILE");
        assert!(
            reports.iter().all(|report| report == &reports[0]),
            "{reports:?}"
        );
        let blamed = if two.is_empty() { &first } else { &second };
        let mut expected = vec![format!("{blamed}:3"), format!("{own}:3")];
        if !two.is_empty() {
            expected.push(format!("{first}:3"));
        }
        let needed = if two.is_empty() {
            format!("2 files need {first}")
        } else {
            format!("1 file needs {first}")
        };
        assert_eq!(errors, expected, "{config}");
        assert_eq!(failed, &Vec::<String>::new());
        assert_eq!(waiting(&root, &["."]), [needed], "{config}");
    }
}

fn part(package: &str, imports: &[&str], rest: &str) -> String {
    let imports: Vec<String> = imports
        .iter()
        .map(|import| format!("import \"{import}\";\n"))
        .collect();
    let imports = imports.concat();
    proto(package, &format!("{imports}{rest}\n"))
}

fn written(files: &[(String, String)]) -> (tempfile::TempDir, PathBuf) {
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    project(&files)
}

fn always_the_same(root: &Path) -> (Vec<String>, Vec<String>) {
    let reports: Vec<_> = (0..16).map(|_| lint(root, &["."])).collect();
    let same = reports.iter().all(|report| report == &reports[0]);
    assert!(same, "{reports:?}");
    let (_, found, failed) = &reports[0];
    (found.clone(), failed.clone())
}

fn waiting_the_same(root: &Path) -> Vec<String> {
    let first = waiting(root, &["."]);
    assert_eq!(waiting(root, &["."]), first);
    first
}

#[test]
fn every_file_that_buf_brings_itself_can_be_imported() {
    let brought = [
        "google/protobuf/any.proto",
        "google/protobuf/api.proto",
        "google/protobuf/c_sharp_features.proto",
        "google/protobuf/compiler/plugin.proto",
        "google/protobuf/cpp_features.proto",
        "google/protobuf/cpp_file_options.proto",
        "google/protobuf/cpp_options.proto",
        "google/protobuf/descriptor.proto",
        "google/protobuf/duration.proto",
        "google/protobuf/empty.proto",
        "google/protobuf/field_mask.proto",
        "google/protobuf/go_features.proto",
        "google/protobuf/java_features.proto",
        "google/protobuf/json_enumvalue_options.proto",
        "google/protobuf/json_options.proto",
        "google/protobuf/source_context.proto",
        "google/protobuf/struct.proto",
        "google/protobuf/timestamp.proto",
        "google/protobuf/type.proto",
        "google/protobuf/wrappers.proto",
    ];
    let mut imports = vec!["y/y.proto"];
    imports.extend(brought);
    let user = part("x", &imports, "message X { y.Y y = 1; }");
    for build in ["pom.xml", "notes.txt"] {
        let (_dir, root) = project(&[
            (build, ""),
            ("a/x/x.proto", &user),
            ("b/y/y.proto", &proto("y", "message Y {}\n")),
        ]);
        let (_, found, failed) = lint(&root, &["."]);
        assert_eq!(failed, Vec::<String>::new());
        assert_eq!(named(&found, "COMPILE"), Vec::<&str>::new());
    }
}

#[test]
fn another_error_in_a_circle_of_imports_is_reported_too() {
    let (_dir, root) = project(&[
        ("p/v1/a.proto", &part("p.v1", &["p/v1/b.proto"], "")),
        ("p/v1/b.proto", &part("p.v1", &["p/v1/c.proto"], "")),
        (
            "p/v1/c.proto",
            &part("p.v1", &["p/v1/a.proto", "p/v1/a.proto"], ""),
        ),
    ]);
    let (found, failed) = always_the_same(&root);
    assert_eq!(
        found,
        ["p/v1/a.proto:3 buf/COMPILE", "p/v1/c.proto:4 buf/COMPILE"]
    );
    assert_eq!(failed, Vec::<String>::new());
    assert_eq!(waiting_the_same(&root).len(), 1);
}

#[test]
fn errors_that_stand_without_the_imports_are_kept_beside_a_circle() {
    let (_dir, root) = project(&[
        (
            "a.proto",
            &part(
                "p",
                &["b.proto", "gone.proto"],
                "message A { B b = 1; string s = 2; string s = 3; }\nmessage Twice {}\nmessage Twice {}",
            ),
        ),
        (
            "b.proto",
            &part("p", &["a.proto"], "message B { A a = 1; }"),
        ),
        (
            "s.proto",
            &part("p", &["a.proto"], "message S { string s = ; }"),
        ),
        (
            "u.proto",
            &part("p", &["a.proto", "missing.proto"], "message U { A a = 1; }"),
        ),
    ]);
    let (found, failed) = always_the_same(&root);
    let kept = [
        "a.proto:3",
        "a.proto:4",
        "a.proto:5",
        "a.proto:5",
        "a.proto:6",
        "s.proto:4",
        "s.proto:4",
        "u.proto:4",
    ];
    assert_eq!(found, kept.map(|place| format!("{place} buf/COMPILE")));
    assert_eq!(failed, Vec::<String>::new());
    assert_eq!(waiting_the_same(&root), ["1 file needs a.proto"]);
}

#[test]
fn a_file_with_errors_of_its_own_that_needs_a_circle_keeps_them() {
    let (_dir, root) = project(&[
        ("a.proto", &part("p", &["b.proto"], "")),
        ("b.proto", &part("p", &["a.proto"], "")),
        (
            "u.proto",
            &part("p", &["a.proto"], "message U { Nope n = 1; string b = 1; }"),
        ),
    ]);
    let (found, failed) = always_the_same(&root);
    let kept = ["a.proto:3", "u.proto:4", "u.proto:4"];
    assert_eq!(found, kept.map(|place| format!("{place} buf/COMPILE")));
    assert_eq!(failed, Vec::<String>::new());
    assert_eq!(waiting_the_same(&root), ["1 file needs a.proto"]);
}

#[test]
fn a_circle_that_needs_another_circle_is_named_too() {
    let (_dir, root) = project(&[
        ("a.proto", &part("p", &["b.proto", "x.proto"], "")),
        ("b.proto", &part("p", &["a.proto"], "")),
        ("x.proto", &part("p", &["y.proto"], "")),
        ("y.proto", &part("p", &["x.proto"], "")),
    ]);
    let (found, failed) = always_the_same(&root);
    assert_eq!(found, ["a.proto:3 buf/COMPILE", "x.proto:3 buf/COMPILE"]);
    assert_eq!(failed, Vec::<String>::new());
    let needs = ["1 file needs a.proto", "1 file needs x.proto"];
    assert_eq!(waiting_the_same(&root), needs);
}

#[test]
fn a_circle_beside_many_errors_is_settled_quickly() {
    let mut files = vec![
        ("a.proto".to_owned(), part("p", &["b.proto"], "")),
        ("b.proto".to_owned(), part("p", &["a.proto"], "")),
    ];
    for at in 0..60 {
        let messages: Vec<String> = (0..60)
            .map(|name| format!("message B{at}M{name} {{ string s = 1; string t = 2; }}\n"))
            .collect();
        files.push((
            format!("base{at}.proto"),
            part("base", &[], &messages.concat()),
        ));
    }
    let bases: Vec<String> = (0..60).map(|at| format!("base{at}.proto")).collect();
    let imports: Vec<&str> = bases.iter().map(String::as_str).collect();
    for at in 0..150 {
        let fields: Vec<String> = (1..=40)
            .map(|number| format!("Nope{number} f{number} = {number}; "))
            .collect();
        let message = format!("message U{at} {{ {}}}", fields.concat());
        files.push((format!("u{at}.proto"), part("p", &imports, &message)));
    }
    let (_dir, root) = written(&files);
    let (_, found, failed) = lint(&root, &["."]);
    assert_eq!(named(&found, "COMPILE").len(), 150 * 40 + 1);
    assert_eq!(failed, Vec::<String>::new());
}

#[test]
fn a_very_long_chain_of_imports_with_a_broken_end_is_named() {
    let last = if cfg!(windows) { 1000 } else { 3000 };
    let files: Vec<(String, String)> = (0..=last)
        .map(|at| {
            let next = format!("c{}.proto", at + 1);
            let text = if at == last {
                proto("p", "message Broken { Nope n = 1; }\n")
            } else {
                part("p", &[&next], "")
            };
            (format!("c{at}.proto"), text)
        })
        .collect();
    let (_dir, root) = written(&files);
    let (code, found, failed) = lint(&root, &["."]);
    assert_eq!(code, Some(1));
    assert_eq!(found, [format!("c{last}.proto:3 buf/COMPILE")]);
    assert_eq!(failed, Vec::<String>::new());
    let needs = format!("{last} files need c{last}.proto");
    assert_eq!(waiting(&root, &["."]), [needs]);
}

#[test]
fn borrowing_files_that_import_three_copies_are_named() {
    let copy = |field: &str| proto("z.v1", &format!("message Z {{ string {field} = 1; }}\n"));
    let mut files = vec![
        ("b/one/v1/x.proto".to_owned(), copy("One")),
        ("c/two/v1/y.proto".to_owned(), copy("Two")),
        ("d/three/v1/w.proto".to_owned(), copy("Three")),
    ];
    let imports = ["three/v1/w.proto", "two/v1/y.proto", "one/v1/x.proto"];
    for at in 0..20 {
        let message = format!("message U{at} {{ z.v1.Z z = 1; }}");
        files.push((format!("a/u{at}.proto"), part("a", &imports, &message)));
    }
    let (_dir, root) = written(&files);
    let (_, _, failed) = lint(&root, &["."]);
    assert_eq!(failed.len(), 20, "{failed:?}");
}

#[test]
fn borrowing_files_that_import_two_copies_are_named() {
    let mut files = vec![
        (
            "b/one/v1/x.proto".to_owned(),
            proto("z.v1", "message Z { string One = 1; }\n"),
        ),
        (
            "c/two/v1/y.proto".to_owned(),
            proto("z.v1", "message Z { string Two = 1; }\n"),
        ),
    ];
    for at in 0..20 {
        files.push((
            format!("a/u{at}.proto"),
            part(
                "a",
                &["one/v1/x.proto", "two/v1/y.proto"],
                &format!("message U{at} {{ z.v1.Z z = 1; }}"),
            ),
        ));
    }
    let (_dir, root) = written(&files);
    let (_, _, failed) = lint(&root, &["."]);
    assert_eq!(failed.len(), 20, "{failed:?}");
    for reason in failed {
        assert!(reason.contains("declare the same names"), "{reason}");
    }
}

#[test]
fn an_import_that_is_found_is_not_called_missing_beside_one_that_is() {
    let (_dir, root) = project(&[
        (
            "a/x/x.proto",
            &part(
                "x",
                &["no/where.proto", "y/y.proto"],
                "message X { y.Y y = 1; }",
            ),
        ),
        ("b/y/y.proto", &part("y", &["gone.proto"], "message Y {}")),
    ]);
    let (code, found, failed) = lint(&root, &["."]);
    assert_eq!(code, Some(1));
    assert_eq!(
        named(&found, "COMPILE"),
        ["a/x/x.proto:3", "b/y/y.proto:3"],
        "{found:?}"
    );
    assert_eq!(failed, Vec::<String>::new());
}

#[test]
fn a_folder_that_a_buf_file_only_leaves_out_is_no_import_folder() {
    for (config, settings) in [
        (
            "v2 ignore",
            "version: v2\r\nlint:\r\n  ignore:\r\n    - legacy\r\n",
        ),
        (
            "v2 ignore_only",
            "version: v2\nlint:\n  ignore_only:\n    ENUM_PASCAL_CASE:\n      - legacy",
        ),
        (
            "v1 excludes",
            "version: v1\nbuild:\n  excludes:\n    - legacy\n",
        ),
    ] {
        let (_dir, root) = project(&[
            ("buf.yaml", settings),
            (
                "types.proto",
                &proto("acme", "message T { string s = 1; }\n"),
            ),
            (
                "use.proto",
                &proto(
                    "acme",
                    "import \"types.proto\";\nmessage use_x { T x = 1; }\n",
                ),
            ),
            ("legacy/types.proto", &proto("old", "message {\n")),
        ]);
        for args in [&["."][..], &["use.proto"]] {
            let (_, found, failed) = lint(&root, args);
            assert_eq!(failed, Vec::<String>::new(), "{config} {args:?}");
            assert!(
                named(&found, "MESSAGE_PASCAL_CASE").contains(&"use.proto:4"),
                "{config} {args:?} {found:?}"
            );
        }
    }
}

#[test]
fn one_file_gets_the_circle_that_its_packages_form_when_another_file_is_broken() {
    let (_dir, root) = project(&[
        ("buf.yaml", "version: v2\n"),
        (
            "top.proto",
            &proto(
                "top.v1",
                "import \"s.proto\";\nmessage Top { s.v1.S x = 1; }\n",
            ),
        ),
        ("base.proto", &proto("top.v1", "message Base {}\n")),
        ("s.proto", &proto("s.v1", "message S {}\n")),
        (
            "x/s2.proto",
            &proto(
                "s.v1",
                "import \"base.proto\";\nmessage S2 { top.v1.Base x = 1; }\n",
            ),
        ),
        ("z.proto", "syntax = \"proto3\";\nmessage {\n"),
    ]);
    for args in [&["."][..], &["top.proto"]] {
        let (_, found, failed) = lint(&root, args);
        assert_eq!(failed, Vec::<String>::new(), "{args:?}");
        assert!(
            named(&found, "PACKAGE_NO_IMPORT_CYCLE").contains(&"top.proto:3"),
            "{args:?} {found:?}"
        );
    }
}

#[test]
fn a_number_that_two_folders_use_for_different_extensions_is_an_error() {
    let option = |package: &str, name: &str| {
        proto(
            package,
            &format!(
                "import \"google/protobuf/descriptor.proto\";\nextend google.protobuf.FieldOptions {{ string {name} = 50001; }}\n"
            ),
        )
    };
    let extension = |package: &str, name: &str| {
        format!(
            "syntax = \"proto2\";\npackage {package};\nimport \"p/v1/a.proto\";\nextend p.v1.A {{ optional string {name} = 100; }}\n"
        )
    };
    let extended = "syntax = \"proto2\";\npackage p.v1;\nmessage A { extensions 100 to 200; }\n";
    for (one, two) in [
        (option("q.v1", "one"), option("r.v1", "two")),
        (extension("q.v1", "one"), extension("r.v1", "two")),
    ] {
        let (_dir, root) = project(&[
            ("p/v1/a.proto", extended),
            ("q/v1/b.proto", &one),
            ("r/v1/b.proto", &two),
        ]);
        let (code, found, _) = lint(&root, &["."]);
        assert_eq!(named(&found, "COMPILE").len(), 1, "{found:?}");
        assert_eq!(code, Some(1));
    }
}

#[test]
fn every_error_of_a_file_itself_is_kept_beside_a_circle() {
    for own in [
        "message M { string größe = 1; }",
        "enum E { ONE = 1; }",
        "message M { string s = 0; }",
        "message M { reserved 5 to 2; }",
        "message M { reserved 1; string s = 1; }",
        "message M { map<float, string> m = 1; }",
        "message M { string s = 1 [default = \"x\"]; }",
        "message M { string s = 1 [json_name = \"\\q\"]; }",
        "/* not closed",
        "message M { Nowhere n = 1; }",
    ] {
        let (_dir, root) = project(&[
            ("p/v1/a.proto", &part("p.v1", &["p/v1/b.proto"], "")),
            ("p/v1/b.proto", &part("p.v1", &["p/v1/a.proto"], own)),
        ]);
        let reports: Vec<_> = (0..4).map(|_| lint(&root, &["."])).collect();
        for (code, found, failed) in &reports {
            let of = |file: &str| found.iter().filter(|at| at.starts_with(file)).count();
            assert_eq!(of("p/v1/a.proto"), 1, "{own}: {found:?}");
            assert!(of("p/v1/b.proto") > 0, "{own}: {found:?}");
            assert_eq!(failed, &Vec::<String>::new(), "{own}");
            assert_eq!(*code, Some(1));
        }
        assert!(reports.iter().all(|report| report == &reports[0]), "{own}");
    }
}

#[test]
fn an_import_written_in_two_strings_is_found() {
    let (_dir, root) = project(&[
        ("a/v1/m.proto", &proto("a.v1", "message M {}\n")),
        (
            "a/v1/n.proto",
            &proto(
                "a.v1",
                "import \"a/v1/\" \"m.proto\";\nmessage N { M BadM = 1; }\n",
            ),
        ),
        ("gone.proto", &part("", &["no/where.proto"], "")),
    ]);
    let (_, found, _) = lint(&root, &["a"]);
    assert_eq!(named(&found, NAME), ["a/v1/n.proto:4"], "{found:?}");
    assert_eq!(named(&found, "COMPILE"), Vec::<&str>::new());
}

#[test]
fn a_file_does_not_stand_for_the_import_that_it_holds_itself() {
    let (_dir, root) = project(&[
        ("proto/common.proto", &proto("x", "message Common {}\n")),
        (
            "proto/a/common.proto",
            &part(
                "x.a",
                &["common.proto"],
                "message Mine { x.Common BadM = 1; }",
            ),
        ),
        (
            "proto/a/other.proto",
            &part(
                "x.a",
                &["common.proto"],
                "message Other { x.Common BadO = 1; }",
            ),
        ),
    ]);
    for args in [&["."][..], &["proto/a"]] {
        let (_, found, failed) = lint(&root, args);
        assert_eq!(failed, Vec::<String>::new());
        assert_eq!(named(&found, "COMPILE"), Vec::<&str>::new());
        let expected = ["proto/a/common.proto:4", "proto/a/other.proto:4"];
        assert_eq!(named(&found, NAME), expected);
    }
    for (file, import) in [("b.proto", "b.proto"), ("x/b.proto", "b.proto")] {
        let text = part("x", &[import], "message B {}");
        let (_dir, root) = project(&[(file, &text)]);
        let (code, found, _) = lint(&root, &["."]);
        assert_eq!(named(&found, "COMPILE"), [format!("{file}:3")]);
        assert_eq!(code, Some(1));
    }
}

#[test]
fn one_file_gets_the_findings_of_the_project_when_there_are_copies() {
    let copy = proto("q.v1", "message M {}\n");
    let (_dir, root) = project(&[
        ("c/m.proto", &copy),
        ("d/m.proto", &copy),
        ("x/one.proto", &proto("p.v1", "message A {}\n")),
        ("y/two.proto", &proto("p.v1", "message B {}\n")),
    ]);
    let (_, whole, _) = lint(&root, &["."]);
    let (_, one, _) = lint(&root, &["x/one.proto"]);
    let of_one = |found: &[String]| -> Vec<String> {
        let own = found.iter().filter(|at| at.starts_with("x/one.proto"));
        own.cloned().collect()
    };
    assert_eq!(one, of_one(&whole));
    assert!(!named(&one, "PACKAGE_SAME_DIRECTORY").is_empty(), "{one:?}");
}

#[test]
fn a_name_that_is_a_package_hides_no_findings_for_one_file_too() {
    let (_dir, root) = project(&[
        ("a/v1/m.proto", &proto("a", "message v1 {}\n")),
        (
            "a/v1/n.proto",
            &proto("a.v1", "message N { string BadN = 1; }\n"),
        ),
    ]);
    for args in [&["."][..], &["a/v1/n.proto"]] {
        let (_, found, failed) = lint(&root, args);
        assert_eq!(named(&found, NAME), ["a/v1/n.proto:3"], "{failed:?}");
        assert_eq!(failed, Vec::<String>::new());
    }
}

#[cfg(unix)]
#[test]
fn a_file_below_a_folder_with_a_line_break_in_its_name_is_linted() {
    let (_dir, root) = project(&[
        (
            "a\nb/x.proto",
            &proto("x", "message X { string BadX = 1; }\n"),
        ),
        ("a\nb/broken.proto", "syntax = \"proto3\";\nmessage {\n"),
    ]);
    let (_, found, _) = lint(&root, &["."]);
    assert_eq!(named(&found, NAME), ["a\nb/x.proto:3"], "{found:?}");
}

#[test]
fn one_file_beside_a_message_set_gets_the_findings_of_the_project() {
    let set = "syntax = \"proto2\";\npackage m.v1;\nmessage S { option message_set_wire_format = true; extensions 4 to max; }\n";
    let one = proto("a.v1", "message A {}\n");
    let two = proto("a.v1.sub", "message B {}\n");
    for config in ["notes.txt", "buf.yaml"] {
        let (_dir, root) = project(&[
            (config, "version: v2\n"),
            ("m/v1/set.proto", set),
            ("a/v1/one.proto", &one),
            ("a/v1/two.proto", &two),
        ]);
        let (_, whole, failed) = lint(&root, &["."]);
        assert_eq!(failed, Vec::<String>::new());
        let expected = ["a/v1/one.proto:2"];
        assert!(named(&whole, "DIRECTORY_SAME_PACKAGE").contains(&expected[0]));
        let (code, found, failed) = lint(&root, &["a/v1/one.proto"]);
        assert_eq!(named(&found, "DIRECTORY_SAME_PACKAGE"), expected);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(failed, Vec::<String>::new());
        assert_eq!(code, Some(1));
    }
}

#[test]
fn the_package_of_a_file_outweighs_an_import_from_the_project_root() {
    let (_dir, root) = project(&[
        ("p1/v1/f0.proto", &proto("p1.v1", "message M0 {}\n")),
        (
            "svc/b/protos/p0/v1/f1.proto",
            &part(
                "p0.v1",
                &["p1/v1/f0.proto"],
                "message M1 { p1.v1.M0 x = 1; }",
            ),
        ),
        (
            "svc/b/protos/p0/v1/f2.proto",
            &part(
                "p0.v1",
                &["p0/v1/f1.proto"],
                "message M2 { p0.v1.M1 x = 1; }",
            ),
        ),
    ]);
    for args in [&["."][..], &["svc/b/protos/p0/v1/f1.proto"]] {
        let (code, found, failed) = lint(&root, args);
        assert_eq!(found, Vec::<String>::new());
        assert_eq!(failed, Vec::<String>::new());
        assert_eq!(code, Some(0));
    }
}

#[test]
fn one_file_without_a_package_is_compared_with_the_others_beside_a_broken_file() {
    let (_dir, root) = project(&[
        ("x/c.proto", "syntax = \"proto3\";\nmessage C {}\n"),
        ("y/d.proto", "syntax = \"proto3\";\nmessage D {}\n"),
        (
            "z/e.proto",
            "syntax = \"proto3\";\nmessage E { Nope n = 1; }\n",
        ),
    ]);
    let (_, whole, _) = lint(&root, &["."]);
    let (_, one, _) = lint(&root, &["x/c.proto"]);
    assert!(!named(&one, "PACKAGE_SAME_DIRECTORY").is_empty(), "{one:?}");
    let own = whole.iter().filter(|found| found.starts_with("x/c.proto"));
    assert_eq!(one, own.cloned().collect::<Vec<String>>());
}

#[test]
fn a_file_that_clashes_with_its_import_is_named_with_the_clash() {
    let option = |package: &str, imports: &str, name: &str| {
        proto(
            package,
            &format!(
                "import \"google/protobuf/descriptor.proto\";\n{imports}extend google.protobuf.FieldOptions {{ string {name} = 50001; }}\n"
            ),
        )
    };
    let (_dir, root) = project(&[
        ("p/a/v1/a.proto", &option("a.v1", "", "one")),
        (
            "q/b/v1/b.proto",
            &option("b.v1", "import \"a/v1/a.proto\";\n", "two"),
        ),
    ]);
    let (code, _, failed) = lint(&root, &["."]);
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert!(
        failed[0].contains("q/b/v1/b.proto: it needs p/a/v1/a.proto, which has an error in line 4: field number `50001` used more than once"),
        "{failed:?}"
    );
    assert_eq!(code, Some(2));
}

#[test]
fn a_name_of_another_package_leaves_the_file_waiting() {
    let (_dir, root) = project(&[
        (
            "b/v1/b.proto",
            &proto("b.v1", "message Foo {}\nmessage Foo {}\n"),
        ),
        (
            "a/v1/a.proto",
            &part("a.v1", &["b/v1/b.proto"], "message Foo { b.v1.Foo x = 1; }"),
        ),
    ]);
    let (code, _, failed) = lint(&root, &["."]);
    assert_eq!(failed, Vec::<String>::new());
    assert_eq!(waiting(&root, &["."]), ["1 file needs b/v1/b.proto"]);
    assert_eq!(code, Some(1));
}

#[test]
fn a_file_imported_under_two_paths_gives_the_same_reason_each_time() {
    let (_dir, root) = project(&[
        ("x/v1/c.proto", &proto("x.v1", "message C {}\n")),
        (
            "p/y/v1/d.proto",
            &part("y.v1", &["x/v1/c.proto"], "message D { x.v1.C c = 1; }"),
        ),
        (
            "p/z/v1/e.proto",
            &part(
                "z.v1",
                &["y/v1/d.proto", "v1/c.proto"],
                "message E { y.v1.D d = 1; x.v1.C c = 2; }",
            ),
        ),
    ]);
    let first = lint(&root, &["."]);
    for _ in 0..5 {
        assert_eq!(lint(&root, &["."]), first);
    }
}

#[test]
fn files_in_no_module_are_named_and_a_file_that_only_the_rules_ignore_is_still_compiled() {
    let text = |package: &str| proto(package, "message foo_bar { string name = 1; }\n");
    let (used, excluded, outside) = (text("a.v1"), text("ex.v1"), text("away.v1"));
    let broken = "syntax = \"proto3\";\npackage ig.v1;\nmessage foo_bar {\n";
    let newer = "version: v2\nmodules:\n  - path: proto\n    excludes:\n      - proto/ex\nlint:\n  ignore:\n    - proto/ig\n";
    let older =
        "version: v1\nbuild:\n  excludes:\n    - ex\nlint:\n  ignore:\n    - ig/v1/b.proto\n";
    for (config, text) in [("buf.yaml", newer), ("proto/buf.yaml", older)] {
        let (_dir, root) = project(&[
            (config, text),
            ("proto/a/v1/a.proto", &used),
            ("proto/ig/v1/b.proto", broken),
            ("proto/ex/v1/c.proto", &excluded),
        ]);
        let (code, found, failed) = lint(&root, &["proto"]);
        assert_eq!(code, Some(1), "{config}: {failed:?}");
        assert_eq!(named(&found, "COMPILE"), ["proto/ig/v1/b.proto:3"]);
        assert_eq!(
            named(&found, "MESSAGE_PASCAL_CASE"),
            ["proto/a/v1/a.proto:3"]
        );
        assert_eq!(
            skipped(&root, &["proto"]),
            ["proto/ex/v1/c.proto: in no module of buf.yaml"],
            "{config}"
        );
    }
    let (_dir, root) = project(&[
        ("buf.yaml", newer),
        ("proto/a/v1/a.proto", &used),
        ("away/v1/d.proto", &outside),
    ]);
    for paths in ["away", "."] {
        assert_eq!(
            skipped(&root, &[paths]),
            ["away/v1/d.proto: in no module of buf.yaml"]
        );
    }
}
