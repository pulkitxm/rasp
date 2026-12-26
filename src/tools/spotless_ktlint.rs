use std::path::Path;
use std::sync::LazyLock;

use regex::{Captures, Regex};

use super::build_blocks::{blocks_where, without_comments, without_strings};
use super::build_scripts::text_of;
use super::spotless::{Settings, every_target, in_extension, plugins_in};

pub(super) const OVERRIDE: &str = "editorConfigOverride";
pub(super) const KTFMT: &str = "ktfmt";
const KTLINT: &str = "ktlint";
const OWN_STEP: &str = "`addStep` of Spotless";
const DIKTAT: &str = "diktat";
const PRETTIER: &str = "Prettier";
pub(super) const OTHERS: &[&str] = &[OWN_STEP, DIKTAT, PRETTIER];
pub(super) const CODE_STYLE: &str = "ktlint_code_style";
const STYLES: &[&str] = &["android_studio", "intellij_idea", "ktlint_official"];
const EDITOR_CONFIG_PATH: &str = "setEditorConfigPath";

struct Unread;

pub(super) struct Step {
    pub(super) tool: &'static str,
    pub(super) is_for_scripts: bool,
    pub(super) around: Vec<String>,
    pub(super) settings: Settings,
}

fn compile(pattern: &str) -> Regex {
    #[expect(clippy::expect_used, reason = "every pattern is a literal")]
    Regex::new(pattern).expect("the pattern is valid")
}

