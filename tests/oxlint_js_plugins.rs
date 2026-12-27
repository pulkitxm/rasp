use std::path::Path;
use std::process::{Command, Output};

const PLUGIN: &str = "export default { meta: { name: 'plug' }, rules: {} };\n";
const NEEDED: &str = "// oxlint-disable-next-line plug/no-foo
export const foo = 1;
";

fn project(config: &str, source: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in [
        (".oxlintrc.json", config),
        ("plug.js", PLUGIN),
        ("a.js", source),
    ] {
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    dir
}

fn lint(root: &Path, args: &[&str]) -> (Option<i32>, String) {
    let output: Output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("lint")
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    (output.status.code(), text)
}

#[test]
fn rules_of_js_plugins_that_do_not_run_are_named() {
    let config = r#"{
        "jsPlugins": ["./plug.js"],
        "rules": { "plug/no-foo": "error", "plug/no-bar": "off", "eqeqeq": "error" },
        "overrides": [{ "files": ["a.js"], "rules": { "plug/no-baz": "warn" } }]
    }"#;
    let dir = project(config, "export const a = (b) => b == 1;\n");
    for args in [&["a.js"][..], &["."], &["--format", "json"]] {
        let (code, text) = lint(dir.path(), args);
        assert!(
            text.contains(
                "warning: oxlint left out 2 rules of `jsPlugins`, which rasp cannot run: plug/no-baz, plug/no-foo."
            ),
            "{text}"
        );
        assert!(text.contains("eqeqeq"), "{text}");
        assert_eq!(code, Some(1), "{text}");
    }
}

#[test]
fn a_js_plugin_without_rules_that_are_on_is_no_news() {
    let config = r#"{ "jsPlugins": ["./plug.js"], "rules": { "plug/no-foo": "off" } }"#;
    let dir = project(config, "export const a = 1;\n");
    let (code, text) = lint(dir.path(), &["a.js"]);
    assert!(!text.contains("jsPlugins"), "{text}");
    assert_eq!(code, Some(0), "{text}");
}

#[test]
fn a_disable_comment_for_a_rule_that_did_not_run_stays() {
    let config = r#"{
        "jsPlugins": ["./plug.js"],
        "options": { "reportUnusedDisableDirectives": "warn" },
        "rules": { "plug/no-foo": "error" }
    }"#;
    let dir = project(config, NEEDED);
    let (code, text) = lint(dir.path(), &["--fix", "a.js"]);
    assert!(!text.contains("Unused"), "{text}");
    assert_eq!(code, Some(0), "{text}");
    let left = std::fs::read_to_string(dir.path().join("a.js")).unwrap();
    assert_eq!(left, NEEDED);
}

#[test]
fn the_suppressions_of_rules_that_did_not_run_stay() {
    let suppressions = "{
  \"a.js\": {
    \"plug/no-foo\": {
      \"count\": 1
    }
  }
}
";
    let config = r#"{ "jsPlugins": ["./plug.js"], "rules": { "plug/no-foo": "error" } }"#;
    for (args, expected) in [
        (["--fix", "."], 0),
        (["--prune-suppressions", "."], 2),
        (["--suppress-all", "."], 2),
    ] {
        let dir = project(config, "export const foo = 1;\n");
        let file = dir.path().join("oxlint-suppressions.json");
        std::fs::write(&file, suppressions).unwrap();
        let (code, text) = lint(dir.path(), &args);
        assert_eq!(code, Some(expected), "{args:?} {text}");
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            suppressions,
            "{text}"
        );
    }
}

#[test]
fn a_rule_of_an_unknown_plugin_is_an_error() {
    for config in [
        r#"{ "rules": { "reactt/jsx-key": "error" } }"#,
        r#"{ "overrides": [{ "files": ["*.js"], "rules": { "reactt/jsx-key": "error" } }] }"#,
    ] {
        let dir = project(config, "export const a = 1;\n");
        let (code, text) = lint(dir.path(), &["a.js"]);
        assert!(text.contains("Plugin 'reactt' not found"), "{text}");
        assert_eq!(code, Some(2), "{text}");
    }
}

#[test]
fn the_name_of_a_rule_reaches_the_terminal_as_text() {
    let config = r#"{
        "jsPlugins": ["./plug.js"],
        "rules": { "plug/a\u001b[31mb\n::error::c": "error" }
    }"#;
    let dir = project(config, "export const a = 1;\n");
    let (code, text) = lint(dir.path(), &["a.js"]);
    assert!(text.contains(r"plug/a\u{1b}[31mb\n::error::c."), "{text}");
    assert!(!text.contains('\u{1b}'), "{text}");
    assert_eq!(code, Some(0), "{text}");
}

#[test]
fn the_place_of_a_project_does_not_decide_what_a_plugin_of_a_parent_does() {
    let parent = r#"{ "jsPlugins": ["../plug.js"], "rules": { "plug/no-foo": "error" } }"#;
    let child = r#"{ "rules": { "plug/no-bar": "error" } }"#;
    for _ in 0..12 {
        let dir = project("{}", "export const a = 1;\n");
        for (name, config) in [("b", parent), ("b/c", child)] {
            let folder = dir.path().join(name);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join(".oxlintrc.json"), config).unwrap();
            std::fs::write(folder.join("a.js"), "export const a = 1;\n").unwrap();
        }
        let (code, text) = lint(dir.path(), &["."]);
        assert!(text.contains("left out 2 rules"), "{text}");
        assert_eq!(code, Some(0), "{text}");
    }
}
