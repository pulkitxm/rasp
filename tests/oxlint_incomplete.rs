use std::path::{Path, PathBuf};
use std::process::{Command, Output};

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

fn lint(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("lint")
        .args(args)
        .current_dir(root)
        .env("RASP_NO_CACHE", "1")
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("OXLINT_TSGOLINT_PATH")
        .output()
        .unwrap()
}

fn report(root: &Path, args: &[&str]) -> (Option<i32>, Vec<String>, Vec<String>) {
    let output = lint(root, &[&["--output-format", "json"], args].concat());
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|_| {
        panic!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    });
    let texts = |list: &str, key: &str| {
        report[list].as_array().map_or_default(|items| {
            items
                .iter()
                .map(|item| item[key].as_str().unwrap().to_owned())
                .collect::<Vec<String>>()
        })
    };
    (
        output.status.code(),
        texts("diagnostics", "rule"),
        texts("failed", "message"),
    )
}

const TYPED: &str = "{\n  \"options\": { \"typeAware\": true },\n  \"plugins\": [\"typescript\"],\n  \"categories\": { \"correctness\": \"off\" },\n  \"rules\": { \"eqeqeq\": \"error\", \"typescript/no-floating-promises\": \"error\", \"typescript/await-thenable\": \"error\" }\n}\n";

const SOURCE: &str = "// oxlint-disable-next-line typescript/no-floating-promises\nfetch(\"/\");\nexport const same = (a: number, b: number): boolean => a == b;\n";

const LEFT_OUT: &str =
    "the project's `oxlint-tsgolint` or `tsrs` package is not installed. Every other rule ran.";

#[test]
fn rules_without_types_run_when_the_type_aware_linter_is_not_installed() {
    let (_dir, root) = project(&[
        (".oxlintrc.json", TYPED),
        ("index.ts", SOURCE),
        ("tool.py", "import os\n"),
    ]);
    let (code, rules, failed) = report(&root, &["."]);
    assert_eq!(rules, ["oxlint/eslint/eqeqeq", "ruff/F401"], "{failed:?}");
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert!(
        failed[0].contains(&format!("oxlint left out 2 type-aware rules: {LEFT_OUT}")),
        "{failed:?}"
    );
    assert_eq!(code, Some(2));
    let repair = "For typescript/await-thenable and typescript/no-floating-promises, add `oxlint-tsgolint` to the devDependencies, install it and run `rasp lint` again.";
    assert!(failed[0].ends_with(repair), "{failed:?}");

    let output = lint(&root, &["index.ts"]);
    let text = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    assert!(text.contains("eqeqeq"), "{text}");
    assert!(text.contains(LEFT_OUT), "{text}");
    assert!(!text.contains("could not run"), "{text}");
    assert_ne!(output.status.code(), Some(0), "{text}");
}

#[test]
fn a_nested_config_counts_only_when_its_rules_need_types() {
    let root_config = "{\"options\":{\"typeAware\":true},\"categories\":{\"correctness\":\"off\"},\"rules\":{\"eqeqeq\":\"error\"}}";
    for (nested, incomplete) in [
        ("\"no-debugger\": \"error\"", false),
        ("\"typescript/await-thenable\": \"error\"", true),
    ] {
        let nested = format!(
            "{{\"plugins\":[\"typescript\"],\"categories\":{{\"correctness\":\"off\"}},\"rules\":{{{nested}}}}}"
        );
        let (_dir, root) = project(&[
            (".oxlintrc.json", root_config),
            ("a.ts", "export const a = 1;\n"),
            ("pkg/.oxlintrc.json", &nested),
            ("pkg/b.ts", "export const b = 1;\n"),
        ]);
        let (code, _, failed) = report(&root, &["."]);
        assert_eq!(!failed.is_empty(), incomplete, "{failed:?}");
        assert_eq!(code, Some(if incomplete { 2 } else { 0 }));
    }
}

#[test]
fn an_override_that_adds_a_plugin_counts_when_the_plugin_brings_type_aware_rules() {
    let nested = |rules: &str| {
        format!(
            "{{\"plugins\":[\"import\"],\"overrides\":[{{\"files\":[\"**/*.ts\"],\"plugins\":[{rules}]}}]}}"
        )
    };
    for (plugin, incomplete) in [("\"typescript\"", true), ("\"unicorn\"", false)] {
        let config = nested(plugin);
        let (_dir, root) = project(&[
            (
                ".oxlintrc.json",
                "{\"options\":{\"typeAware\":true},\"plugins\":[],\"categories\":{\"correctness\":\"off\"}}",
            ),
            ("a.js", "export const a = 1;\n"),
            ("pkg/.oxlintrc.json", &config),
            ("pkg/b.ts", "export const b = 1;\n"),
        ]);
        let (code, _, failed) = report(&root, &["."]);
        assert_eq!(!failed.is_empty(), incomplete, "{failed:?}");
        assert_eq!(code, Some(if incomplete { 2 } else { 0 }));
    }
}

