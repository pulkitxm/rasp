use std::path::{Path, PathBuf};
use std::process::Command;

const MONEY: &str = "syntax = \"proto3\";\npackage deep;\nmessage Money { int64 cents = 1; }\n";
const SHARED: &str = "syntax = \"proto3\";\nimport \"deep/Money.proto\";\nmessage Shared { deep.Money amount = 1; }\n";
const ORDER: &str = "\u{feff}syntax = \"proto3\";\r\npackage shop.v1;\r\nimport \"Shared.proto\";\r\n// größe 日本\r\nmessage Order { Shared Total = 1; }";
const NAME: &str = "FIELD_LOWER_SNAKE_CASE";
const COMPILE: &str = "COMPILE";

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("a project");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (path, text) in files {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    (dir, root)
}

struct Report {
    code: Option<i32>,
    found: Vec<(String, String, String)>,
    failed: Vec<String>,
}

impl Report {
    fn of(&self, rule: &str) -> Vec<&str> {
        let found = self.found.iter().filter(|(_, _, found)| found == rule);
        found.map(|(place, _, _)| place.as_str()).collect()
    }

    fn compiles(&self) {
        assert_eq!(self.failed, [""; 0]);
        assert_eq!(self.of(COMPILE), [""; 0], "{:?}", self.found);
    }
}

fn lint(root: &Path, target: &str) -> Report {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json", target])
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .current_dir(root)
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&output.stderr)));
    let text = |value: &serde_json::Value| value.as_str().unwrap().to_owned();
    let found = report["diagnostics"].as_array().unwrap().iter();
    let found = found.map(|found| {
        (
            format!("{}:{}", text(&found["path"]), found["line"]),
            text(&found["message"]),
            text(&found["rule"]).replace("buf/", ""),
        )
    });
    let failed = report["failed"].as_array().unwrap().iter();
    let mut report = Report {
        code: output.status.code(),
        found: found.collect(),
        failed: failed.map(|failed| text(&failed["message"])).collect(),
    };
    report.found.sort();
    report.failed.sort();
    report
}

#[test]
fn an_import_from_another_source_folder_of_the_project_is_found() {
    let order = "orders/src/main/protobuf/Order.proto";
    for build in ["build.sbt", "notes.txt"] {
        let (_dir, root) = project(&[
            (build, ""),
            (order, ORDER),
            ("base/src/main/protobuf/Shared.proto", SHARED),
            ("deep/Money.proto", MONEY),
        ]);
        for target in [".", "orders", order] {
            let report = lint(&root, target);
            report.compiles();
            assert_eq!(report.code, Some(1), "{build} {target}");
            assert_eq!(report.of(NAME), [format!("{order}:5")], "{build} {target}");
        }
        assert_eq!(std::fs::read_to_string(root.join(order)).unwrap(), ORDER);
    }
}

#[test]
fn an_import_with_equal_copies_is_found_and_one_with_different_copies_is_named() {
    let user = "syntax = \"proto3\";\npackage app;\nimport \"deep/Money.proto\";\nmessage App { deep.Money Bad = 1; }\n";
    let copies = |build, copy| {
        project(&[
            (build, ""),
            ("app/src/main/proto/user.proto", user),
            ("one/src/main/proto/deep/Money.proto", MONEY),
            ("two/src/main/proto/deep/Money.proto", copy),
        ])
    };
    let (_dir, root) = copies("pom.xml", MONEY);
    let report = lint(&root, "app");
    report.compiles();
    assert_eq!(report.of(NAME), ["app/src/main/proto/user.proto:4"]);

    let other = MONEY.replace("cents", "euros");
    let (_dir, root) = copies("pom.xml", &other);
    let report = lint(&root, "app");
    assert_eq!(
        report.failed,
        [
            "buf could not lint app/src/main/proto/user.proto: line 3 imports a file that is not in app/src/main/proto"
        ]
    );
    assert_eq!(report.code, Some(1));
    let (_dir, root) = copies("notes.txt", &other);
    let report = lint(&root, "app");
    assert!(
        report
            .of(COMPILE)
            .contains(&"app/src/main/proto/user.proto:3"),
        "{:?}",
        report.found
    );
}

