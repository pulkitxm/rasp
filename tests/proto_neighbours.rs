use std::path::Path;
use std::process::Command;

const GOOD: &str = "syntax = \"proto3\";\npackage x;\nmessage Good { string A = 1; }\n";
const BROKEN: &str = "syntax = \"proto3\";\npackage x;\nimport \"missing.proto\";\nmessage Broken { string A = 1; }\n";
const USES: &str = "syntax = \"proto3\";\npackage x;\nimport \"x/broken.proto\";\nmessage Uses { string A = 1; }\n";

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
    assert!(failed.is_empty(), "{failed:?}");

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
    assert_eq!(failed.len(), 1, "{failed:?}");
    let (_, failed) = lint(root, &["src/main/proto/x/uses.proto"]);
    assert!(failed[0].contains("has an error in line 4"), "{failed:?}");
}