#[test]
fn a_config_whose_rules_need_no_types_is_complete_without_the_type_aware_linter() {
    let untyped = TYPED
        .replace(", \"typescript/no-floating-promises\": \"error\"", "")
        .replace(", \"typescript/await-thenable\": \"error\"", "");
    let (_dir, root) = project(&[(".oxlintrc.json", &untyped), ("index.ts", SOURCE)]);
    let (code, rules, failed) = report(&root, &["index.ts"]);
    assert_eq!(rules, ["oxlint/eslint/eqeqeq"]);
    assert_eq!(failed, Vec::<String>::new());
    assert_eq!(code, Some(1));
}

#[test]
fn a_type_check_that_did_not_run_is_named_without_rules_that_need_none() {
    let config = "{\"options\":{\"typeAware\":true,\"typeCheck\":true},\"categories\":{\"correctness\":\"off\"},\"rules\":{\"eqeqeq\":\"error\"}}";
    let (_dir, root) = project(&[(".oxlintrc.json", config), ("index.ts", SOURCE)]);
    let (_, rules, failed) = report(&root, &["index.ts"]);
    assert_eq!(rules, ["oxlint/eslint/eqeqeq"]);
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert!(
        failed[0].contains(&format!("oxlint left out the type check: {LEFT_OUT}")),
        "{failed:?}"
    );
}

#[test]
fn a_disable_comment_of_a_rule_that_did_not_run_is_not_called_unused() {
    let reported = TYPED.replace(
        "\"typeAware\": true",
        "\"typeAware\": true, \"reportUnusedDisableDirectives\": \"error\"",
    );
    let (_dir, root) = project(&[(".oxlintrc.json", &reported), ("index.ts", SOURCE)]);
    let (_, rules, failed) = report(&root, &["index.ts"]);
    assert_eq!(rules, ["oxlint/eslint/eqeqeq"]);
    assert!(
        failed
            .iter()
            .any(|message| message.contains("and the report of unused disable comments")),
        "{failed:?}"
    );
}

const SUPPRESSIONS: &str = "{\n  \"index.ts\": {\n    \"typescript/no-floating-promises\": {\n      \"count\": 1\n    }\n  }\n}\n";

#[test]
fn a_fix_keeps_the_suppressions_of_rules_that_did_not_run() {
    let (_dir, root) = project(&[
        (".oxlintrc.json", TYPED),
        ("oxlint-suppressions.json", SUPPRESSIONS),
        ("index.ts", SOURCE),
    ]);
    let output = lint(&root, &["--fix", "index.ts"]);
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(!text.contains("do not occur anymore"), "{text}");
    let kept = std::fs::read_to_string(root.join("oxlint-suppressions.json")).unwrap();
    assert_eq!(kept, SUPPRESSIONS);
}

fn runtime() -> bool {
    let found = Command::new("node")
        .args([
            "-e",
            "process.exit(typeof require('node:module').registerHooks === 'function' ? 0 : 1)",
        ])
        .status()
        .is_ok_and(|status| status.success());
    assert!(
        found || std::env::var_os("CI").is_none(),
        "node with module.registerHooks must be on PATH in CI"
    );
    found
}

const PRESET: &str = "import { defineConfig } from \"oxlint\";\nexport default defineConfig({ categories: { correctness: \"off\" }, rules: { eqeqeq: \"error\" } });\n";

