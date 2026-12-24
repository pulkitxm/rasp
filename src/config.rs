use std::collections::{BTreeMap, HashMap};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, bail};
use globset::{Glob, GlobSet, GlobSetBuilder};
use rayon::prelude::*;
use rustc_hash::FxHashMap;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};

use crate::diagnostic::Severity;

pub(crate) const FILE_NAMES: [&str; 2] = ["rasp.toml", ".rasp.toml"];

pub(crate) fn is_config_name(name: &str, case_insensitive: bool) -> bool {
    FILE_NAMES
        .iter()
        .any(|known| *known == name || case_insensitive && known.eq_ignore_ascii_case(name))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Preset {
    #[default]
    Recommended,
    Strict,
    None,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum RuleSetting {
    Level(Severity),
    Table(RuleTable),
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
pub(crate) struct RuleTable {
    pub(crate) level: Option<Severity>,
    #[serde(flatten)]
    #[schemars(with = "OpenTable")]
    pub(crate) options: toml::Table,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Files {
    #[serde(default)]
    pub(crate) exclude: Vec<String>,
    #[serde(default)]
    pub(crate) vendored: bool,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Override {
    pub(crate) files: Vec<String>,
    #[serde(default)]
    pub(crate) rules: BTreeMap<String, RuleSetting>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CustomRule {
    pub(crate) id: String,
    pub(crate) pattern: String,
    pub(crate) message: String,
    #[serde(default)]
    pub(crate) files: Vec<String>,
    #[serde(default = "default_error")]
    pub(crate) level: Severity,
    pub(crate) replace: Option<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Agents {
    #[serde(default = "default_true")]
    pub(crate) autofix: bool,
}

impl Default for Agents {
    fn default() -> Self {
        Self { autofix: true }
    }
}

const fn default_true() -> bool {
    true
}

const fn default_error() -> Severity {
    Severity::Error
}

pub(crate) type OpenTable = BTreeMap<String, serde_json::Value>;

use crate::fmt::FmtOptions;

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct FmtOverride {
    pub(crate) files: Vec<String>,
    #[serde(default)]
    pub(crate) exclude_files: Vec<String>,
    #[serde(default)]
    pub(crate) options: FmtOptions,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct FmtConfig {
    #[serde(default)]
    pub(crate) python: FmtOptions,
    #[serde(default)]
    pub(crate) javascript: FmtOptions,
    #[serde(default)]
    pub(crate) json: FmtOptions,
    #[serde(default)]
    pub(crate) markdown: FmtOptions,
    #[serde(default)]
    pub(crate) css: FmtOptions,
    #[serde(default)]
    pub(crate) html: FmtOptions,
    #[serde(default)]
    pub(crate) yaml: FmtOptions,
    #[serde(default)]
    pub(crate) toml: FmtOptions,
    #[serde(default)]
    pub(crate) graphql: FmtOptions,
    #[serde(default)]
    pub(crate) shell: crate::tools::ShellFormat,
    #[serde(default)]
    pub(crate) go: crate::tools::GoFormat,
    #[serde(default)]
    pub(crate) java: crate::tools::JavaFormat,
    #[serde(default)]
    pub(crate) overrides: Vec<FmtOverride>,
    #[serde(flatten)]
    pub(crate) options: FmtOptions,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "rasp.toml")]
pub(crate) struct Config {
    #[serde(rename = "$schema", default)]
    _schema: Option<String>,
    #[serde(rename = "root", default)]
    _root: bool,
    #[serde(default)]
    pub(crate) preset: Preset,
    #[serde(default)]
    pub(crate) files: Files,
    #[serde(default)]
    pub(crate) rules: BTreeMap<String, RuleSetting>,
    #[serde(default)]
    pub(crate) overrides: Vec<Override>,
    #[serde(default)]
    pub(crate) custom: Vec<CustomRule>,
    #[serde(default)]
    pub(crate) agents: Agents,
    #[serde(default)]
    pub(crate) fmt: FmtConfig,
    #[serde(default)]
    pub(crate) loc: crate::loc::LocConfig,
    #[serde(default)]
    pub(crate) lint: LintConfig,
    #[serde(default)]
    #[schemars(extend("propertyNames" = { "enum": crate::hooks::config::GIT_HOOKS }))]
    pub(crate) hooks: crate::hooks::config::Hooks,
    #[serde(default)]
    #[schemars(extend("propertyNames" = { "pattern": "^[^#^][^#]*$" }))]
    pub(crate) tasks: BTreeMap<String, crate::pipeline::config::Task>,
    #[serde(default)]
    pub(crate) pipelines: BTreeMap<String, crate::pipeline::config::Pipeline>,
    #[serde(default)]
    pub(crate) env: crate::env::EnvConfig,
    #[serde(rename = "schema", default)]
    _schema_settings: crate::schema::SchemaConfig,
    #[serde(default)]
    pub(crate) i18n: crate::i18n::config::I18nConfig,
    #[serde(default)]
    pub(crate) audit: crate::audit::config::AuditConfig,
    #[serde(default)]
    pub(crate) doctor: crate::doctor::config::DoctorConfig,
    #[serde(default)]
    pub(crate) limits: Limits,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Limits {
    #[serde(default = "Limits::default_timeout")]
    pub(crate) timeout: u64,
    #[serde(default = "Limits::default_memory")]
    pub(crate) memory: u64,
    #[serde(default)]
    pub(crate) total_memory: Option<u64>,
}

impl Limits {
    const fn default_timeout() -> u64 {
        120
    }

    const fn default_memory() -> u64 {
        4096
    }
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            timeout: Self::default_timeout(),
            memory: Self::default_memory(),
            total_memory: None,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct LintConfig {
    #[serde(default)]
    #[schemars(with = "OpenTable")]
    pub(crate) python: toml::Table,
    #[serde(default)]
    pub(crate) cpp: crate::tools::CppLint,
    #[serde(default)]
    pub(crate) java: crate::tools::JavaLint,
    #[serde(default)]
    pub(crate) terraform: crate::tools::TerraformLint,
    #[serde(default)]
    pub(crate) links: crate::tools::LinksLint,
}

#[derive(Debug)]
pub(crate) struct Loaded {
    pub(crate) config: Config,
    pub(crate) root: PathBuf,
}

impl Config {
    pub(crate) fn parse(text: &str, origin: &Path) -> Result<Self> {
        Self::from_table(table(text, origin)?, origin)
    }

    fn from_table(table: toml::Table, origin: &Path) -> Result<Self> {
        #[cfg(debug_assertions)]
        let checked = toml::Value::Table(table.clone());
        let config: Self = toml::Value::Table(table)
            .try_into()
            .map_err(|error: toml::de::Error| anyhow::anyhow!(one_line(&error)))
            .with_context(|| format!("invalid config {}", dunce::simplified(origin).display()))?;
        config.check_names_and_limits()?;
        #[cfg(debug_assertions)]
        schema_agrees(&checked, origin)?;
        for custom in &config.custom {
            if regex::Regex::new(&custom.pattern).is_err() {
                bail!("custom rule `{}` has an invalid pattern", custom.id);
            }
        }
        Ok(config)
    }

    fn check_names_and_limits(&self) -> Result<()> {
        let custom: Vec<&str> = self.custom.iter().map(|rule| rule.id.as_str()).collect();
        crate::rules::check_ids(self.rules.keys(), " in [rules]", &custom)?;
        for item in &self.overrides {
            crate::rules::check_ids(item.rules.keys(), " in [[overrides]] rules", &custom)?;
        }
        let hooks = crate::hooks::config::GIT_HOOKS;
        if let Some(name) = self
            .hooks
            .keys()
            .find(|name| !hooks.contains(&name.as_str()))
        {
            bail!(
                "`[hooks.{name}]` is not a git hook; known hooks are {}",
                hooks.join(", ")
            );
        }
        if let Some(name) = self
            .tasks
            .keys()
            .find(|name| name.is_empty() || name.contains('#') || name.starts_with('^'))
        {
            bail!("task name `{name}` may not be empty, contain `#` or start with `^`");
        }
        for (name, pipeline) in &self.pipelines {
            if pipeline.tasks.is_empty() {
                bail!("pipeline `{name}` has no tasks");
            }
            if pipeline.parallel == Some(0) {
                bail!("pipeline `{name}` sets parallel = 0; use 1 or more");
            }
        }
        Ok(())
    }

    pub(crate) fn setting(&self, rule: &str) -> Option<&RuleSetting> {
        self.rules.get(rule)
    }
}

impl RuleSetting {
    pub(crate) const fn level(&self) -> Option<Severity> {
        match self {
            Self::Level(level) => Some(*level),
            Self::Table(table) => table.level,
        }
    }

    pub(crate) const fn options(&self) -> Option<&toml::Table> {
        match self {
            Self::Level(_) => None,
            Self::Table(table) => Some(&table.options),
        }
    }
}

struct Layers {
    root: PathBuf,
    files: Vec<(PathBuf, Result<toml::Table>)>,
}

fn layers(start: &Path, explicit: Option<&Path>) -> Result<Layers> {
    if let Some(path) = explicit {
        let text = crate::engine::read_text(path)
            .with_context(|| format!("cannot read {}", path.display()))?;
        let root = match path.parent() {
            Some(dir) if dir.as_os_str().is_empty() => PathBuf::from("."),
            Some(dir) => dir.to_path_buf(),
            None => start.to_path_buf(),
        };
        return Ok(Layers {
            root,
            files: vec![(path.to_path_buf(), table(&text, path))],
        });
    }
    let mut root = None;
    let mut files = Vec::new();
    let mut boundary = None;
    let mut dir = Some(start);
    while let Some(current) = dir {
        if let Some(candidate) = FILE_NAMES
            .iter()
            .map(|name| current.join(name))
            .find(|candidate| candidate.is_file())
        {
            let text = crate::engine::read_text(&candidate)
                .with_context(|| format!("cannot read {}", candidate.display()))?;
            let parsed = table(&text, &candidate);
            let stop = parsed
                .as_ref()
                .is_ok_and(|t| t.get("root").and_then(toml::Value::as_bool) == Some(true));
            if root.is_none() {
                root = Some(current.to_path_buf());
            }
            files.push((candidate, parsed));
            if stop {
                break;
            }
        }
        if current.join(".git").exists() {
            boundary = Some(current.to_path_buf());
            break;
        }
        dir = current.parent();
    }
    Ok(Layers {
        root: root.or(boundary).unwrap_or_else(|| start.to_path_buf()),
        files,
    })
}

fn merged(tables: impl DoubleEndedIterator<Item = toml::Table>) -> toml::Table {
    let mut merged = toml::Table::new();
    for layer in tables.rev() {
        merge(&mut merged, layer, "");
    }
    merged
}

pub(crate) fn load(start: &Path, explicit: Option<&Path>) -> Result<Loaded> {
    let Layers { root, files } = layers(start, explicit)?;
    let Some(origin) = files.first().map(|(origin, _)| origin.clone()) else {
        return Ok(Loaded {
            config: Config::default(),
            root,
        });
    };
    let tables = files
        .into_iter()
        .map(|(_, table)| table)
        .collect::<Result<Vec<_>>>()?;
    let config = Config::from_table(merged(tables.into_iter()), &origin)?;
    crate::child::configure(config.limits);
    Ok(Loaded { config, root })
}

#[derive(Debug, Clone)]
struct Layer {
    dir: PathBuf,
    file: PathBuf,
    table: toml::Table,
    nested: bool,
}

#[derive(Debug)]
pub(crate) struct Home {
    pub(crate) base: PathBuf,
    pub(crate) top: PathBuf,
    pub(crate) config: Config,
    layers: Vec<Layer>,
    excludes: GlobSet,
}

impl Home {
    fn new(base: PathBuf, top: PathBuf, layers: Vec<Layer>) -> Result<Self> {
        let config = match layers.last() {
            Some(nearest) => {
                let anchored = layers.iter().rev().map(|layer| {
                    let mut table = layer.table.clone();
                    anchor(&mut table, &glob_prefix(&base, &layer.dir));
                    anchor_allowed(&mut table, &crate::engine::relative(&base, &layer.dir));
                    anchor_tools(&mut table, &layer.dir, layer.nested);
                    table
                });
                Config::from_table(merged(anchored), &nearest.file)?
            }
            None => Config::default(),
        };
        Ok(Self {
            top,
            ..Self::with(base, config, layers)?
        })
    }

    fn with(base: PathBuf, config: Config, layers: Vec<Layer>) -> Result<Self> {
        let excludes = globset(&config.files.exclude)?;
        Ok(Self {
            top: base.clone(),
            base,
            config,
            layers,
            excludes,
        })
    }

    pub(crate) fn key(&self) -> &Path {
        self.layers
            .last()
            .map_or_else(|| Path::new(""), |layer| layer.dir.as_path())
    }

    pub(crate) fn nearest_with(&self, holds: impl Fn(&Path) -> bool) -> Option<PathBuf> {
        let nearest = self
            .layers
            .last()
            .map_or(self.base.as_path(), |layer| &layer.dir);
        nearest
            .ancestors()
            .take_while(|dir| dir.starts_with(&self.top))
            .find(|dir| holds(dir))
            .map(Path::to_path_buf)
    }

    pub(crate) fn rel(&self, path: &Path) -> String {
        crate::engine::relative(&self.base, path)
    }

    pub(crate) fn excludes(&self, path: &Path) -> bool {
        if self.excludes.is_empty() {
            return false;
        }
        if path.to_str().is_none() {
            return self.excludes.is_match(self.rel(path));
        }
        self.excludes
            .is_match(path.strip_prefix(&self.base).unwrap_or(path))
    }

    pub(crate) fn shown(&self, root: &Path, rel: &str) -> String {
        if self.base == root {
            rel.to_owned()
        } else {
            crate::engine::relative(root, &self.base.join(rel))
        }
    }
}

#[derive(Debug)]
pub(crate) struct Group {
    pub(crate) home: Arc<Home>,
    pub(crate) files: Vec<PathBuf>,
}

#[derive(Debug)]
pub(crate) struct Tree {
    root: PathBuf,
    single: Option<Arc<Home>>,
    fallback: Arc<Home>,
    homes: Mutex<FxHashMap<OsString, Arc<Home>>>,
}

impl Tree {
    pub(crate) fn new(root: &Path, explicit: Option<&Path>) -> Result<Self> {
        let single = match explicit {
            Some(path) => {
                let text = crate::engine::read_text(path)
                    .with_context(|| format!("cannot read {}", path.display()))?;
                let mut table = table(&text, path)?;
                anchor_tools(&mut table, root, false);
                let config = Config::from_table(table, path)?;
                Some(Arc::new(Home::with(
                    root.to_path_buf(),
                    config,
                    Vec::new(),
                )?))
            }
            None => None,
        };
        Ok(Self {
            root: root.to_path_buf(),
            single,
            fallback: Arc::new(Home::with(
                root.to_path_buf(),
                Config::default(),
                Vec::new(),
            )?),
            homes: Mutex::new(FxHashMap::default()),
        })
    }

    pub(crate) fn single(root: &Path, config: Config) -> Result<Self> {
        let home = Arc::new(Home::with(root.to_path_buf(), config, Vec::new())?);
        Ok(Self {
            root: root.to_path_buf(),
            single: Some(Arc::clone(&home)),
            fallback: home,
            homes: Mutex::new(FxHashMap::default()),
        })
    }

    pub(crate) fn home(&self, dir: &Path) -> Result<Arc<Home>> {
        let home = self.governing(dir)?;
        if home.layers.is_empty() && self.single.is_none() && !self.covers(dir) {
            return self.governing(&self.root);
        }
        Ok(home)
    }

    pub(crate) fn covers(&self, dir: &Path) -> bool {
        self.inside(dir)
            || self.root.starts_with(dir)
            || self
                .root
                .ancestors()
                .find(|folder| folder.join(".git").exists())
                .is_some_and(|repository| dir.starts_with(repository))
    }

    fn governing(&self, dir: &Path) -> Result<Arc<Home>> {
        if let Some(single) = &self.single {
            return Ok(Arc::clone(single));
        }
        if let Some(found) = self
            .homes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(dir.as_os_str())
        {
            return Ok(Arc::clone(found));
        }
        let above = match dir.parent() {
            Some(parent) if self.inside(dir) || !dir.join(".git").exists() => {
                Some(self.governing(parent)?)
            }
            _ => None,
        };
        let own = FILE_NAMES
            .iter()
            .map(|name| beside(dir, name))
            .find(|candidate| candidate.is_file());
        let home = match (own, above) {
            (Some(file), above) if !self.skips(dir, &file, above.as_deref()) => {
                let above = above.as_deref();
                let top = above
                    .map(|home| home.top.as_path())
                    .filter(|top| dir.starts_with(top))
                    .unwrap_or(dir);
                Arc::new(Self::layered(
                    dir,
                    self.beside_or_inside(dir),
                    top,
                    file,
                    above,
                )?)
            }
            (_, Some(above)) => above,
            (_, None) if dir == self.root || !dir.join(".git").exists() => {
                Arc::clone(&self.fallback)
            }
            (_, None) => Arc::new(Home {
                top: dir.to_path_buf(),
                ..Home::with(self.root.clone(), Config::default(), Vec::new())?
            }),
        };
        let mut homes = self
            .homes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Ok(Arc::clone(
            homes.entry(dir.as_os_str().to_owned()).or_insert(home),
        ))
    }

    fn inside(&self, dir: &Path) -> bool {
        crate::engine::below(&self.root, dir).is_some()
            || (dir != self.root && dir.starts_with(&self.root))
    }

    fn beside_or_inside(&self, dir: &Path) -> bool {
        !self.root.starts_with(dir)
    }

    pub(crate) fn prepare<P: AsRef<Path> + Sync>(&self, dirs: &[P]) {
        crate::engine::on_walkers(|| {
            dirs.par_iter()
                .for_each(|dir| drop(self.home(dir.as_ref())));
        });
    }

    fn skips(&self, dir: &Path, file: &Path, above: Option<&Home>) -> bool {
        self.beside_or_inside(dir)
            && above.is_some_and(|home| {
                home.excludes(&file.with_extension(""))
                    || dir
                        .ancestors()
                        .take_while(|folder| {
                            self.beside_or_inside(folder)
                                && folder.starts_with(&home.base)
                                && *folder != home.base
                        })
                        .any(|folder| home.excludes(folder))
            })
    }

    fn layered(
        dir: &Path,
        nested: bool,
        top: &Path,
        file: PathBuf,
        above: Option<&Home>,
    ) -> Result<Home> {
        let text = crate::engine::read_text(&file)
            .with_context(|| format!("cannot read {}", dunce::simplified(&file).display()))?;
        let table = table(&text, &file)?;
        let fresh = table.get("root").and_then(toml::Value::as_bool) == Some(true);
        let mut layers = match above {
            Some(home) if !fresh => home.layers.clone(),
            _ => Vec::new(),
        };
        let base = layers
            .first()
            .map_or_else(|| dir.to_path_buf(), |layer| layer.dir.clone());
        layers.push(Layer {
            dir: dir.to_path_buf(),
            file,
            table,
            nested,
        });
        let top = if fresh { dir } else { top };
        Home::new(base, top.to_path_buf(), layers)
    }

    pub(crate) fn groups(&self, files: Vec<PathBuf>) -> Result<Vec<Group>> {
        self.grouped(files, true)
    }

    pub(crate) fn partition(&self, files: Vec<PathBuf>) -> Result<Vec<Group>> {
        self.grouped(files, false)
    }

    fn grouped(&self, files: Vec<PathBuf>, exclude: bool) -> Result<Vec<Group>> {
        let runs: Vec<&[PathBuf]> = files
            .chunk_by(|a, b| a.parent().map(Path::as_os_str) == b.parent().map(Path::as_os_str))
            .collect();
        let homes: Vec<(usize, Result<Arc<Home>>)> = crate::engine::on_walkers(|| {
            runs.par_iter()
                .map(|run| {
                    let dir = run.first().and_then(|file| file.parent());
                    (run.len(), self.home(dir.unwrap_or(&self.root)))
                })
                .collect()
        });
        let mut groups: Vec<Group> = Vec::new();
        let mut files = files.into_iter();
        for (count, home) in homes {
            let home = home?;
            let kept: Vec<PathBuf> = files
                .by_ref()
                .take(count)
                .filter(|file| !exclude || !home.excludes(file))
                .collect();
            if kept.is_empty() {
                continue;
            }
            match groups
                .iter_mut()
                .find(|group| Arc::ptr_eq(&group.home, &home))
            {
                Some(group) => group.files.extend(kept),
                None => groups.push(Group { home, files: kept }),
            }
        }
        Ok(groups)
    }
}

fn beside(dir: &Path, name: &str) -> PathBuf {
    let dir = dir.as_os_str();
    let mut path = OsString::with_capacity(dir.len() + name.len() + 1);
    path.push(dir);
    if !dir
        .as_encoded_bytes()
        .ends_with(std::path::MAIN_SEPARATOR_STR.as_bytes())
    {
        path.push(std::path::MAIN_SEPARATOR_STR);
    }
    path.push(name);
    path.into()
}

fn glob_prefix(base: &Path, dir: &Path) -> String {
    let Ok(rel) = dir.strip_prefix(base) else {
        return String::new();
    };
    rel.components()
        .map(|part| literal_glob(&part.as_os_str().to_string_lossy()))
        .collect::<Vec<_>>()
        .join("/")
}

fn literal_glob(text: &str) -> String {
    globset::escape(text).replace('\\', "[\\]")
}

pub(crate) fn anchored(prefix: &str, pattern: &str) -> String {
    if prefix.is_empty() {
        pattern.to_owned()
    } else if pattern.contains('/') || pattern.starts_with("**") {
        format!("{prefix}/{}", pattern.trim_start_matches("./"))
    } else {
        format!("{prefix}/**/{pattern}")
    }
}

fn anchor(table: &mut toml::Table, prefix: &str) {
    if prefix.is_empty() {
        return;
    }
    if let Some(toml::Value::Table(files)) = table.get_mut("files") {
        anchor_list(files, "exclude", prefix);
    }
    for key in ["overrides", "custom"] {
        for entry in entries(table, key) {
            anchor_list(entry, "files", prefix);
        }
    }
    if let Some(toml::Value::Table(fmt)) = table.get_mut("fmt") {
        for entry in entries(fmt, "overrides") {
            anchor_list(entry, "files", prefix);
            anchor_list(entry, "exclude_files", prefix);
        }
    }
}

fn anchor_allowed(table: &mut toml::Table, folder: &str) {
    if folder.is_empty() {
        return;
    }
    let anchor = |table: &mut toml::Table| {
        let paths = table
            .get_mut("rules")
            .and_then(|rules| rules.get_mut("debug-leftovers")?.get_mut("allow_paths"))
            .and_then(toml::Value::as_array_mut);
        for path in paths.into_iter().flatten() {
            if let toml::Value::String(path) = path {
                *path = format!("{folder}/{path}");
            }
        }
    };
    anchor(table);
    entries(table, "overrides").for_each(anchor);
}

const TOOL_PATHS: &[(&str, &str)] = &[
    ("cpp", "compile_commands"),
    ("java", "config"),
    ("terraform", "config"),
];

const RUFF_PATHS: &[&str] = &[
    "exclude",
    "extend-exclude",
    "extend-include",
    "extend-per-file-ignores",
    "include",
    "namespace-packages",
    "per-file-ignores",
    "per-file-target-version",
    "src",
];

fn anchor_tools(table: &mut toml::Table, dir: &Path, nested: bool) {
    let Some(toml::Value::Table(lint)) = table.get_mut("lint") else {
        return;
    };
    for (tool, key) in TOOL_PATHS {
        if let Some(toml::Value::Table(tool)) = lint.get_mut(*tool)
            && let Some(toml::Value::String(path)) = tool.get_mut(*key)
        {
            *path = dir.join(&*path).to_string_lossy().into_owned();
        }
    }
    let Some(toml::Value::Table(python)) = lint.get_mut("python") else {
        return;
    };
    let base = dunce::simplified(dir).to_string_lossy();
    if let Some(toml::Value::String(cache)) = python.get_mut("cache-dir")
        && !cache.starts_with(['~', '$'])
    {
        *cache = Path::new(&*base)
            .join(&*cache)
            .to_string_lossy()
            .into_owned();
    }
    let base = if cfg!(windows) {
        globset::escape(&base.replace('\\', "/"))
    } else {
        literal_glob(&base)
    };
    for section in ["lint", "format"] {
        if let Some(toml::Value::Table(section)) = python.get_mut(section) {
            anchor_ruff(section, &base, nested);
        }
    }
    anchor_ruff(python, &base, nested);
}

fn anchor_ruff(python: &mut toml::Table, base: &str, nested: bool) {
    for key in RUFF_PATHS {
        let anywhere = !matches!(*key, "src" | "namespace-packages");
        match python.get_mut(*key) {
            Some(toml::Value::Array(patterns)) => {
                let excludes = nested && key.ends_with("exclude");
                if excludes {
                    patterns.retain(|pattern| pattern.as_str().is_none_or(names_a_path));
                }
                for pattern in patterns {
                    if let toml::Value::String(text) = pattern {
                        *text = if excludes && !text.contains(['/', '~', '$']) {
                            format!("{base}/**/{text}")
                        } else {
                            ruff_pattern(base, text, anywhere)
                        };
                    }
                }
            }
            Some(toml::Value::Table(rules)) => {
                *rules = std::mem::take(rules)
                    .into_iter()
                    .map(|(pattern, rule)| (ruff_pattern(base, &pattern, anywhere), rule))
                    .collect();
            }
            _ => {}
        }
    }
}

fn names_a_path(pattern: &str) -> bool {
    pattern.starts_with('/') || !pattern.trim_matches(['.', '/']).is_empty()
}

fn ruff_pattern(base: &str, pattern: &str, anywhere: bool) -> String {
    let (not, path) = match pattern.strip_prefix('!') {
        Some(path) if anywhere => ("!", path),
        _ => ("", pattern),
    };
    let kept = (anywhere && !path.contains('/'))
        || path.starts_with(['~', '$'])
        || Path::new(path).is_absolute();
    if kept {
        return pattern.to_owned();
    }
    match path.trim_start_matches("./") {
        "" | "." => format!("{not}{base}"),
        path => format!("{not}{base}/{path}"),
    }
}

fn entries<'a>(table: &'a mut toml::Table, key: &str) -> impl Iterator<Item = &'a mut toml::Table> {
    let items = match table.get_mut(key) {
        Some(toml::Value::Array(items)) => items.as_mut_slice(),
        _ => &mut [],
    };
    items.iter_mut().filter_map(toml::Value::as_table_mut)
}

fn anchor_list(table: &mut toml::Table, key: &str, prefix: &str) {
    if let Some(toml::Value::Array(patterns)) = table.get_mut(key) {
        for pattern in patterns {
            if let toml::Value::String(text) = pattern {
                *text = anchored(prefix, text);
            }
        }
    }
}

pub(crate) fn schema_settings(
    start: &Path,
    explicit: Option<&Path>,
) -> Result<(crate::schema::SchemaConfig, PathBuf)> {
    let Layers { root, files } = layers(start, explicit)?;
    let tables = merged(files.into_iter().filter_map(|(_, table)| table.ok()));
    let settings = tables
        .get("schema")
        .cloned()
        .and_then(|schema| schema.try_into().ok())
        .unwrap_or_default();
    Ok((settings, root))
}

fn one_line(error: &toml::de::Error) -> String {
    let text = error.to_string();
    let text = text.trim_end();
    match text.rsplit_once("\nin `") {
        Some((message, keys)) if !message.contains('\n') => {
            format!("{message} in [{}]", keys.trim_end_matches('`'))
        }
        _ => text.to_owned(),
    }
}

fn table(text: &str, origin: &Path) -> Result<toml::Table> {
    text.parse::<toml::Table>()
        .with_context(|| format!("invalid config {}", dunce::simplified(origin).display()))
}

const CONCATENATED: &[&str] = &[
    "overrides",
    "custom",
    "files.exclude",
    "fmt.overrides",
    "schema.mappings",
    "schema.rules",
    "i18n.exclude",
];

fn merge(base: &mut toml::Table, layer: toml::Table, prefix: &str) {
    for (key, value) in layer {
        let path = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{prefix}.{key}")
        };
        if key == "root" && prefix.is_empty() {
            continue;
        }
        match (base.get_mut(&key), value) {
            (Some(toml::Value::Table(existing)), toml::Value::Table(incoming)) => {
                merge(existing, incoming, &path);
            }
            (Some(toml::Value::Array(existing)), toml::Value::Array(incoming))
                if CONCATENATED.contains(&path.as_str()) =>
            {
                existing.extend(incoming);
            }
            (_, value) => {
                drop(base.insert(key, value));
            }
        }
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

pub(crate) fn one_or_many<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<String>, D::Error> {
    Ok(match OneOrMany::deserialize(deserializer)? {
        OneOrMany::One(one) => vec![one],
        OneOrMany::Many(many) => many,
    })
}

pub(crate) fn schema() -> serde_json::Value {
    schemars::schema_for!(Config).to_value()
}

pub(crate) fn schema_text() -> String {
    let mut text = serde_json::to_string_pretty(&schema()).unwrap_or_default();
    text.push('\n');
    text
}

#[cfg(debug_assertions)]
fn schema_agrees(table: &toml::Value, origin: &Path) -> Result<()> {
    use crate::schema::document::{DocumentJson, DocumentNode};
    static VALIDATOR: std::sync::LazyLock<Result<jsonschema::Validator<DocumentJson>, String>> =
        std::sync::LazyLock::new(|| {
            jsonschema::ValidationOptions::<_, DocumentJson>::default()
                .build(&schema())
                .map_err(|e| e.to_string())
        });
    let validator = VALIDATOR
        .as_ref()
        .map_err(|e| anyhow::anyhow!("invalid rasp.toml schema: {e}"))?;
    let instance = crate::schema::zod::toml_to_json(table);
    if let Some(error) = validator
        .iter_errors(DocumentNode::new(&instance, true))
        .next()
    {
        bail!(
            "{} is accepted by the config parser but rejected by `rasp schema` at {}: {error}",
            origin.display(),
            error.instance_path()
        );
    }
    Ok(())
}

pub(crate) fn globset(patterns: &[String]) -> Result<GlobSet> {
    static COMPILED: std::sync::LazyLock<Mutex<HashMap<Vec<String>, GlobSet>>> =
        std::sync::LazyLock::new(Mutex::default);
    let known = COMPILED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(patterns)
        .cloned();
    if let Some(set) = known {
        return Ok(set);
    }
    let set = compile_globset(patterns)?;
    drop(
        COMPILED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(patterns.to_vec(), set.clone()),
    );
    Ok(set)
}

fn compile_globset(patterns: &[String]) -> Result<GlobSet> {
    let mut builder = GlobSetBuilder::new();
    for pattern in patterns {
        for glob in exclude_globs(pattern) {
            _ = builder.add(Glob::new(&glob).with_context(|| format!("bad glob `{pattern}`"))?);
        }
    }
    Ok(builder.build()?)
}

pub(crate) fn exclude_globs(pattern: &str) -> Vec<String> {
    let normalized = if pattern.contains('/') || pattern.starts_with("**") {
        pattern.trim_start_matches("./").to_owned()
    } else {
        format!("**/{pattern}")
    };
    if normalized.replace("[*]", "").contains('*') {
        vec![normalized]
    } else {
        let below = format!("{normalized}/**");
        vec![normalized, below]
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Config, Preset, RuleSetting, Tree};
    use crate::diagnostic::Severity;

    #[test]
    fn folders_read_at_the_same_time_share_the_config_above_them() {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        let mut files = Vec::new();
        for pkg in 0..40 {
            for sub in ["", "a", "b", "c", "d"] {
                files.push(root.join(format!("p{pkg}")).join(sub).join("x.ts"));
            }
            std::fs::create_dir_all(root.join(format!("p{pkg}"))).unwrap();
            std::fs::write(root.join(format!("p{pkg}/rasp.toml")), "").unwrap();
        }
        for _ in 0..20 {
            let tree = Tree::new(&root, None).unwrap();
            assert_eq!(tree.groups(files.clone()).unwrap().len(), 40);
        }
    }

    #[test]
    fn interleaved_files_join_their_own_home_in_first_seen_order() {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::create_dir_all(root.join("pkg/src")).unwrap();
        std::fs::write(root.join("rasp.toml"), "[files]\nexclude = [\"gen/**\"]\n").unwrap();
        std::fs::write(
            root.join("pkg/rasp.toml"),
            "[files]\nexclude = [\"src/skip.ts\"]\n",
        )
        .unwrap();
        let files = [
            "gen/a.ts",
            "pkg/src/skip.ts",
            "pkg/src/b.ts",
            "a.ts",
            "pkg/c.ts",
            "pkg/src/d.ts",
            "b.ts",
        ]
        .map(|rel| root.join(rel));
        let tree = Tree::new(&root, None).unwrap();
        let groups: Vec<(String, Vec<String>)> = tree
            .groups(files.to_vec())
            .unwrap()
            .into_iter()
            .map(|group| {
                let rels = group
                    .files
                    .iter()
                    .map(|file| group.home.rel(file))
                    .collect();
                (crate::engine::relative(&root, group.home.key()), rels)
            })
            .collect();
        assert_eq!(
            groups,
            [
                (
                    "pkg".to_owned(),
                    vec![
                        "pkg/src/b.ts".to_owned(),
                        "pkg/c.ts".to_owned(),
                        "pkg/src/d.ts".to_owned()
                    ]
                ),
                (String::new(), vec!["a.ts".to_owned(), "b.ts".to_owned()]),
            ]
        );
    }

    #[test]
    fn config_names_ignore_case_only_where_the_file_system_does() {
        assert!(super::is_config_name("rasp.toml", false));
        assert!(super::is_config_name(".rasp.toml", false));
        assert!(!super::is_config_name("Rasp.toml", false));
        assert!(super::is_config_name("Rasp.toml", true));
        assert!(super::is_config_name(".RASP.TOML", true));
        assert!(!super::is_config_name("rasp.json", true));
    }

    #[test]
    fn parses_levels_tables_and_overrides() {
        let text = r#"
preset = "strict"
[rules]
no-em-dash = "error"
max-lines = { level = "warn", max = 500 }
[[overrides]]
files = ["tests/**"]
rules = { debug-leftovers = "off" }
[[custom]]
id = "no-any"
pattern = "as any"
message = "avoid any"
files = ["*.ts"]
"#;
        let config = Config::parse(text, Path::new("rasp.toml")).unwrap();
        assert_eq!(config.preset, Preset::Strict, "preset");
        assert!(
            matches!(
                config.setting("no-em-dash"),
                Some(RuleSetting::Level(Severity::Error))
            ),
            "level"
        );
        let max = config
            .setting("max-lines")
            .and_then(RuleSetting::options)
            .and_then(|o| o.get("max"))
            .and_then(toml::Value::as_integer);
        assert_eq!(max, Some(500), "option");
        assert_eq!(config.overrides.len(), 1, "override");
        assert_eq!(config.custom.len(), 1, "custom");
        assert!(config.agents.autofix, "autofix defaults on");
        let off = Config::parse("[agents]\nautofix = false", Path::new("x")).unwrap();
        assert!(!off.agents.autofix, "autofix off");
    }

    #[test]
    fn a_level_reads_warning_as_well_as_warn() {
        let text = r#"
[rules]
no-em-dash = "warning"
max-lines = { level = "warning", max = 500 }
[[overrides]]
files = ["tests/**"]
rules = { debug-leftovers = "warning" }
[[custom]]
id = "no-any"
pattern = "as any"
message = "avoid any"
level = "warning"
"#;
        let config = Config::parse(text, Path::new("rasp.toml")).unwrap();
        assert_eq!(
            config.setting("no-em-dash").and_then(RuleSetting::level),
            Some(Severity::Warn)
        );
        assert_eq!(
            config.setting("max-lines").and_then(RuleSetting::level),
            Some(Severity::Warn)
        );
        assert_eq!(
            config.overrides[0]
                .rules
                .get("debug-leftovers")
                .and_then(RuleSetting::level),
            Some(Severity::Warn)
        );
        assert_eq!(config.custom[0].level, Severity::Warn);
    }

    #[test]
    fn a_bare_config_file_name_roots_the_project_in_the_current_directory() {
        let loaded = super::load(Path::new("/"), Some(Path::new("rasp.toml"))).unwrap();
        assert_eq!(loaded.root, Path::new("."));
    }

    #[test]
    fn rejects_unknown_keys_and_bad_patterns() {
        assert!(
            Config::parse("nope = 1", Path::new("x")).is_err(),
            "unknown key"
        );
        let bad = "[[custom]]\nid='x'\npattern='('\nmessage='m'";
        assert!(Config::parse(bad, Path::new("x")).is_err(), "bad regex");
    }
}
