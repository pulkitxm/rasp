use std::collections::BTreeSet;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use super::build_blocks::{blocks_where, parts, without_comments, without_strings};
use super::build_options::{is_elsewhere, set_in, settings, statements};
use super::spotless::named_in_tags;
use super::spotless_ktlint::{in_kotlin_tag, is_followed, settings as settings_of_step};

const FOR_ALL_FILES: &[&str] = &[
    "additionalEditorconfig",
    "additionalEditorconfigFile",
    "android",
    "baseline",
    "customRuleSets",
    "disabledRules",
    "editorConfigOverride",
    "editorConfigPath",
    "enableExperimentalRules",
    "exclude",
    "include",
    "setEditorConfigPath",
    "userData",
];

fn compile(pattern: &str) -> Regex {
    #[expect(clippy::expect_used, reason = "every pattern is a literal")]
    Regex::new(pattern).expect("the pattern is valid")
}

static NAME: LazyLock<Regex> = LazyLock::new(|| compile("[A-Za-z]+"));
static PLUGIN_BLOCK: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r"(?:^|[\s.(])(?:ktlint(?:\.\w+)*|kotlinter)\s*$|\b(?:Ktlint|Kotlinter)Extension\b|\b(?:BaseKtLintCheck|Lint|Format)Task\b",
    )
});
static NAMES: LazyLock<String> = LazyLock::new(|| FOR_ALL_FILES.join("|"));
static SETTINGS: LazyLock<Regex> = LazyLock::new(|| settings(&NAMES));
static STATEMENTS: LazyLock<Regex> = LazyLock::new(|| statements("(?:ktlint|kotlinter)", &NAMES));
static KOTLIN_BLOCK: LazyLock<Regex> = LazyLock::new(|| {
    compile(r"(?:^|[\s.(])kotlin(?:Gradle)?\s*(?:\(\s*\)\s*)?$|\bKotlinExtension\b")
});
static SCRIPTS: LazyLock<Regex> = LazyLock::new(|| compile(r"\bkotlinScriptAdditionalPaths\b"));
static KTLINT_STEP: LazyLock<Regex> =
    LazyLock::new(|| compile(r#"\bktlint(?:\s*\(|[ \t]+["'])|<ktlint\b"#));
static KOTLIN_TAG: LazyLock<Regex> = LazyLock::new(|| compile("(?s)<kotlin>.*?</kotlin>"));

fn of_all(text: &str) -> BTreeSet<String> {
    let text = without_strings(text);
    let names: BTreeSet<&str> = NAME.find_iter(&text).map(|name| name.as_str()).collect();
    FOR_ALL_FILES
        .iter()
        .filter(|name| names.contains(**name))
        .map(|name| (*name).to_owned())
        .collect()
}

pub(super) fn unread(script: &Path, text: &str, is_pom: bool) -> BTreeSet<String> {
    if !text.contains("ktlint") && !text.contains("kotlinter") {
        return BTreeSet::new();
    }
    if is_pom {
        return KOTLIN_TAG
            .find_iter(text)
            .map(|block| block.as_str())
            .filter(|block| KTLINT_STEP.is_match(block))
            .flat_map(|block| {
                let settings = in_kotlin_tag(block);
                let mut names = in_tags(block);
                names.retain(|name| {
                    settings.unread.contains(name) || !is_followed(name, block, &settings)
                });
                names
            })
            .collect();
    }
    let text = without_comments(text);
    let mut names = BTreeSet::new();
    for (headers, text) in parts(&text) {
        let is_other = |header: &String| is_elsewhere(header) || SCRIPTS.is_match(header);
        if headers.iter().any(is_other) {
            continue;
        }
        let plain = without_strings(&text);
        let is_own = headers.iter().any(|header| PLUGIN_BLOCK.is_match(header));
        let mut set = set_in(&text, &plain, &STATEMENTS);
        if is_own {
            set.extend(set_in(&text, &plain, &SETTINGS));
        }
        let is_default = |name: &str, value: &str| {
            value == "false" && matches!(name, "android" | "enableExperimentalRules")
        };
        let set = set
            .into_iter()
            .filter(|(name, value)| !is_default(name, value));
        names.extend(set.map(|(name, _)| name.to_owned()));
    }
    let (blocks, _) = blocks_where(&text, |header| KOTLIN_BLOCK.is_match(header));
    for block in blocks
        .iter()
        .filter(|block| KTLINT_STEP.is_match(&block.text))
    {
        let settings = settings_of_step(&block.text, (script, &text));
        let mut set = of_all(&block.text);
        set.extend(settings.names());
        set.retain(|name| !is_followed(name, &block.text, &settings));
        names.extend(set);
    }
    names
}

fn in_tags(block: &str) -> BTreeSet<String> {
    let mut found = named_in_tags(block);
    for name in [
        "editorConfigOverride",
        "editorConfigPath",
        "excludes",
        "includes",
    ] {
        if block.contains(&format!("<{name}>")) {
            _ = found.insert(name.to_owned());
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::unread;

    #[test]
    fn settings_for_ktlint_are_found_in_every_kind_of_build() {
        for (text, is_pom, expected) in [
            (
                "ktlint { version = '1.0'; filter { exclude('**/gen/**') } }",
                false,
                "exclude",
            ),
            (
                "configure<org.jlleitschuh.gradle.ktlint.KtlintExtension> { android.set(true) }",
                false,
                "android",
            ),
            (
                "spotless { kotlin { target files; ktlint().editorConfigOverride(rules()) } }",
                false,
                "editorConfigOverride target",
            ),
            (
                "spotless { kotlin { target 'src/**'; ktlint().editorConfigOverride([a: 1]) } }",
                false,
                "",
            ),
            (
                "spotless { kotlin { ktlint().editorConfigOverride([ktlint_code_style: 'google']) } }",
                false,
                "editorConfigOverride",
            ),
            (
                "spotless { kotlin { ktlint('0.44.0').userData(['android': 'true']) } }",
                false,
                "userData",
            ),
            (
                "spotless { kotlin { ktlint('1.0') } java { target 'x' } }",
                false,
                "",
            ),
            (
                "spotless { kotlin { ktfmt(); target 'x' } }\nplugins { id 'ktlint' }",
                false,
                "",
            ),
            (
                "ktlint {\n  android.set(false)\n  enableExperimentalRules = false\n  kotlinScriptAdditionalPaths { include(fileTree('x')) }\n}\nconfigurations { ktlint { exclude(group: 'x') } }",
                false,
                "",
            ),
            (
                "ktlint.filter { exclude('**/gen/**') }\nktlint.android.set(true)\ntasks.withType<BaseKtLintCheckTask>() { include('x') }",
                false,
                "android exclude include",
            ),
            (
                "dependencies { ktlint 'x' }\n// ktlint { android = true }",
                false,
                "",
            ),
            (
                "<kotlin><excludes><exclude>a</exclude></excludes><ktlint><editorConfigOverride><android>true</android></editorConfigOverride></ktlint></kotlin>",
                true,
                "",
            ),
            (
                "<kotlin><includes><include>${sources}/**</include></includes><ktlint><editorConfigPath>a</editorConfigPath><editorConfigOverride><android>${mode}</android></editorConfigOverride></ktlint></kotlin>",
                true,
                "editorConfigOverride editorConfigPath includes",
            ),
        ] {
            let found: Vec<String> = unread(Path::new("build.gradle"), text, is_pom)
                .into_iter()
                .collect();
            assert_eq!(found.join(" "), expected, "{text}");
        }
    }
}