#[test]
fn a_file_that_does_not_fit_the_import_leaves_the_file_unchecked() {
    let (_dir, root) = project(&[
        ("pom.xml", ""),
        (
            "app/src/main/proto/main.proto",
            "syntax = \"proto3\";\npackage app;\nimport \"common.proto\";\nmessage App { base.Money money = 1; }\n",
        ),
        (
            "app/src/main/proto/uses.proto",
            "syntax = \"proto3\";\npackage app;\nimport \"main.proto\";\nmessage Uses { App app = 1; }\n",
        ),
        (
            "other/src/test/resources/common.proto",
            "syntax = \"proto3\";\npackage unrelated;\nmessage Thing { int64 size = 1; }\n",
        ),
    ]);
    let report = lint(&root, ".");
    assert_eq!(report.of(COMPILE), [""; 0], "{:?}", report.found);
    let [main, uses] = &report.failed[..] else {
        panic!("{:?}", report.failed)
    };
    assert!(
        main.starts_with("buf could not lint app/src/main/proto/main.proto: with the imports found in the project, line 4 has an error: "),
        "{main}"
    );
    assert!(
        uses.starts_with("buf could not lint app/src/main/proto/uses.proto: it needs app/src/main/proto/main.proto, which has an error in line 4: "),
        "{uses}"
    );
    assert_eq!(report.code, Some(1));
}

#[test]
fn a_file_whose_import_is_found_but_needs_a_missing_file_is_named() {
    let (_dir, root) = project(&[
        ("pom.xml", ""),
        (
            "lib/src/main/proto/lib/x.proto",
            "syntax = \"proto3\";\npackage lib;\nimport \"far/away.proto\";\nmessage X { far.Away a = 1; }\n",
        ),
        (
            "app/src/main/proto/app.proto",
            "syntax = \"proto3\";\npackage app;\nimport \"lib/x.proto\";\nmessage App { lib.X x = 1; }\n",
        ),
        (
            "app/src/main/proto/two.proto",
            "syntax = \"proto3\";\npackage app;\nimport \"app.proto\";\nmessage Two { App app = 1; }\n",
        ),
    ]);
    let report = lint(&root, ".");
    assert_eq!(
        report.failed,
        [
            "buf could not lint app/src/main/proto/app.proto: it needs lib/src/main/proto/lib/x.proto, which has an error in line 3: imported file does not exist",
            "buf could not lint app/src/main/proto/two.proto: it needs lib/src/main/proto/lib/x.proto, which has an error in line 3: imported file does not exist",
            "buf could not lint lib/src/main/proto/lib/x.proto: line 3 imports a file that is not in lib/src/main/proto",
        ]
    );
    assert_eq!(report.code, Some(1));
}

#[test]
fn a_file_that_does_not_fit_a_public_import_leaves_its_users_unchecked() {
    let (_dir, root) = project(&[
        (
            "app/p.proto",
            "syntax = \"proto3\";\npackage app;\nimport public \"common.proto\";\n",
        ),
        (
            "app/uses.proto",
            "syntax = \"proto3\";\npackage app;\nimport \"p.proto\";\nmessage Uses { base.Money money = 1; }\n",
        ),
        (
            "other/common.proto",
            "syntax = \"proto3\";\npackage unrelated;\nmessage Thing { int64 size = 1; }\n",
        ),
    ]);
    let report = lint(&root, ".");
    assert_eq!(report.of(COMPILE), [""; 0], "{:?}", report.found);
    assert_eq!(report.failed.len(), 1, "{:?}", report.failed);
    assert!(
        report.failed[0].starts_with("buf could not lint app/uses.proto: with the imports found in the project, line 4 has an error: "),
        "{:?}",
        report.failed
    );
    assert_eq!(report.code, Some(1));
}

#[test]
fn many_copies_of_a_file_are_linted_in_a_few_seconds() {
    let messages = (0..40).map(|at| format!("message Cart{at} {{ int64 size = 1; }}\n"));
    let messages: String = messages.collect();
    let cart = format!("syntax = \"proto3\";\npackage shop;\n{messages}");
    let paths: Vec<String> = (0..1000).map(|at| format!("f{at}/cart.proto")).collect();
    let files: Vec<(&str, &str)> = paths.iter().map(|path| (path.as_str(), &*cart)).collect();
    let (_dir, root) = project(&files);
    std::fs::write(root.join("rasp.toml"), "[limits]\ntimeout = 20\n").unwrap();
    let report = lint(&root, ".");
    report.compiles();
}