static BLOCK: LazyLock<Regex> = LazyLock::new(|| {
    compile(r"(?:^|[\s.(])kotlin(?:Gradle)?\s*(?:\(\s*\)\s*)?$|\bKotlin(?:Gradle)?Extension\b")
});
static SCRIPTS: LazyLock<Regex> = LazyLock::new(|| compile(r"\bkotlinGradle\b|\bKotlinGradle"));
static SPOTLESS: LazyLock<Regex> = LazyLock::new(|| compile(r"\bspotless\b|SpotlessExtension"));
static KTLINT_STEP: LazyLock<Regex> = LazyLock::new(|| compile(r#"\bktlint(?:\s*\(|[ \t]+["'])"#));
static KTFMT_STEP: LazyLock<Regex> = LazyLock::new(|| compile(r#"\bktfmt(?:\s*\(|[ \t]+["'])"#));
static OWN_STEP_CALL: LazyLock<Regex> = LazyLock::new(|| compile(r"\baddStep\s*\("));
static DIKTAT_STEP: LazyLock<Regex> = LazyLock::new(|| compile(r#"\bdiktat(?:\s*\(|[ \t]+["'])"#));
static PRETTIER_STEP: LazyLock<Regex> =
    LazyLock::new(|| compile(r#"\bprettier(?:\s*\(|[ \t]+["'\[])"#));
static CONDITION: LazyLock<Regex> = LazyLock::new(|| compile(r"\b(?:if|when|switch)\b"));
static OVERRIDES: LazyLock<Regex> = LazyLock::new(|| compile(r"\beditorConfigOverride\b\s*"));
static NAME: LazyLock<Regex> = LazyLock::new(|| compile(r"^\s*([A-Za-z_]\w*)\s*,?\s*$"));
static ROOT_EDITOR_CONFIG: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r#"\bsetEditorConfigPath\s*\(\s*(?:(?:project\.)?rootProject\.file\s*\(\s*["']\.editorconfig["']\s*\)|["']\$(?:\{[\w.]*[rR]oot[\w.]*\}|rootDir)/\.editorconfig["'])\s*,?\s*\)"#,
    )
});
static PAIR: LazyLock<Regex> = LazyLock::new(|| {
    let key = r#"(?:"([^"$\\\n]+)"|'([^'\\\n]+)')"#;
    let value = r#"(?:"([^"$\\\n]*)"|'([^'\\\n]*)'|(true|false|-?\d+)\b)"#;
    compile(&format!(
        r"{key}\s*(?:\bto\b|:)\s*{value}|\b([A-Za-z_]\w*)\s*:\s*{value}|\bput\s*\(\s*{key}\s*,\s*{value}\s*,?\s*\)|\[\s*{key}\s*\]\s*=\s*{value}"
    ))
});
static KOTLIN_TAG: LazyLock<Regex> = LazyLock::new(|| compile("(?s)<kotlin>.*?</kotlin>"));
static OVERRIDES_TAG: LazyLock<Regex> =
    LazyLock::new(|| compile("(?s)<editorConfigOverride>(.*?)</editorConfigOverride>"));
static OVERRIDE_TAG: LazyLock<Regex> =
    LazyLock::new(|| compile(r"<([\w.-]+)>\s*([^<>$]*?)\s*</[\w.-]+>"));
static ONLY_A_MAP: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r"^(?:(?:mapOf|mutableMapOf|hashMapOf|linkedMapOf|buildMap|this|String|Any)\b|[\[\](){}<>,;\s])*$",
    )
});

fn balanced(plain: &str) -> Option<usize> {
    let mut open = 0_usize;
    for (at, byte) in plain.bytes().enumerate() {
        match byte {
            b'(' | b'[' | b'{' => open += 1,
            b')' | b']' | b'}' => {
                open = open.checked_sub(1)?;
                if open == 0 {
                    return Some(at + 1);
                }
            }
            _ => {}
        }
    }
    None
}

fn pairs(map: &str) -> Option<Vec<(String, String)>> {
    let mut found = Vec::new();
    let rest = PAIR.replace_all(map, |pair: &Captures<'_>| {
        let mut given = pair.iter().skip(1).flatten();
        let key = given.next().map_or("", |key| key.as_str());
        let value = given.next().map_or("", |value| value.as_str());
        found.push((key.to_owned(), value.to_owned()));
        ""
    });
    ONLY_A_MAP.is_match(&rest).then_some(found)
}

fn defined_in(text: &str, name: &str) -> Option<String> {
    if !text.contains(name) {
        return None;
    }
    let text = without_comments(text);
    let plain = without_strings(&text);
    let definition = Regex::new(&format!(r"\b{name}\b\s*(?::[^=\n]+)?=\s*")).ok()?;
    let mut found = definition.find_iter(&plain);
    let from = found.next()?.end();
    if found.next().is_some() {
        return None;
    }
    let plain = plain.get(from..)?;
    let closed = balanced(plain)?;
    let rest = plain.get(closed..)?;
    let line = rest.find('\n').unwrap_or(rest.len());
    Some(text.get(from..from + closed + line)?.to_owned())
}

fn defined_near(script: &Path, name: &str) -> Option<String> {
    let mut near: Vec<_> = std::fs::read_dir(script.parent()?)
        .ok()?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| {
            path != script
                && path.extension().is_some_and(|ext| {
                    ["kt", "kts", "gradle", "groovy"]
                        .iter()
                        .any(|own| ext == *own)
                })
        })
        .collect();
    near.sort();
    near.iter()
        .find_map(|path| defined_in(&text_of(path).ok()?, name))
}

fn overrides(
    block: &str,
    plain: &str,
    script: (&Path, &str),
) -> Result<Option<Vec<(String, String)>>, Unread> {
    let Some(call) = OVERRIDES.find_iter(plain).last() else {
        return Ok(None);
    };
    let given = || {
        let rest = plain.get(call.end()..)?;
        let closed = rest.starts_with('(').then(|| balanced(rest)).flatten()?;
        let given = block.get(call.end() + 1..call.end() + closed - 1)?;
        let Some(name) = NAME.captures(given).and_then(|found| found.get(1)) else {
            return pairs(given);
        };
        let (path, text) = script;
        let map = defined_in(text, name.as_str()).or_else(|| defined_near(path, name.as_str()))?;
        pairs(&map)
    };
    given().map(Some).ok_or(Unread)
}

pub(super) fn settings(block: &str, script: (&Path, &str)) -> Settings {
    let mut settings = in_extension(block);
    let plain = without_strings(block);
    if settings.targets.is_some() && CONDITION.is_match(&plain) {
        settings.targets = Some(every_target(block, &plain).unwrap_or_default());
    }
    match overrides(block, &plain, script) {
        Ok(pairs) => settings.overrides = pairs,
        Err(Unread) => _ = settings.unread.insert(OVERRIDE.to_owned()),
    }
    settings
}

