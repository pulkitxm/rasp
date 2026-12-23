use std::path::Path;
use std::sync::LazyLock;

use anyhow::Result;
use biome_languages::JsFileSource;
use camino::Utf8Path;
use regex::Regex;

use super::biome;
use super::options::Options;

#[expect(
    clippy::expect_used,
    reason = "the patterns are constants exercised by the tests"
)]
fn compile(pattern: &str) -> Regex {
    Regex::new(pattern).expect("valid pattern")
}

static SCRIPT: LazyLock<Regex> = LazyLock::new(|| {
    compile(r#"(?is)<script((?:\s(?:[^>"']|"[^"]*"|'[^']*')*)?)>\r?\n(.*?)</script>"#)
});
static SVELTE_SCRIPT: LazyLock<Regex> = LazyLock::new(|| {
    compile(r#"(?is)<script((?:\s(?:[^>"']|"[^"]*"|'[^']*')*)?)>(?:\r?\n)?(.*?)</script>"#)
});
static OF_SCRIPT: LazyLock<Regex> =
    LazyLock::new(|| compile(r"(?i)module|ecmascript|javascript|typescript|babel|jsx"));
static FRONT_MATTER: LazyLock<Regex> =
    LazyLock::new(|| compile(r"(?sm)\A\s*---[ \t]*\r?\n(.*?)^---[ \t]*\r?$"));
static LANG: LazyLock<Regex> = LazyLock::new(|| compile(r#"(?is)\slang\s*=\s*["']?([\w-]+)"#));
static TYPE: LazyLock<Regex> = LazyLock::new(|| compile(r#"(?is)\stype\s*=\s*["']?([^"'\s>]+)"#));

fn source(attributes: &str) -> Option<JsFileSource> {
    let value = |pattern: &Regex| {
        let found = pattern.captures(attributes)?;
        Some(found.get(1)?.as_str().to_ascii_lowercase())
    };
    if value(&TYPE).is_some_and(|kind| !OF_SCRIPT.is_match(&kind)) {
        return None;
    }
    match value(&LANG).as_deref() {
        None | Some("js" | "javascript") => Some(JsFileSource::js_module()),
        Some("jsx") => Some(JsFileSource::jsx()),
        Some("ts" | "typescript") => Some(JsFileSource::ts()),
        Some("tsx") => Some(JsFileSource::tsx()),
        Some(_) => None,
    }
}

pub(super) fn format(path: &Path, options: &Options, text: &str) -> Result<String> {
    let is = |known: &str| {
        path.extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case(known))
    };
    let script = if is("astro") {
        FRONT_MATTER
            .captures(text)
            .and_then(|found| Some((JsFileSource::astro(), found.get(1)?)))
    } else {
        let pattern = if is("svelte") {
            &SVELTE_SCRIPT
        } else {
            &SCRIPT
        };
        pattern
            .captures(text)
            .and_then(|found| Some((source(found.get(1)?.as_str())?, found.get(2)?)))
    };
    let Some((source, script)) = script else {
        return Ok(text.to_owned());
    };
    let name = path.to_string_lossy();
    let formatted = biome::script_as(
        Utf8Path::new(name.as_ref()),
        source,
        options,
        script.as_str(),
    )?;
    let mut out = String::with_capacity(text.len());
    out.push_str(text.get(..script.start()).unwrap_or_default());
    out.push_str(&formatted);
    out.push_str(text.get(script.end()..).unwrap_or_default());
    Ok(out)
}
