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
    let (code, found, failed, _) = lint_with_notes(root, args);
    (code, found, failed)
}

fn lint_with_notes(
    root: &Path,
    args: &[&str],
) -> (Option<i32>, Vec<String>, Vec<String>, Vec<String>) {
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
    let notes = String::from_utf8_lossy(&output.stderr)
        .lines()
        .filter_map(|line| line.strip_prefix("warning: the names that "))
        .map(str::to_owned)
        .collect();
    (output.status.code(), found, failed, notes)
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

fn proto(package: &str, rest: &str) -> String {
    format!("syntax = \"proto3\";\npackage {package};\n{rest}\n")
}

fn part(package: &str, imports: &[&str], rest: &str) -> String {
    let imports: Vec<String> = imports
        .iter()
        .map(|import| format!("import \"{import}\";\n"))
        .collect();
    let imports = imports.concat();
    proto(package, &format!("{imports}{rest}\n"))
}

const ZED: &str = "syntax = \"proto3\";\npackage z;\nmessage Z { string ok = 1; }\n";

fn borrowing(package: &str, rest: &str) -> String {
    proto(package, &format!("import \"zed/z.proto\";\n{rest}"))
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
fn many_files_beside_a_broken_one_are_linted_in_every_module() {
    let modules = "version: v2\nmodules:\n  - path: one\n  - path: two\n  - path: broken\n";
    for (config, package) in [("version: v1\n", "one."), (modules, "")] {
        let mut files = vec![
            ("buf.yaml".to_owned(), config.to_owned()),
            (
                "broken/v1/broken.proto".to_owned(),
                "syntax = \"proto3\";\nmessage {\n".to_owned(),
            ),
        ];
        for at in 0..700 {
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
        assert_eq!(named(&found, NAME).len(), 700, "{config}");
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
fn an_import_that_only_the_build_provides_leaves_the_rest_of_the_file_checked() {
    let user = part(
        "t",
        &["lib/base.proto"],
        "message User { lib.Base base = 1; string BadName = 2; }",
    );
    let more = part("t", &["lib/base.proto"], "message More { lib.Base b = 1; }");
    for build in [
        "pom.xml",
        "build.gradle",
        "build.gradle.kts",
        "build.sbt",
        "MODULE.bazel",
        "WORKSPACE",
        "WORKSPACE.bazel",
    ] {
        let (_dir, root) = project(&[
            (build, ""),
            ("java/src/main/proto/t/more.proto", &more),
            ("java/src/main/proto/t/user.proto", &user),
        ]);
        let (code, found, failed, notes) = lint_with_notes(&root, &["java"]);
        assert_eq!(code, Some(1));
        assert_eq!(failed, Vec::<String>::new());
        assert!(named(&found, "COMPILE").is_empty(), "{found:?}");
        assert_eq!(named(&found, NAME), ["java/src/main/proto/t/user.proto:4"]);
        assert_eq!(
            notes,
            [
                "java/src/main/proto/t/more.proto takes from an import are not checked: line 3 imports lib/base.proto, which is not in the project (1 more file does too)"
            ]
        );
    }
    let (_dir, root) = project(&[("java/src/main/proto/t/user.proto", &user)]);
    let (_, found, _, notes) = lint_with_notes(&root, &["."]);
    assert!(
        named(&found, "COMPILE").contains(&"java/src/main/proto/t/user.proto:3"),
        "{found:?}"
    );
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn an_import_with_several_candidates_is_named_and_copies_are_one_candidate() {
    let user = borrowing("c", "message U { z.Z z = 1; string BadName = 2; }");
    let other = proto("z", "message Z { int32 no = 1; }");
    let (_dir, root) = project(&[
        ("d/src/zed/z.proto", ZED),
        ("e/src/zed/z.proto", &other),
        ("c/u.proto", &user),
    ]);
    let (_, found, failed, notes) = lint_with_notes(&root, &["."]);
    assert!(named(&found, "COMPILE").is_empty(), "{found:?}");
    assert_eq!(named(&found, NAME), ["c/u.proto:4"]);
    assert_eq!(failed, Vec::<String>::new());
    assert_eq!(
        notes,
        [
            "c/u.proto takes from an import are not checked: line 3 imports zed/z.proto, which could be any of d/src/zed/z.proto, e/src/zed/z.proto; a buf.yaml says which"
        ]
    );
    std::fs::write(root.join("e/src/zed/z.proto"), ZED).unwrap();
    let (_, found, failed, notes) = lint_with_notes(&root, &["."]);
    assert!(named(&found, "COMPILE").is_empty(), "{found:?}");
    assert_eq!((failed, notes), (Vec::new(), Vec::new()));
}

#[test]
fn a_file_of_another_project_with_the_imported_name_is_not_an_error() {
    for build in ["pom.xml", "notes.txt"] {
        let (_dir, root) = project(&[
            (build, ""),
            (
                "svc/src/main/proto/main.proto",
                &part(
                    "svc",
                    &["common.proto"],
                    "message M { dep.Money BadName = 1; }",
                ),
            ),
            (
                "other/src/test/resources/common.proto",
                &proto("unrelated", "message Thing { int64 size = 1; }"),
            ),
        ]);
        let (_, found, failed, notes) = lint_with_notes(&root, &["."]);
        assert!(named(&found, "COMPILE").is_empty(), "{found:?}");
        assert_eq!(named(&found, NAME), ["svc/src/main/proto/main.proto:4"]);
        let why = "line 3 imports common.proto, which does not seem to be other/src/test/resources/common.proto: with it, line 4 of svc/src/main/proto/main.proto has an error: cannot find `dep.Money` in this scope";
        let file = "svc/src/main/proto/main.proto";
        let note = format!("{file} takes from an import are not checked: {why}");
        let failure = format!("buf could not lint {file}: {why}");
        if build == "pom.xml" {
            assert_eq!((failed, notes), (Vec::new(), vec![note]));
        } else {
            assert_eq!((failed, notes), (vec![failure], Vec::new()));
        }
    }
}

#[test]
fn an_import_that_fits_leaves_the_errors_of_its_file() {
    let user = |name: &str, kind: &str| {
        borrowing(
            "app",
            &format!("message {name} {{ {kind} a = 1; z.Z b = 2; }}"),
        )
    };
    let (_dir, root) = project(&[
        ("lib/src/zed/z.proto", ZED),
        ("app/src/app/a.proto", &user("A", "z.Z")),
        ("app/src/app/b.proto", &user("B", "z.Gold")),
        ("app/src/app/c.proto", &user("C", "Nowhere")),
        (
            "app/src/app/d.proto",
            &proto("app", "message D { Gone a = 1; }"),
        ),
    ]);
    let (_, found, failed, notes) = lint_with_notes(&root, &["."]);
    assert_eq!(
        named(&found, "COMPILE"),
        [
            "app/src/app/b.proto:4",
            "app/src/app/c.proto:4",
            "app/src/app/d.proto:3"
        ]
    );
    assert_eq!((failed, notes), (Vec::new(), Vec::new()));
}

#[test]
fn a_build_file_counts_for_the_files_below_it() {
    let (_dir, root) = project(&[
        ("a/pom.xml", ""),
        (
            "a/y.proto",
            &part("y", &["far/away.proto"], "message Y { far.Away a = 1; }"),
        ),
        (
            "b/x.proto",
            &part("x", &["a/y.proto"], "message X { y.Y BadName = 1; }"),
        ),
    ]);
    let (_, found, failed, notes) = lint_with_notes(&root, &["."]);
    assert!(named(&found, "COMPILE").is_empty(), "{found:?}");
    assert_eq!(named(&found, NAME), ["b/x.proto:4"]);
    assert_eq!(failed, Vec::<String>::new());
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].starts_with("a/y.proto"), "{notes:?}");
}

#[test]
fn a_file_that_imports_two_copies_is_an_error_and_a_file_that_imports_one_is_not() {
    let copy = proto("m", "message M { string ok = 1; }");
    let one = part("c", &["a/m.proto"], "message C { m.M c = 1; }");
    let both = part("x", &["b/m.proto", "a/m.proto"], "message X { m.M m = 1; }");
    let (_dir, root) = project(&[
        ("a/m.proto", &copy),
        ("b/m.proto", &copy),
        ("c/c.proto", &one),
    ]);
    let (_, found, _) = lint(&root, &["."]);
    assert!(named(&found, "COMPILE").is_empty(), "{found:?}");
    let through = part("c", &["c/c.proto", "b/m.proto"], "message T { c.C c = 1; }");
    for user in [both, through] {
        std::fs::create_dir_all(root.join("0")).unwrap();
        std::fs::write(root.join("0/x.proto"), user).unwrap();
        let (code, found, _) = lint(&root, &["."]);
        assert!(
            named(&found, "COMPILE").contains(&"a/m.proto:3"),
            "{found:?}"
        );
        assert_eq!(code, Some(1));
    }
}

#[test]
fn folders_of_one_source_root_may_not_declare_the_same_name() {
    let (_dir, root) = project(&[
        (
            "a/v1/a.proto",
            &proto("a.v1", "message v2 { message M {} }"),
        ),
        ("a/v1/v2/b.proto", &proto("a.v1.v2", "message M {}")),
    ]);
    let (code, found, _) = lint(&root, &["."]);
    assert_eq!(named(&found, "COMPILE").len(), 1, "{found:?}");
    assert_eq!(code, Some(1));
}

#[test]
fn the_copies_of_an_extension_do_not_clash_in_separate_folders() {
    let option = proto(
        "opt",
        "import \"google/protobuf/descriptor.proto\";\nextend google.protobuf.FieldOptions { string mark = 50001; }",
    );
    let (_dir, root) = project(&[("one/opt.proto", &option), ("two/deep/opt.proto", &option)]);
    let (_, found, failed) = lint(&root, &["."]);
    assert!(named(&found, "COMPILE").is_empty(), "{found:?}");
    assert_eq!(failed, Vec::<String>::new());
    std::fs::write(root.join("two/deep/again.proto"), &option).unwrap();
    let (_, found, _) = lint(&root, &["."]);
    let errors = named(&found, "COMPILE");
    assert!(
        !errors.is_empty() && errors.iter().all(|error| error.starts_with("two/deep/")),
        "{errors:?}"
    );
}

#[test]
fn a_module_with_a_buf_file_borrows_nothing() {
    let (_dir, root) = project(&[
        ("api/buf.yaml", "version: v1\n"),
        ("api/c/u.proto", &borrowing("c", "message U { z.Z z = 1; }")),
        ("other/zed/z.proto", ZED),
        ("pom.xml", ""),
    ]);
    let (_, found, _, notes) = lint_with_notes(&root, &["api"]);
    assert!(
        named(&found, "COMPILE").contains(&"api/c/u.proto:3"),
        "{found:?}"
    );
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn an_unknown_import_behind_another_file_is_named() {
    let (_dir, root) = project(&[
        ("pom.xml", ""),
        (
            "src/main/proto/app/v1/a.proto",
            &part(
                "app.v1",
                &["app/v1/b.proto"],
                "message A { gone.Y BadName = 1; }",
            ),
        ),
        (
            "src/main/proto/app/v1/b.proto",
            &proto(
                "app.v1",
                "import public \"gone/x.proto\";\nmessage B { gone.X y = 1; }",
            ),
        ),
    ]);
    let only = "src/main/proto/app/v1/a.proto";
    for target in [".", only] {
        let (_, found, failed, notes) = lint_with_notes(&root, &[target]);
        assert!(named(&found, "COMPILE").is_empty(), "{found:?}");
        assert!(named(&found, "IMPORT_USED").is_empty(), "{found:?}");
        assert_eq!(
            named(&found, NAME),
            ["src/main/proto/app/v1/a.proto:4"],
            "{target}"
        );
        assert_eq!(failed, Vec::<String>::new());
        let expected = "src/main/proto/app/v1/a.proto takes from an import are not checked: line 3 imports app/v1/b.proto, and line 3 of src/main/proto/app/v1/b.proto, which is behind it, imports gone/x.proto, which is not in the project";
        assert!(notes.iter().any(|note| note == expected), "{notes:?}");
    }
}

#[test]
fn a_wrong_import_of_an_ignored_file_fails_the_file_that_needs_it() {
    let (_dir, root) = project(&[
        (".gitignore", "gen/\n"),
        (
            "proto/a/v1/a.proto",
            &part("a.v1", &["gen/v1/h.proto"], "message A { gen.v1.H h = 1; }"),
        ),
        (
            "proto/gen/v1/h.proto",
            &part("gen.v1", &["v1/x.proto"], "message H { Nope n = 1; }"),
        ),
        ("other/xx/v1/x.proto", &proto("xx.v1", "message X {}")),
    ]);
    for target in [".", "proto/a/v1/a.proto"] {
        let (code, _, failed) = lint(&root, &[target]);
        assert_eq!(code, Some(2), "{target}");
        assert!(
            matches!(&failed[..], [failed] if failed.contains("proto/a/v1/a.proto") && failed.contains("cannot find `Nope`")),
            "{failed:?}"
        );
    }
}
