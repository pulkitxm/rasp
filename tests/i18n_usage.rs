use std::process::Command;

use serde_json::{Value, json};

fn check(package: &str, catalog: &Value, files: &[(&str, &str)]) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("locales")).unwrap();
    std::fs::write(dir.path().join("package.json"), package).unwrap();
    std::fs::write(dir.path().join("locales/en.json"), catalog.to_string()).unwrap();
    for (name, text) in files {
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["i18n", "check", "--format", "json"])
        .current_dir(dir.path())
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let found = report["diagnostics"].as_array().unwrap().iter();
    found
        .map(|one| {
            let part = |name: &str| one[name].as_str().unwrap_or_default().to_owned();
            format!(
                "{}: {}",
                part("rule").trim_start_matches("i18n/"),
                part("message")
            )
        })
        .collect()
}

#[test]
fn a_key_with_an_escape_is_used_by_a_template() {
    let keys = [
        "risk \u{2014} care",
        "one \u{1f600} two",
        "a\u{e9}b c",
        "first\nsecond",
        "it's \"so\" \\ so",
        "back \\d slash",
    ];
    let mut catalog: Value = keys
        .iter()
        .map(|key| ((*key).to_owned(), json!("x")))
        .collect();
    catalog["left over"] = json!("x");
    for (package, name, template) in [
        (
            r#"{"dependencies":{"svelte-i18n":"4"}}"#,
            "A.svelte",
            r#"<p title={$_("risk \u2014 care")}>{$_("one \ud83d\ude00 two")}{$_('a\xe9b c')}{$_("first\nsecond")}{$_('it\'s \"so\" \\ so')}{$_("back \\d slash")}</p>"#,
        ),
        (
            r#"{"dependencies":{"vue-i18n":"9"}}"#,
            "A.vue",
            r#"<template><p :title="$t('risk \u{2014} care')">{{ $t('one \u{1F600} two') }}{{ $t('a\u{e9}b c') }}{{ $t('first\nsecond') }}{{ $t('it\'s \u0022so\u0022 \\ so') }}{{ $t('back \\d slash') }}</p></template>"#,
        ),
    ] {
        let found = check(package, &catalog, &[(name, template)]);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(
            found[0].starts_with("unused-key: ") && found[0].contains("left over"),
            "{found:#?}"
        );
    }
}