#[test]
fn copies_in_different_folders_are_no_second_declaration() {
    let shop = |field: &str| {
        format!(
            "syntax = \"proto2\";\npackage shop;\nimport \"google/protobuf/descriptor.proto\";\nenum Kind {{ KIND_UNSPECIFIED = 0; }}\nmessage Cart {{ optional Kind {field} = 1; }}\nextend google.protobuf.FileOptions {{ optional string note = 50001; }}\n"
        )
    };
    let user = "syntax = \"proto3\";\npackage app;\nimport \"three/shop.proto\";\nmessage App { shop.Cart Bad = 1; }\n";
    let files = [
        ("one/shop.proto", shop("kind")),
        ("two/shop.proto", shop("Kind2")),
        ("three/shop.proto", shop("Kind3")),
        ("app.proto", user.to_owned()),
    ];
    let mut files: Vec<(&str, &str)> = files.iter().map(|(at, text)| (*at, &**text)).collect();
    let (_dir, root) = project(&files);
    let report = lint(&root, ".");
    report.compiles();
    assert_eq!(
        report.of(NAME),
        ["app.proto:4", "three/shop.proto:5", "two/shop.proto:5"]
    );

    files.push(("buf.yaml", "version: v2\n"));
    let (_dir, root) = project(&files);
    let report = lint(&root, ".");
    assert_ne!(report.of(COMPILE), [""; 0]);
}

#[test]
fn a_name_that_files_of_one_folder_or_of_one_import_chain_declare_stays_an_error() {
    let cart = "syntax = \"proto3\";\npackage shop;\nmessage Cart { int64 size = 1; }\n";
    let (_dir, root) = project(&[
        ("a/one.proto", cart),
        ("a/two.proto", cart),
        ("b/one.proto", cart),
        ("c/one.proto", cart),
        ("c/two.proto", cart),
    ]);
    let report = lint(&root, ".");
    assert_eq!(report.failed, [""; 0]);
    assert_eq!(
        report.of(COMPILE),
        ["a/one.proto:3", "c/one.proto:3"],
        "{:?}",
        report.found
    );

    let left = "syntax = \"proto3\";\npackage left;\nimport \"a/cart.proto\";\nmessage Left { shop.Cart cart = 1; }\n";
    let right = left.replace("left", "right").replace("a/", "b/");
    let both = "syntax = \"proto3\";\npackage both;\nimport \"left.proto\";\nimport \"right.proto\";\nmessage Both { left.Left left = 1; right.Left right = 2; }\n";
    let (_dir, root) = project(&[
        ("a/cart.proto", cart),
        ("b/cart.proto", cart),
        ("left.proto", left),
        ("right.proto", &right),
        ("both.proto", both),
    ]);
    let report = lint(&root, ".");
    assert_eq!(report.of(COMPILE), ["a/cart.proto:3"], "{:?}", report.found);
    assert_eq!(report.code, Some(1));
}

#[test]
fn a_buf_config_that_cannot_be_read_is_reported_as_unchecked_files() {
    let (_dir, root) = project(&[
        ("buf.yaml", "version: v9\n"),
        (
            "a.proto",
            "syntax = \"proto3\";\npackage a;\nmessage A { int64 size = 1; }\n",
        ),
    ]);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json"])
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .current_dir(&root)
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["failed"][0]["problem"], "fileFailed", "{report}");
    assert_eq!(output.status.code(), Some(2), "{report}");
}

#[test]
fn a_file_that_borrows_an_import_keeps_the_errors_that_are_its_own() {
    let app = "syntax = \"proto3\";\npackage app;\nimport \"deep/Money.proto\";\nmessage App {\n  deep.Money one = 1;\n  deep.Money two = 1;\n  Nope three = 3;\n  int64 four = 0;\n}\n";
    let (_dir, root) = project(&[("app/a.proto", app), ("base/deep/Money.proto", MONEY)]);
    let report = lint(&root, ".");
    let mut lines = report.of(COMPILE);
    lines.dedup();
    assert_eq!(
        lines,
        ["app/a.proto:6", "app/a.proto:8"],
        "{:?}",
        report.found
    );
    assert_eq!(report.failed.len(), 1, "{:?}", report.failed);
    assert!(
        report.failed[0].contains("line 7 has an error: cannot find `Nope`"),
        "{:?}",
        report.failed
    );
    assert_eq!(report.code, Some(1));
}
