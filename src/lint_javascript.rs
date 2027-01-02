mod nested;
mod strict;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::config::{OpenTable, Preset, RuleSetting, globs, patterns};
use crate::diagnostic::Severity;

const TABLE: [&str; 2] = ["lint", "javascript"];
pub(crate) const DEFAULT_PLUGINS: [&str; 3] = ["typescript", "unicorn", "oxc"];
pub(crate) const OF_BIOME: &str = "biome";

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Category {
    Correctness,
    Suspicious,
    Pedantic,
    Perf,
    Style,
    Restriction,
    Nursery,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Global {
    Readonly,
    Writable,
    Off,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(
    untagged,
    expecting = "expected the name or path of a plugin, or a table with `name` and `specifier`"
)]
pub(crate) enum JsPlugin {
    Path(String),
    Named(NamedPlugin),
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct NamedPlugin {
    name: String,
    specifier: String,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct JavascriptLint {
    #[serde(default)]
    extends: Vec<String>,
    plugins: Option<Vec<String>>,
    js_plugins: Option<Vec<JsPlugin>>,
    #[serde(default)]
    categories: BTreeMap<Category, Severity>,
    #[serde(default)]
    rules: BTreeMap<String, RuleSetting>,
    #[serde(default)]
    env: BTreeMap<String, bool>,
    #[serde(default)]
    globals: BTreeMap<String, Global>,
    #[serde(default)]
    #[schemars(with = "OpenTable")]
    settings: toml::Table,
    #[serde(default, deserialize_with = "globs")]
    exclude: Vec<String>,
    #[serde(default)]
    overrides: Vec<JavascriptOverride>,
    #[serde(default)]
    html: bool,
    type_aware: Option<bool>,
    type_check: Option<bool>,
    deny_warnings: Option<bool>,
    max_warnings: Option<u32>,
    report_unused_disable_directives: Option<Severity>,
    respect_eslint_disable_directives: Option<bool>,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct JavascriptOverride {
    #[serde(deserialize_with = "patterns")]
    #[schemars(length(min = 1))]
    files: Vec<String>,
    #[serde(default)]
    exclude_files: Vec<String>,
    plugins: Option<Vec<String>>,
    js_plugins: Option<Vec<JsPlugin>>,
    #[serde(default)]
    rules: BTreeMap<String, RuleSetting>,
    env: Option<BTreeMap<String, bool>>,
    globals: Option<BTreeMap<String, Global>>,
}

fn rules(rules: &BTreeMap<String, RuleSetting>) -> Result<Value> {
    let mut all = Map::new();
    for (name, setting) in rules {
        drop(all.insert(name.clone(), rule(name, setting)?));
    }
    Ok(Value::Object(all))
}

fn rule(name: &str, setting: &RuleSetting) -> Result<Value> {
    let table = match setting {
        RuleSetting::Level(level) => return Ok(json!(level)),
        RuleSetting::Table(table) => table,
    };
    let Some(level) = table.level else {
        bail!("rule `{name}` in [lint.javascript] needs a `level`: \"off\", \"warn\" or \"error\"");
    };
    let mut written = vec![json!(level)];
    match table.options.get("options") {
        Some(toml::Value::Array(options)) if table.options.len() == 1 => {
            written.extend(options.iter().map(|option| json!(option)));
        }
        Some(_) => bail!(
            "`options` of rule `{name}` in [lint.javascript] is a list that holds all of its options"
        ),
        None if table.options.is_empty() => {}
        None => written.push(json!(table.options)),
    }
    Ok(Value::Array(written))
}

impl JavascriptLint {
    pub(crate) const fn reads_html(&self) -> bool {
        self.html
    }

    fn with_named_plugins(&self) -> Option<Vec<String>> {
        let names_biome = self
            .overrides
            .iter()
            .flat_map(|item| item.rules.keys())
            .chain(self.rules.keys())
            .any(|name| {
                name.split_once('/')
                    .is_some_and(|(plugin, _)| plugin == OF_BIOME)
            });
        if !names_biome {
            return self.plugins.clone();
        }
        let mut plugins = self
            .plugins
            .clone()
            .unwrap_or_else(|| DEFAULT_PLUGINS.map(str::to_owned).to_vec());
        plugins.push(OF_BIOME.to_owned());
        Some(plugins)
    }

    fn json(&self, preset: Preset, extended: &[Value]) -> Result<Value> {
        let mut config = Map::new();
        let mut put = |key: &str, value: Value| {
            if !value.is_null() {
                drop(config.insert(key.to_owned(), value));
            }
        };
        put("plugins", json!(self.with_named_plugins()));
        put("jsPlugins", json!(self.js_plugins));
        put("categories", json!(self.categories));
        put("rules", rules(&self.rules)?);
        put("env", json!(self.env));
        put("globals", json!(self.globals));
        put("settings", json!(self.settings));
        put("ignorePatterns", json!(self.exclude));
        put("extends", json!(self.extends));
        put(
            "options",
            json!({
                "typeAware": self.type_aware,
                "typeCheck": self.type_check,
                "denyWarnings": self.deny_warnings,
                "maxWarnings": self.max_warnings,
                "reportUnusedDisableDirectives": self.report_unused_disable_directives,
                "respectEslintDisableDirectives": self.respect_eslint_disable_directives,
            }),
        );
        let overrides = self.overrides.iter().map(JavascriptOverride::json);
        put(
            "overrides",
            Value::Array(overrides.collect::<Result<Vec<_>>>()?),
        );
        if preset == Preset::Strict {
            strict::add_to(&mut config, self, extended)?;
        }
        Ok(Value::Object(config))
    }

    fn seen_from_below(mut self, folders: &[&str]) -> Self {
        let up = "../".repeat(folders.len());
        for path in &mut self.extends {
            if Path::new(path.as_str()).is_relative() {
                path.insert_str(0, &up);
            }
        }
        for plugin in std::iter::once(&mut self.js_plugins)
            .chain(self.overrides.iter_mut().map(|item| &mut item.js_plugins))
            .flatten()
            .flatten()
        {
            let (JsPlugin::Path(place)
            | JsPlugin::Named(NamedPlugin {
                specifier: place, ..
            })) = plugin;
            if place.starts_with('.') {
                place.insert_str(0, &up);
            }
        }
        self.exclude = nested::below(&self.exclude, folders, nested::Kind::Ignored);
        for item in &mut self.overrides {
            item.files = nested::below(&item.files, folders, nested::Kind::Files);
            item.exclude_files = nested::below(&item.exclude_files, folders, nested::Kind::Files);
        }
        self.overrides.retain(|item| !item.files.is_empty());
        self.type_aware = None;
        self.type_check = None;
        self.deny_warnings = None;
        self.max_warnings = None;
        self.report_unused_disable_directives = None;
        self.respect_eslint_disable_directives = None;
        self
    }

    pub(crate) fn validate(&self) -> Result<()> {
        let json = self.json(Preset::default(), &[])?;
        let may_come_from_elsewhere = !self.extends.is_empty()
            || self.js_plugins.is_some()
            || self.overrides.iter().any(|item| item.js_plugins.is_some());
        let named = self
            .overrides
            .iter()
            .flat_map(|item| item.rules.keys())
            .chain(self.rules.keys())
            .filter(|_| !may_come_from_elsewhere);
        crate::oxlint::check_own(&json, named)
    }
}

impl JavascriptOverride {
    fn json(&self) -> Result<Value> {
        let mut config = Map::from_iter([
            ("files".to_owned(), json!(self.files)),
            ("rules".to_owned(), rules(&self.rules)?),
        ]);
        for (key, value) in [
            ("plugins", json!(self.plugins)),
            ("jsPlugins", json!(self.js_plugins)),
            ("env", json!(self.env)),
            ("globals", json!(self.globals)),
        ] {
            if !value.is_null() {
                drop(config.insert(key.to_owned(), value));
            }
        }
        if !self.exclude_files.is_empty() {
            drop(config.insert("excludeFiles".to_owned(), json!(self.exclude_files)));
        }
        Ok(Value::Object(config))
    }
}

pub(crate) fn named() -> Option<&'static Path> {
    crate::config::named().filter(|path| read(path).is_some())
}

fn is_named(file: &Path) -> bool {
    crate::config::named().is_some_and(|named| {
        let same = || Some(named.canonicalize().ok()? == file.canonicalize().ok()?);
        named == file || same() == Some(true)
    })
}

pub(crate) fn file_in(dir: &Path) -> Option<PathBuf> {
    config_file_in(dir).filter(|path| applied(path).is_some())
}

pub(crate) fn written_table_in(dir: &Path) -> Option<PathBuf> {
    config_file_in(dir).filter(|path| has_table(path))
}

fn config_file_in(dir: &Path) -> Option<PathBuf> {
    if let Some(named) = crate::config::named() {
        if !crate::config::reads_beside_named() {
            return None;
        }
        let is_its_folder = |folder: &Path| {
            let same = || Some(folder.canonicalize().ok()? == dir.canonicalize().ok()?);
            folder == dir || folder.file_name() == dir.file_name() && same() == Some(true)
        };
        if named.parent().is_some_and(is_its_folder) {
            return Some(named.to_path_buf());
        }
    }
    crate::config::FILE_NAMES
        .iter()
        .map(|name| dir.join(name))
        .find(|path| rasp_write::is_there(path))
}

fn has_one_for_oxlint(dir: &Path) -> bool {
    let mut names = crate::tools::other_setups::OXLINT.iter();
    names.any(|name| dir.join(name).is_file())
}

fn has_table(file: &Path) -> bool {
    !matches!(
        crate::config::table_in::<toml::Value>(file, &TABLE),
        Ok(None)
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Applied {
    table: Option<PathBuf>,
    is_strict: bool,
}

enum Above {
    Nothing,
    OfOxlint,
    Own(Applied),
}

fn above(dir: &Path) -> Above {
    let mut dir = dir;
    while !dir.join(".git").exists()
        && let Some(parent) = dir.parent()
    {
        if let Some(own) = config_file_in(parent).and_then(|file| applied(&file)) {
            return Above::Own(own);
        }
        if has_one_for_oxlint(parent) {
            return Above::OfOxlint;
        }
        dir = parent;
    }
    Above::Nothing
}

fn applied(file: &Path) -> Option<Applied> {
    if !crate::config::is_file_name(file) && !is_named(file) {
        return None;
    }
    if has_table(file) {
        return Some(Applied {
            table: Some(file.to_path_buf()),
            is_strict: crate::config::preset_of(file) == Preset::Strict,
        });
    }
    let starts_anew = crate::config::is_root(file);
    if !starts_anew && !crate::config::names_a_preset(file) {
        return None;
    }
    let dir = file.parent()?;
    if has_one_for_oxlint(dir) {
        return None;
    }
    let is_strict = crate::config::preset_of(file) == Preset::Strict;
    let above = if is_named(file) {
        Above::Nothing
    } else {
        above(dir)
    };
    match above {
        Above::OfOxlint => None,
        Above::Nothing => is_strict.then_some(Applied {
            table: None,
            is_strict,
        }),
        Above::Own(above) => {
            let table = above.table.clone().filter(|_| !starts_anew);
            let own = Applied { table, is_strict };
            (own != above).then_some(own)
        }
    }
}

fn settings(file: &Path, applied: &Applied) -> Result<JavascriptLint> {
    let Some(table) = &applied.table else {
        return Ok(JavascriptLint::default());
    };
    let own = crate::config::table_in::<JavascriptLint>(table, &TABLE)?.unwrap_or_default();
    let (Some(home), Some(dir)) = (table.parent(), file.parent()) else {
        return Ok(own);
    };
    let below = dir.strip_prefix(home).unwrap_or_else(|_| Path::new(""));
    let folders: Vec<_> = below.iter().map(|name| name.to_string_lossy()).collect();
    if folders.is_empty() {
        return Ok(own);
    }
    let folders: Vec<&str> = folders.iter().map(AsRef::as_ref).collect();
    Ok(own.seen_from_below(&folders))
}

const MOST_EXTENDED: usize = 64;

fn extended(dir: &Path, extends: &[String], found: &mut Vec<Value>) {
    for path in extends {
        if found.len() >= MOST_EXTENDED {
            return;
        }
        let path = dir.join(path);
        let Some(config) = crate::engine::read_text(&path)
            .ok()
            .and_then(|text| parsed(&text))
        else {
            continue;
        };
        let further: Vec<String> = config
            .get("extends")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|path| path.as_str().map(str::to_owned))
            .collect();
        found.push(config);
        extended(path.parent().unwrap_or(dir), &further, found);
    }
}

fn parsed(text: &str) -> Option<Value> {
    let options = jsonc_parser::ParseOptions::default();
    jsonc_parser::cst::CstRootNode::parse(text, &options)
        .ok()?
        .to_serde_value()
}

pub(crate) fn read(file: &Path) -> Option<Result<String, String>> {
    let applied = applied(file)?;
    let json = settings(file, &applied).and_then(|own| {
        let mut found = Vec::new();
        if applied.is_strict {
            let dir = file.parent().unwrap_or_else(|| Path::new(""));
            extended(dir, &own.extends, &mut found);
        }
        let preset = if applied.is_strict {
            Preset::Strict
        } else {
            Preset::default()
        };
        own.json(preset, &found)
    });
    Some(
        json.map(|json| json.to_string())
            .map_err(|error| format!("{error:#}")),
    )
}
