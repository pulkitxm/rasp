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

fn fixed(config: &str) -> (Option<i32>, String, Vec<&'static str>) {
    fixed_beside(config, None)
}

fn fixed_beside(config: &str, own: Option<&str>) -> (Option<i32>, String, Vec<&'static str>) {
    const JOBS: [&str; 2] = ["jobs/a.js", "src/unused.js"];
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("jobs")).unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    for (name, text) in [
        ("package.json", "{\"name\":\"app\",\"private\":true}\n"),
        ("src/index.js", "console.log(1);\n"),
        ("src/unused.js", "console.log(2);\n"),
        ("jobs/a.js", "console.log(3);\n"),
        ("list.js", "export const jobs = ['jobs/*.js'];\n"),
        ("knip.ts", config),
    ] {
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    if let Some(own) = own {
        std::fs::write(dir.path().join("rasp.toml"), own).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["deadcode", "--fix", "--allow-remove-files"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    let left = JOBS
        .into_iter()
        .filter(|name| dir.path().join(name).is_file());
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
        left.collect(),
    )
}

#[test]
fn settings_that_are_read_in_part_remove_nothing() {
    for (config, part) in [
        (
            "import { jobs } from './list.js';\nexport default { entry: ['src/index.js', ...jobs], project: ['src/**', 'jobs/**'] };\n",
            "all of `entry` in knip.ts",
        ),
        (
            "export default { entry: ['src/index.js', ...['a'].map((name) => `jobs/${name}.js`)] };\n",
            "all of `entry` in knip.ts",
        ),
        (
            "const config = { entry: ['src/index.js'] };\nconfig.entry.push('jobs/*.js');\nexport default config;\n",
            "all of what a statement changes in knip.ts",
        ),
        (
            "const key = 'entry';\nexport default { [key]: ['src/index.js', 'jobs/*.js'] };\n",
            "all of a computed name in knip.ts",
        ),
        ("export default await load('./shared');\n", "knip.ts"),
    ] {
        let (code, said, left) = fixed(config);
        assert_eq!(code, Some(2), "{config}{said}");
        assert!(
            said.contains(&format!("because rasp cannot work out {part}")),
            "{config}{said}"
        );
        assert_eq!(left, ["jobs/a.js", "src/unused.js"], "{config}{said}");
    }
}

#[test]
fn settings_that_are_read_in_full_remove_unused_files() {
    for config in [
        "const jobs = ['jobs/*.js'];\nexport default { entry: ['src/index.js', ...jobs], project: ['src/**', 'jobs/**'] };\n",
        "export default { entry: ['src/index.js', 'jobs/*.js'], compilers: { css: (text: string) => text } };\n",
    ] {
        let (code, said, left) = fixed(config);
        assert_ne!(code, Some(2), "{config}{said}");
        assert_eq!(left, ["jobs/a.js"], "{config}{said}");
    }
}

#[test]
fn a_table_beside_settings_that_are_read_in_part_removes_nothing() {
    let own = "[deadcode]\nentry = [\"src/index.js\"]\nproject = [\"src/**\", \"jobs/**\"]\n";
    let config = "import { jobs } from './list.js';\nexport default { entry: ['src/index.js', ...jobs], project: ['src/**', 'jobs/**'] };\n";
    let (code, said, left) = fixed_beside(config, Some(own));
    assert_eq!(code, Some(2), "{said}");
    assert!(
        said.contains("because rasp cannot work out all of `entry` in knip.ts; delete that file"),
        "{said}"
    );
    assert_eq!(left, ["jobs/a.js", "src/unused.js"], "{said}");
}

#[test]
fn a_table_beside_settings_that_are_read_in_full_removes_unused_files() {
    let own = "[deadcode]\nentry = [\"src/index.js\", \"jobs/*.js\"]\n";
    let config = "export default { entry: ['src/index.js', 'jobs/*.js'] };\n";
    let (code, said, left) = fixed_beside(config, Some(own));
    assert_ne!(code, Some(2), "{said}");
    assert_eq!(left, ["jobs/a.js"], "{said}");
}