pub(super) fn in_kotlin_tag(block: &str) -> Settings {
    let mut settings = Settings::default();
    settings.take_globs(block);
    for given in OVERRIDES_TAG.captures_iter(block) {
        let pairs = settings.overrides.get_or_insert_default();
        let rest = OVERRIDE_TAG.replace_all(&given[1], |pair: &Captures<'_>| {
            pairs.push((pair[1].to_owned(), pair[2].to_owned()));
            ""
        });
        if !rest.trim().is_empty() {
            settings.overrides = None;
            _ = settings.unread.insert(OVERRIDE.to_owned());
            break;
        }
    }
    settings
}

fn steps_in_pom(text: &str) -> Vec<Step> {
    plugins_in(text)
        .flat_map(|plugin| KOTLIN_TAG.find_iter(plugin))
        .filter_map(|block| {
            let block = block.as_str();
            let has = |tool: &str| block.contains(&format!("<{}", tool.to_ascii_lowercase()));
            let tools = [KTLINT, KTFMT, DIKTAT, PRETTIER];
            let tool = tools.into_iter().find(|tool| has(tool))?;
            Some(Step {
                tool,
                is_for_scripts: false,
                around: Vec::new(),
                settings: in_kotlin_tag(block),
            })
        })
        .collect()
}

fn is_known_style((name, value): &(String, String)) -> bool {
    name != CODE_STYLE || STYLES.contains(&value.as_str())
}

pub(super) fn is_followed(name: &str, block: &str, settings: &Settings) -> bool {
    match name {
        OVERRIDE => settings
            .overrides
            .as_ref()
            .is_some_and(|pairs| pairs.iter().all(is_known_style)),
        EDITOR_CONFIG_PATH => {
            ROOT_EDITOR_CONFIG.find_iter(block).count() == block.matches(EDITOR_CONFIG_PATH).count()
        }
        "target" | "includes" => settings
            .targets
            .as_ref()
            .is_some_and(|globs| !globs.is_empty()),
        "targetExclude" | "excludes" => settings
            .excludes
            .as_ref()
            .is_some_and(|globs| !globs.is_empty()),
        _ => false,
    }
}

pub(super) fn steps(path: &Path, text: &str, is_pom: bool) -> Vec<Step> {
    if !text.contains("potless") {
        return Vec::new();
    }
    if is_pom {
        return steps_in_pom(text);
    }
    let (blocks, _) = blocks_where(text, |header| BLOCK.is_match(header));
    let steps = blocks.into_iter().filter_map(|block| {
        let plain = without_strings(&block.text);
        let tools = [
            (&KTLINT_STEP, KTLINT),
            (&KTFMT_STEP, KTFMT),
            (&DIKTAT_STEP, DIKTAT),
            (&PRETTIER_STEP, PRETTIER),
            (&OWN_STEP_CALL, OWN_STEP),
        ];
        let (_, tool) = tools.into_iter().find(|(call, _)| call.is_match(&plain))?;
        let mut around = block.around;
        around.retain(|header| !SPOTLESS.is_match(header));
        Some(Step {
            tool,
            is_for_scripts: SCRIPTS.is_match(&block.header),
            around,
            settings: settings(&block.text, (path, text)),
        })
    });
    steps.collect()
}

pub(super) fn merged(settings: impl IntoIterator<Item = Settings>) -> Settings {
    let mut all = settings.into_iter();
    let mut merged = all.next().unwrap_or_default();
    for other in all {
        merged.targets = merged.targets.zip(other.targets).map(|(own, more)| {
            if own.is_empty() || more.is_empty() {
                Vec::new()
            } else {
                own.into_iter().chain(more).collect()
            }
        });
        if let Some(more) = other.excludes {
            merged.excludes.get_or_insert_default().extend(more);
        }
        if other.overrides.is_some()
            && merged.overrides.is_some()
            && merged.overrides != other.overrides
        {
            _ = merged.unread.insert(OVERRIDE.to_owned());
        }
        merged.overrides = merged.overrides.or(other.overrides);
        merged.unread.extend(other.unread);
    }
    merged
}
