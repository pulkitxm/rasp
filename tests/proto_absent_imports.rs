use std::path::Path;
use std::process::Command;

struct Report {
    code: Option<i32>,
    found: Vec<String>,
    failed: usize,
    skipped: Vec<String>,
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::write(dir.path().join("pom.xml"), "<project/>\n").unwrap();
    for (name, text) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn lint(root: &Path, args: &[&str]) -> Report {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json"])
        .args(args)
        .env("RASP_CACHE_DIR", root.join(".git/cache"))
        .env_remove("GITHUB_ACTIONS")
        .current_dir(root)
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&output.stderr)));
    let lines = |list: &str, line: fn(&serde_json::Value) -> String| {
        let mut lines: Vec<String> = report[list].as_array().unwrap().iter().map(line).collect();
        lines.sort();
        lines
    };
    Report {
        code: output.status.code(),
        found: lines("diagnostics", |found| {
            let (path, rule) = (found["path"].as_str(), found["rule"].as_str());
            format!("{}:{} {}", path.unwrap(), found["line"], rule.unwrap())
        }),
        failed: report["failed"].as_array().unwrap().len(),
        skipped: lines("skipped", |file| {
            let (path, reason) = (file["path"].as_str(), file["reason"].as_str());
            format!("{}: {}", path.unwrap(), reason.unwrap())
        }),
    }
}

const ORDER: &str = "syntax = \"proto3\";
package shop.v1;
import \"money/v1/money.proto\";
message Order {
  money.v1.Money BadName = 1 [(money.v1.rule).min = 1];
  Unknown other = 2;
  option (money.v1.table) = \"orders\";
}
";

fn waits(file: &str, line: usize, import: &str) -> String {
    format!(
        "{file}: waiting for an import that its build adds (line {line} imports {import}, which is not in the project)"
    )
}

#[test]
fn a_file_without_an_import_is_checked_and_the_import_is_named() {
    let dir = project(&[("shop/v1/order.proto", ORDER)]);
    for args in [
        &["."][..],
        &["."],
        &["shop/v1/order.proto"],
        &["--no-cache", "."],
    ] {
        let report = lint(dir.path(), args);
        assert_eq!(
            report.found,
            ["shop/v1/order.proto:5 buf/FIELD_LOWER_SNAKE_CASE"],
            "{args:?}"
        );
        assert_eq!(
            report.skipped,
            [waits("shop/v1/order.proto", 3, "money/v1/money.proto")],
            "{args:?}"
        );
        assert_eq!((report.code, report.failed), (Some(1), 0), "{args:?}");
    }
}

#[test]
fn a_file_with_nothing_wrong_but_a_missing_import_passes_and_is_named() {
    let clean = ORDER.replace("BadName", "good_name");
    let dir = project(&[("shop/v1/order.proto", &clean)]);
    let report = lint(dir.path(), &["."]);
    assert_eq!(report.found, Vec::<String>::new());
    assert_eq!(
        report.skipped,
        [waits("shop/v1/order.proto", 3, "money/v1/money.proto")]
    );
    assert_eq!((report.code, report.failed), (Some(0), 0));
}

#[test]
fn an_error_that_no_import_can_explain_is_reported_beside_the_missing_one() {
    let wrong = ORDER.replace("Unknown other = 2", "string other = 1");
    let dir = project(&[("shop/v1/order.proto", &wrong)]);
    let report = lint(dir.path(), &["."]);
    assert!(
        report
            .found
            .contains(&"shop/v1/order.proto:6 buf/COMPILE".to_owned()),
        "{:?}",
        report.found
    );
    assert_eq!(report.skipped.len(), 1, "{:?}", report.skipped);
    assert_eq!((report.code, report.failed), (Some(1), 0));
}

#[test]
fn a_name_is_an_error_only_when_the_missing_import_cannot_bring_it() {
    let shared = "syntax = \"proto3\";\npackage shop.v1;\nimport \"money/v1/money.proto\";\nmessage Shared { money.v1.Money price = 1; }\n";
    let user = "syntax = \"proto3\";\npackage shop.v1;\nimport \"shop/v1/shared.proto\";\nmessage User { Gone gone = 1; }\n";
    for (kind, is_wrong) in [("import", true), ("import public", false)] {
        let shared = shared.replace("import", kind);
        let dir = project(&[
            ("shop/v1/shared.proto", &shared),
            ("shop/v1/user.proto", user),
        ]);
        let report = lint(dir.path(), &["."]);
        let wrong = "shop/v1/user.proto:4 buf/COMPILE".to_owned();
        assert_eq!(report.found.contains(&wrong), is_wrong, "{kind}");
        assert_eq!(
            report.skipped,
            [
                waits("shop/v1/shared.proto", 3, "money/v1/money.proto"),
                "shop/v1/user.proto: waiting for an import that its build adds (it needs shop/v1/shared.proto, where line 3 imports money/v1/money.proto, which is not in the project)".to_owned(),
            ],
            "{kind}"
        );
    }
}
