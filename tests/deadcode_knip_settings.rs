use std::path::Path;
use std::process::Command;

const FILES: &[(&str, &str)] = &[
    (
        "package.json",
        "{\"name\":\"app\",\"private\":true,\"main\":\"src/index.ts\"}\n",
    ),
    (
        "src/index.ts",
        "import { used } from './shapes';\n\nconsole.log(used);\n",
    ),
    (
        "src/shapes.ts",
        "export const used = 1;\n\nexport interface Shape {\n  a: string;\n}\n\nexport const other = 2;\n\nexport const shape: Shape = { a: String(other) };\n\nconsole.log(shape);\n",
    ),
    ("src/old/a.ts", "export const a = 1;\n"),
    ("src/new/b.ts", "export const b = 1;\n"),
];

fn names(report: &str, kinds: &[&str]) -> Vec<String> {
    let report: serde_json::Value = serde_json::from_str(report).unwrap();
    let issues = report
        .pointer("/js/issues")
        .unwrap_or_else(|| &report["issues"]);
    let mut found: Vec<String> = issues
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|issue| kinds.iter().filter_map(|kind| issue[*kind].as_array()))
        .flatten()
        .map(|item| item["name"].as_str().unwrap().to_owned())
        .collect();
    found.sort();
    found.dedup();
    found
}

fn run(dir: &Path, config: &str) -> (Vec<String>, Vec<String>) {
    for (rel, text) in FILES {
        let path = dir.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    std::fs::write(dir.join("knip.json"), config).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["deadcode", "--reporter", "json"])
        .current_dir(dir)
        .output()
        .unwrap();
    let warnings = String::from_utf8_lossy(&output.stderr)
        .lines()
        .filter_map(|line| line.strip_prefix("warning: ").map(str::to_owned))
        .collect();
    let kinds = ["files", "exports"];
    let found = names(&String::from_utf8(output.stdout).unwrap(), &kinds);
    if let Some(knip) = std::env::var_os("RASP_PARITY_KNIP") {
        let output = Command::new(knip)
            .args(["--reporter", "json", "--no-exit-code"])
            .current_dir(dir)
            .output()
            .unwrap();
        let official = names(&String::from_utf8(output.stdout).unwrap(), &kinds);
        assert_eq!(found, official, "{config}");
    }
    (found, warnings)
}

#[test]
fn files_and_exports_that_the_config_ignores_are_left_out() {
    for (config, expected) in [
        ("{}", vec!["other", "shape", "src/new/b.ts", "src/old/a.ts"]),
        (
            r#"{"ignoreFiles":["src/old/**"]}"#,
            vec!["other", "shape", "src/new/b.ts"],
        ),
        (
            r#"{"ignoreExportsUsedInFile":true}"#,
            vec!["src/new/b.ts", "src/old/a.ts"],
        ),
        (
            r#"{"ignoreExportsUsedInFile":{"variable":true}}"#,
            vec!["other", "shape", "src/new/b.ts", "src/old/a.ts"],
        ),
        (
            r#"{"ignoreExportsUsedInFile":{"function":true}}"#,
            vec!["other", "shape", "src/new/b.ts", "src/old/a.ts"],
        ),
        (
            r#"{"ignoreIssues":{"src/sh*.ts":["exports"]},"workspaces":{".":{"ignoreFiles":["src/new/**"]}}}"#,
            vec!["src/old/a.ts"],
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (found, warnings) = run(dir.path(), config);
        assert_eq!(found, expected, "{config}");
        assert!(warnings.is_empty(), "{config}: {warnings:?}");
    }
}

#[test]
fn a_setting_that_rasp_does_not_read_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let config = r#"{"tags":["-internal"],"vite":true,"$schema":"a","ignore":[]}"#;
    let (_, warnings) = run(dir.path(), config);
    assert_eq!(
        warnings,
        ["knip.json sets `tags`, which rasp does not read"]
    );
    let config = r#"{"workspaces":{".":{"ignoreIssues":{"src/sh*.ts":["exports"]}}}}"#;
    let (found, warnings) = run(dir.path(), config);
    assert_eq!(found, ["other", "shape", "src/new/b.ts", "src/old/a.ts"]);
    assert_eq!(
        warnings,
        [
            "knip.json sets `ignoreIssues` in the workspace `.`, which knip does not read; set it at the top instead"
        ]
    );
    std::fs::remove_file(dir.path().join("knip.json")).unwrap();
    std::fs::write(
        dir.path().join("knip.ts"),
        "export default await load('./shared');\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("deadcode")
        .current_dir(dir.path())
        .output()
        .unwrap();
    let shown = String::from_utf8_lossy(&output.stderr);
    assert!(
        shown.contains("warning: knip.ts is not a plain object"),
        "{shown}"
    );
}
