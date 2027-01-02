use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::{Captures, Regex};

use super::build_blocks::without_comments;
use super::spotless::literals;

const CATALOG: &str = "gradle/libs.versions.toml";
const SETTINGS: [&str; 2] = ["settings.gradle", "settings.gradle.kts"];

fn compile(pattern: &str) -> Regex {
    #[expect(clippy::expect_used, reason = "every pattern is a literal")]
    Regex::new(pattern).expect("the pattern is valid")
}

static ALIAS: LazyLock<Regex> =
    LazyLock::new(|| compile(r"\balias\s*\(?\s*libs\.plugins\.([\w.]+)\s*\)?"));
static PROPERTY: LazyLock<Regex> = LazyLock::new(|| compile(r"\$\{([\w.\-]+)\}"));
static ROOT: LazyLock<Regex> = LazyLock::new(|| {
    compile(r"^\$(?:\{(?:rootDir|rootProject\.projectDir)\}|rootDir|rootProject\.projectDir)/")
});

pub(super) fn text_of(path: &Path) -> io::Result<String> {
    let bytes = rasp_write::read(path)?;
    Ok(String::from_utf8(bytes)
        .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned()))
}

pub(super) fn with_plugin_ids(script: &Path, text: String) -> String {
    if !text.contains("libs.plugins.") {
        return text;
    }
    let Some(plugins) = script
        .ancestors()
        .skip(1)
        .find_map(|dir| rasp_write::own_text(&dir.join(CATALOG)))
        .and_then(|catalog| toml::from_str::<toml::Table>(&catalog).ok())
        .and_then(|mut catalog| match catalog.remove("plugins") {
            Some(toml::Value::Table(plugins)) => Some(plugins),
            _ => None,
        })
    else {
        return text;
    };
    let id_of = |alias: &str| {
        let (_, plugin) = plugins
            .iter()
            .find(|(name, _)| name.replace(['-', '_'], ".") == alias)?;
        let id = plugin.get("id").unwrap_or(plugin).as_str()?;
        Some(id.split(':').next().unwrap_or(id).to_owned())
    };
    ALIAS
        .replace_all(&text, |found: &Captures<'_>| {
            let whole = found.get(0).map_or("", |whole| whole.as_str());
            found
                .get(1)
                .and_then(|alias| id_of(alias.as_str()))
                .map_or_else(|| whole.to_owned(), |id| format!("id(\"{id}\")"))
        })
        .into_owned()
}

pub(super) fn with_properties(pom: &str) -> String {
    PROPERTY
        .replace_all(pom, |found: &Captures<'_>| {
            let whole = found.get(0).map_or("", |whole| whole.as_str());
            let name = found.get(1).map_or("", |name| name.as_str());
            let value = pom
                .split_once(&format!("<{name}>"))
                .and_then(|(_, after)| after.split_once(&format!("</{name}>")))
                .map(|(value, _)| value.trim())
                .filter(|value| !value.contains(['$', '<']));
            value.unwrap_or(whole).to_owned()
        })
        .into_owned()
}

pub(super) fn applied_by(dir: &Path, script: &str) -> Vec<PathBuf> {
    if !script.contains("apply") {
        return Vec::new();
    }
    let root = || {
        dir.ancestors()
            .find(|dir| {
                SETTINGS
                    .iter()
                    .any(|name| rasp_write::is_file(&dir.join(name)))
            })
            .unwrap_or(dir)
    };
    without_comments(script)
        .lines()
        .filter(|line| line.trim_start().starts_with("apply") && line.contains("from"))
        .flat_map(literals)
        .map(|path| {
            ROOT.find(&path).map_or_else(
                || dir.join(&path),
                |found| root().join(path.get(found.end()..).unwrap_or_default()),
            )
        })
        .filter_map(|path| crate::canonical::simple(&path).ok())
        .filter(|path| rasp_write::is_file(path))
        .collect()
}