#[test]
fn a_config_from_a_package_of_the_workspace_loads_before_an_install() {
    if !runtime() {
        return;
    }
    let sources = [
        (
            "{\"name\":\"@shop/lint\",\"type\":\"module\",\"exports\":{\"./base\":\"./src/base.ts\"}}",
            "@shop/lint/base",
        ),
        (
            "{\"name\":\"@shop/lint\",\"type\":\"module\"}",
            "@shop/lint/src/base.ts",
        ),
        (
            "{\"name\":\"@shop/lint\",\"type\":\"module\",\"main\":\"src/base.ts\"}",
            "@shop/lint",
        ),
        (
            "{\"name\":\"@shop/lint\",\"type\":\"module\",\"module\":\"dist/no.js\",\"main\":\"src/base.ts\"}",
            "@shop/lint",
        ),
    ];
    for (manifest, import) in sources {
        let config = format!("import preset from \"{import}\";\nexport default preset;\n");
        let (_dir, root) = project(&[
            ("pnpm-workspace.yaml", "packages:\n  - \"packages/*\"\n"),
            ("package.json", "{\"name\":\"shop\",\"private\":true}"),
            ("packages/lint/package.json", manifest),
            ("packages/lint/src/base.ts", PRESET),
            ("packages/web/package.json", "{\"name\":\"web\"}"),
            ("packages/web/oxlint.config.ts", &config),
            ("packages/web/index.ts", SOURCE),
        ]);
        let (code, rules, failed) = report(&root, &["packages/web/index.ts"]);
        assert_eq!(failed, Vec::<String>::new(), "{import}");
        assert_eq!(rules, ["oxlint/eslint/eqeqeq"], "{import}");
        assert_eq!(code, Some(1), "{import}");
    }
}

const WHOLE_RUN: &str = "{\n  \"options\": { \"typeAware\": true, \"denyWarnings\": true },\n  \"categories\": { \"correctness\": \"off\" },\n  \"rules\": { \"eqeqeq\": \"error\" }\n}\n";

const LOOSE: &str = "export const same = (a, b) => a == b;\n";

#[test]
fn a_config_with_none_above_it_may_hold_options_of_a_whole_run() {
    let (_dir, root) = project(&[
        ("clients/.oxlintrc.json", WHOLE_RUN),
        ("clients/web/index.js", LOOSE),
        (
            "docs/.oxlintrc.json",
            "{ \"rules\": { \"no-var\": \"error\" } }\n",
        ),
        ("docs/index.js", "export var total = 1;\n"),
    ]);
    let (code, rules, failed) = report(&root, &["."]);
    assert_eq!(
        rules,
        ["oxlint/eslint/eqeqeq", "oxlint/eslint/no-var"],
        "{failed:?}"
    );
    assert_eq!(code, Some(2), "{failed:?}");
    let told = "`typeAware`, `denyWarnings` only count in a run that starts in its folder";
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert!(
        failed[0].contains("clients/.oxlintrc.json") && failed[0].contains(told),
        "{failed:?}"
    );
}

#[test]
fn a_folder_is_only_complete_when_no_option_it_leaves_out_is_stricter() {
    for (options, is_complete) in [
        ("\"typeAware\": true", false),
        ("\"typeCheck\": true", false),
        ("\"denyWarnings\": true", false),
        ("\"maxWarnings\": 3", false),
        ("\"reportUnusedDisableDirectives\": \"warn\"", false),
        ("\"respectEslintDisableDirectives\": false", false),
        ("\"typeAware\": false, \"denyWarnings\": false", true),
        ("\"reportUnusedDisableDirectives\": \"off\"", true),
        ("\"respectEslintDisableDirectives\": true", true),
    ] {
        let config = format!("{{ \"options\": {{ {options} }} }}\n");
        let (_dir, root) = project(&[
            ("clients/.oxlintrc.json", &config),
            ("clients/index.js", "export const total = 1;\n"),
        ]);
        let output = lint(&root, &["."]);
        let said = String::from_utf8_lossy(&[output.stdout, output.stderr].concat()).into_owned();
        assert!(
            said.contains(" in a run that starts in its folder"),
            "{options}: {said}"
        );
        let code = if is_complete { 0 } else { 2 };
        assert_eq!(output.status.code(), Some(code), "{options}: {said}");
        assert!(said.contains("Linted 1 file in"), "{options}: {said}");
        let named = lint(&root, &["clients/index.js"]);
        assert_eq!(named.status.code(), Some(code), "{options}: {named:?}");
    }
}

#[test]
fn a_config_below_another_one_may_not_hold_options_of_a_whole_run() {
    for above in [".oxlintrc.json", "clients/.oxlintrc.json"] {
        let (_dir, root) = project(&[
            (above, "{ \"rules\": { \"no-var\": \"error\" } }\n"),
            ("clients/web/.oxlintrc.json", WHOLE_RUN),
            ("clients/web/index.js", LOOSE),
        ]);
        let (_, _, failed) = report(&root, &["."]);
        assert_eq!(failed.len(), 1, "{above}: {failed:?}");
        assert!(
            failed[0].contains("only supported in the root config"),
            "{above}: {failed:?}"
        );
    }
}
