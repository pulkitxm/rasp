use std::path::Path;
use std::sync::LazyLock;

use anyhow::Result;
use biome_languages::JsFileSource;
use camino::Utf8Path;
use regex::Regex;

use super::biome;
use super::markup_scan::{self, Dialect};
use super::options::Options;

#[expect(
    clippy::expect_used,
    reason = "the patterns are constants exercised by the tests"
)]
fn compile(pattern: &str) -> Regex {
    Regex::new(pattern).expect("valid pattern")
}

static OF_SCRIPT: LazyLock<Regex> =
    LazyLock::new(|| compile("(?i)module|ecmascript|javascript|typescript|babel|jsx"));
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
    let mut options = *options;
    let script = if is("astro") {
        options.trailing_newline = Some(true);
        FRONT_MATTER
            .captures(text)
            .and_then(|found| Some((JsFileSource::astro(), found.get(1)?.range())))
    } else {
        let dialect = if is("svelte") {
            Dialect::Svelte
        } else {
            Dialect::Vue
        };
        markup_scan::scripts(text, dialect).find_map(|script| {
            let source = source(script.attributes)?;
            let own = text.get(script.start..script.end)?;
            let line = own.strip_prefix("\r\n").or_else(|| own.strip_prefix('\n'));
            if line.is_none() && dialect == Dialect::Vue {
                return None;
            }
            let start = line.map_or(script.start, |line| script.end - line.len());
            Some((source, start..script.end))
        })
    };
    let Some((source, script)) = script else {
        return Ok(text.to_owned());
    };
    let name = path.to_string_lossy();
    let formatted = biome::script_as(
        Utf8Path::new(name.as_ref()),
        source,
        &options,
        text.get(script.clone()).unwrap_or_default(),
    )
    .map_err(|error| match error.downcast::<biome::Lost>() {
        Ok(lost) => lost
            .below(text.get(..script.start).unwrap_or_default())
            .into(),
        Err(error) => error,
    })?;
    let mut out = String::with_capacity(text.len());
    out.push_str(text.get(..script.start).unwrap_or_default());
    out.push_str(&formatted);
    out.push_str(text.get(script.end..).unwrap_or_default());
    Ok(out)
}
