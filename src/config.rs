use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use anyhow::{Context, Result, bail};
use globset::{Glob, GlobBuilder, GlobSet, GlobSetBuilder};
use rustc_hash::FxHashMap;
use schemars::{JsonSchema, SchemaGenerator};
use serde::{Deserialize, Deserializer};

use crate::diagnostic::Severity;
use crate::rules::CUSTOM;
use crate::tools::SwiftFormat;

pub(crate) const FILE_NAMES: [&str; 2] = ["rasp.toml", ".rasp.toml"];

pub(crate) fn is_file_name(path: &Path) -> bool {
    path.file_name().is_some_and(names_a_file)
}

pub(crate) fn names_a_file(name: &OsStr) -> bool {
    name.as_encoded_bytes()
        .last()
        .is_some_and(|last| last.eq_ignore_ascii_case(&b'l'))
        && name
            .to_str()
            .is_some_and(|name| is_config_name(name, cfg!(any(target_os = "macos", windows))))
}

static NAMED: OnceLock<PathBuf> = OnceLock::new();

pub(crate) fn named<'a>() -> Option<&'a Path> {
    NAMED.get().map(PathBuf::as_path)
}

pub(crate) const STAND_IN: &str = "RASP_CONFIG_STAND_IN";

#[derive(Debug)]
struct StandIn {
    folder: PathBuf,
    file: PathBuf,
}

static STANDS_IN: OnceLock<Option<StandIn>> = OnceLock::new();

impl StandIn {
    fn of(file: &Path) -> Option<Self> {
        let folder = dunce::canonicalize(file.parent()?).ok()?;
        let file = folder.join(file.file_name()?);
        Some(Self { folder, file })
    }
}

fn known_stand_in() -> Option<&'static StandIn> {
    let told = || StandIn::of(Path::new(&std::env::var_os(STAND_IN)?));
    STANDS_IN.get_or_init(told).as_ref()
}

pub(crate) fn let_stand_in(file: &Path) {
    drop(STANDS_IN.set(StandIn::of(file)));
}

pub(crate) fn stand_in() -> Option<&'static Path> {
    known_stand_in().map(|known| known.file.as_path())
}

pub(crate) fn stand_in_of(dir: &Path) -> Option<&'static Path> {
    let known = known_stand_in()?;
    let is_its_folder =
        dir == known.folder || dunce::canonicalize(dir).is_ok_and(|dir| dir == known.folder);
    is_its_folder.then_some(known.file.as_path())
}

pub(crate) fn take_named(args: Vec<OsString>, folder: &Path) -> Vec<OsString> {
    let mut rest = Vec::with_capacity(args.len());
    let mut args = args.into_iter().peekable();
    while let Some(arg) = args.next() {
        if arg == "--" {
            rest.push(arg);
            break;
        }
        let text = arg.to_str().unwrap_or_default();
        let inline = after_equals(&arg).map(|path| folder.join(path));
        if let Some(path) = inline.filter(|path| is_own(path)) {
            drop(NAMED.set(path));
            continue;
        }
        let next = args.peek().filter(|_| matches!(text, "--config" | "-c"));
        if let Some(path) = next
            .map(|path| folder.join(path))
            .filter(|path| is_own(path))
        {
            drop(args.next());
            drop(NAMED.set(path));
            continue;
        }
        rest.push(arg);
    }
    rest.extend(args);
    rest
}

#[cfg(unix)]
fn after_equals(arg: &OsStr) -> Option<&OsStr> {
    use std::os::unix::ffi::OsStrExt as _;
    let arg = arg.as_bytes();
    let path = arg.strip_prefix(b"--config=").or_else(|| {
        let path = arg.strip_prefix(b"-c").filter(|path| !path.is_empty())?;
        Some(path.strip_prefix(b"=").unwrap_or(path))
    })?;
    Some(OsStr::from_bytes(path))
}

#[cfg(not(unix))]
fn after_equals(arg: &OsStr) -> Option<&OsStr> {
    let arg = arg.to_str()?;
    let path = arg.strip_prefix("--config=").or_else(|| {
        let path = arg.strip_prefix("-c").filter(|path| !path.is_empty())?;
        Some(path.strip_prefix('=').unwrap_or(path))
    })?;
    Some(OsStr::new(path))
}

pub(crate) fn is_own(file: &Path) -> bool {
    if is_file_name(file) {
        return true;
    }
    if !is_toml(file) {
        return false;
    }
    let Ok(text) = crate::engine::read_text(file) else {
        return false;
    };
    text.parse::<toml::Table>()
        .map_or(true, |table| has_own_settings(&table))
}

pub(crate) fn is_toml(file: &Path) -> bool {
    file.extension()
        .is_some_and(|extension| extension == "toml")
}

fn has_own_settings(table: &toml::Table) -> bool {
    table.iter().any(|(key, value)| {
        let read = |value: &toml::Value| {
            let alone = toml::Table::from_iter([(key.clone(), value.clone())]);
            toml::Value::Table(alone).try_into::<Config>()
        };
        if !crate::python::is_ruff_key(key) {
            let unknown = format!("unknown field `{key}`");
            return read(value)
                .map_or_else(|error| !error.message().starts_with(&unknown), |_| true);
        }
        value.as_table().is_some_and(|section| {
            section.iter().any(|(name, value)| {
                let alone = toml::Table::from_iter([(name.clone(), value.clone())]);
                read(&toml::Value::Table(alone)).map_or_else(
                    |error| {
                        let said = error.message();
                        ![key, name]
                            .iter()
                            .any(|field| said.starts_with(&format!("unknown field `{field}`")))
                    },
                    |_| true,
                )
            })
        })
    })
}

fn is_there(file: &Path) -> bool {
    rasp_write::has_entry(file) && !file.parent().is_some_and(rasp_write::is_closed)
}

fn text_of(file: &Path) -> Result<String> {
    crate::engine::read_text(file).map_err(|error| {
        let shown = dunce::simplified(file).display();
        match std::fs::read_link(file) {
            Ok(target) if error.kind() == std::io::ErrorKind::NotFound => anyhow::anyhow!(
                "cannot read {shown}: it is a link to {}, which is not there",
                target.display()
            ),
            _ => anyhow::Error::new(error).context(format!("cannot read {shown}")),
        }
    })
}

fn file_in(dir: &Path) -> Option<PathBuf> {
    if let Some(file) = stand_in_of(dir) {
        return Some(file.to_path_buf());
    }
    let found: Vec<PathBuf> = FILE_NAMES
        .iter()
        .map(|name| dir.join(name))
        .filter(|file| is_there(file))
        .collect();
    let readable = found.iter().find(|file| file.is_file());
    readable.or_else(|| found.first()).cloned()
}

pub(crate) fn has_file(dir: &Path) -> bool {
    stand_in_of(dir).is_some() || FILE_NAMES.iter().any(|name| is_there(&dir.join(name)))
}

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
#[serde(
    untagged,
    expecting = "expected `off`, `warn` or `error`, or a table with one of them as `level` and the options of the rule"
)]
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
    #[serde(default, deserialize_with = "globs")]
    pub(crate) exclude: Vec<String>,
    #[serde(default)]
    pub(crate) vendored: bool,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Override {
    #[serde(deserialize_with = "patterns")]
    #[schemars(length(min = 1))]
    pub(crate) files: Vec<String>,
    #[serde(default)]
    pub(crate) rules: BTreeMap<String, RuleSetting>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CustomRule {
    pub(crate) id: String,
    #[serde(deserialize_with = "filled")]
    #[schemars(length(min = 1))]
    pub(crate) pattern: String,
    #[serde(deserialize_with = "filled")]
    #[schemars(length(min = 1))]
    pub(crate) message: String,
    #[serde(default, deserialize_with = "globs")]
    pub(crate) files: Vec<String>,
    #[serde(default = "default_error")]
    pub(crate) level: Severity,
    pub(crate) replace: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CiConfig {
    #[serde(default)]
    pub(crate) allow: Vec<String>,
    #[serde(default)]
    pub(crate) record: bool,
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
    #[serde(deserialize_with = "patterns")]
    #[schemars(length(min = 1))]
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
    #[schemars(with = "FmtOptions")]
    pub(crate) markdown: Option<FmtOptions>,
    #[serde(default)]
    pub(crate) css: FmtOptions,
    #[serde(default)]
    #[schemars(with = "FmtOptions")]
    pub(crate) html: Option<FmtOptions>,
    #[serde(default)]
    #[schemars(with = "FmtOptions")]
    pub(crate) yaml: Option<FmtOptions>,
    #[serde(default)]
    #[schemars(with = "FmtOptions")]
    pub(crate) toml: Option<FmtOptions>,
    #[serde(default)]
    pub(crate) graphql: FmtOptions,
    #[serde(default)]
    pub(crate) shell: crate::tools::ShellFormat,
    #[serde(default)]
    pub(crate) go: crate::tools::GoFormat,
    #[serde(default)]
    pub(crate) java: crate::tools::JavaFormat,
    pub(crate) swift: Option<SwiftFormat>,
    #[serde(skip)]
    pub(crate) ruby: crate::tools::RubySettings,
    #[serde(default)]
    pub(crate) overrides: Vec<FmtOverride>,
    #[serde(default)]
    pub(crate) off: Vec<crate::tools::Formatter>,
    pub(crate) style: Option<crate::fmt::Style>,
    #[serde(default)]
    pub(crate) whole_components: bool,
    #[serde(default, deserialize_with = "globs")]
    pub(crate) exclude: Vec<String>,
    #[serde(default)]
    pub(crate) strict: bool,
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
    pub(crate) ci: CiConfig,
    #[serde(default)]
    pub(crate) fix: crate::keep::FixConfig,
    #[serde(default)]
    pub(crate) fmt: FmtConfig,
    #[serde(default)]
    pub(crate) loc: crate::loc::LocConfig,
    #[serde(default)]
    pub(crate) lint: LintConfig,
    #[serde(default)]
    pub(crate) sql: crate::tools::SqlConfig,
    #[serde(default)]
    #[schemars(extend("propertyNames" = { "enum": crate::hooks::config::GIT_HOOKS }))]
    pub(crate) hooks: crate::hooks::config::Hooks,
    #[serde(default)]
    #[schemars(extend("propertyNames" = { "pattern": "^[^#^][^#]*$" }))]
    pub(crate) tasks: BTreeMap<String, crate::pipeline::config::Task>,
    #[serde(default)]
    pub(crate) pipelines: BTreeMap<String, crate::pipeline::config::Pipeline>,
    #[serde(default)]
    #[schemars(extend("propertyNames" = { "pattern": "^[A-Za-z0-9][A-Za-z0-9._-]*$" }))]
    pub(crate) deploy: BTreeMap<String, crate::deploy::config::Deployment>,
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
    #[serde(default)]
    #[cfg_attr(
        not(unix),
        expect(dead_code, reason = "the daemon needs a unix socket")
    )]
    pub(crate) daemon: Daemon,
    #[serde(default)]
    pub(crate) ruby: crate::tools::RubySettings,
    #[serde(default)]
    pub(crate) check: Gate,
    #[serde(default)]
    pub(crate) spell: crate::spell::settings::Settings,
    #[serde(default)]
    pub(crate) deadcode: crate::deadcode::settings::Settings,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Daemon {
    #[serde(default = "default_true")]
    #[cfg_attr(
        not(unix),
        expect(dead_code, reason = "the daemon needs a unix socket")
    )]
    pub(crate) enabled: bool,
}

impl Default for Daemon {
    fn default() -> Self {
        Self { enabled: true }
    }
}

#[derive(Debug, Clone, Copy, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Gate {
    #[serde(default)]
    pub(crate) strict: bool,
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
    pub(crate) strict: bool,
    #[serde(default)]
    pub(crate) deny_warnings: bool,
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
    pub(crate) protobuf: crate::tools::ProtobufLint,
    #[serde(default)]
    pub(crate) links: crate::tools::LinksLint,
    pub(crate) actions: Option<crate::tools::ActionsLint>,
    pub(crate) javascript: Option<crate::lint_javascript::JavascriptLint>,
    #[serde(default)]
    pub(crate) yaml: crate::tools::YamlLint,
    #[serde(default)]
    pub(crate) markdown: crate::tools::markdown::MarkdownLint,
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
        refuse_lists(&table)
            .with_context(|| format!("invalid config {}", dunce::simplified(origin).display()))?;
        #[cfg(debug_assertions)]
        let checked = toml::Value::Table(table.clone());
        let mut config: Self = toml::Value::Table(table)
            .try_into()
            .map_err(|error: toml::de::Error| anyhow::anyhow!(one_line(&error)))
            .with_context(|| format!("invalid config {}", dunce::simplified(origin).display()))?;
        config.fmt.ruby = config.ruby;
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
        if custom.contains(&"") {
            bail!("the `id` of a [[custom]] rule may not be empty");
        }
        check_rules(&self.rules, " in [rules]", &custom)?;
        for item in &self.overrides {
            check_rules(&item.rules, " in [[overrides]] rules", &custom)?;
        }
        self.fmt.swift.iter().try_for_each(SwiftFormat::check)?;
        crate::deploy::config::validate(&self.deploy)?;
        self.deadcode.validate()?;
        self.spell.validate()?;
        if let Some(actions) = &self.lint.actions {
            actions.validate()?;
        }
        if let Some(javascript) = &self.lint.javascript {
            javascript.validate()?;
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

    pub(crate) fn custom_setting(&self, id: &str) -> Option<&RuleSetting> {
        self.rules
            .get(&format!("{CUSTOM}{id}"))
            .or_else(|| self.rules.get(id))
    }
}

fn check_rules(rules: &BTreeMap<String, RuleSetting>, place: &str, custom: &[&str]) -> Result<()> {
    crate::rules::check_ids(rules.keys(), place, custom)?;
    for (rule, setting) in rules {
        if let Some(options) = setting.options() {
            crate::rules::check_options(rule, options, place)?;
        }
        if let Some(id) = rule.strip_prefix(CUSTOM)
            && !crate::rules::is_built_in(id)
            && rules.contains_key(id)
        {
            bail!("`{rule}` and `{id}`{place} are the same rule; keep one of them");
        }
    }
    Ok(())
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
    if let Some(path) = explicit.or_else(named) {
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
        if let Some(candidate) = file_in(current) {
            let text = text_of(&candidate)?;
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

fn forget_other_spellings(base: &mut toml::Table, layer: &toml::Table) {
    let Some(known) = base.get_mut("rules").and_then(toml::Value::as_table_mut) else {
        return;
    };
    for rule in layer
        .get("rules")
        .and_then(toml::Value::as_table)
        .into_iter()
        .flat_map(toml::Table::keys)
    {
        let id = rule.strip_prefix(CUSTOM).unwrap_or(rule);
        if crate::rules::is_built_in(id) {
            continue;
        }
        let other = if id == rule {
            format!("{CUSTOM}{id}")
        } else {
            id.to_owned()
        };
        drop(known.remove(&other));
    }
}

fn merged(tables: impl DoubleEndedIterator<Item = toml::Table>) -> toml::Table {
    let mut merged = toml::Table::new();
    for layer in tables.rev() {
        forget_other_spellings(&mut merged, &layer);
        merge(&mut merged, layer, "");
    }
    merged
}

pub(crate) fn root_of(start: &Path) -> PathBuf {
    layers(start, None).map_or_else(|_| start.to_path_buf(), |layers| layers.root)
}

pub(crate) fn load(start: &Path, explicit: Option<&Path>) -> Result<Loaded> {
    let explicit = explicit.or_else(named);
    let Layers { root, files } = layers(start, explicit)?;
    let Some(origin) = files.first().map(|(origin, _)| origin.clone()) else {
        let config = Config::default();
        crate::skipped::exclude(&root, &root, GlobSet::empty());
        crate::tools::configure_sql(&root, None);
        crate::keep::start(&root, None, false);
        return Ok(Loaded { config, root });
    };
    let tables = files
        .into_iter()
        .map(|(_, table)| table)
        .collect::<Result<Vec<_>>>()?;
    let config = Config::from_table(merged(tables.into_iter()), &origin)?;
    crate::child::configure(config.limits);
    if let Ok(globs) = globset(&config.files.exclude) {
        crate::skipped::exclude(&root, &root, globs);
    }
    crate::tools::configure_sql(&root, explicit.map(|_| &config.sql));
    crate::keep::start(&root, explicit, true);
    Ok(Loaded { config, root })
}

#[derive(Debug, Clone)]
struct Layer {
    dir: PathBuf,
    file: PathBuf,
    table: toml::Table,
}

#[derive(Debug)]
pub(crate) struct Home {
    pub(crate) base: PathBuf,
    pub(crate) config: Config,
    layers: Vec<Layer>,
    excludes: GlobSet,
}

impl Home {
    fn new(base: PathBuf, layers: Vec<Layer>) -> Result<Self> {
        let config = match layers.last() {
            Some(nearest) => {
                let anchored = layers.iter().rev().map(|layer| {
                    let mut table = layer.table.clone();
                    anchor(&mut table, &glob_prefix(&base, &layer.dir));
                    anchor_lint(&mut table, &layer.dir);
                    table
                });
                Config::from_table(merged(anchored), &nearest.file)
                    .map_err(|error| in_file(error, &nearest.file))?
            }
            None => Config::default(),
        };
        let file = layers.last().map(|layer| layer.file.clone());
        Self::with(base, config, layers).map_err(|error| match file {
            Some(file) => in_file(error, &file),
            None => error,
        })
    }

    pub(crate) fn of(base: &Path, config: Config) -> Result<Self> {
        Self::with(base.to_path_buf(), config, Vec::new())
    }

    fn with(base: PathBuf, config: Config, layers: Vec<Layer>) -> Result<Self> {
        let excludes = globset(&config.files.exclude)?;
        Ok(Self {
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

    pub(crate) fn sets_in_lint(&self, language: &str, key: &str) -> &Path {
        let sets = |layer: &&Layer| {
            let lint = layer.table.get("lint").and_then(|lint| lint.get(language));
            lint.is_some_and(|options| options.get(key).is_some())
        };
        let layer = self.layers.iter().rfind(sets);
        layer.map_or(&self.base, |layer| &layer.dir)
    }

    pub(crate) fn shown_file(&self) -> String {
        self.layers.last().map_or_else(String::new, |layer| {
            dunce::simplified(&layer.file).display().to_string()
        })
    }

    pub(crate) fn rel(&self, path: &Path) -> String {
        crate::engine::relative(&self.base, path)
    }

    pub(crate) fn excludes(&self, path: &Path) -> bool {
        !self.excludes.is_empty()
            && self
                .excludes
                .is_match(path.strip_prefix(&self.base).unwrap_or(path))
    }

    pub(crate) fn excluding_file(&self, path: &Path) -> Option<&Path> {
        let excludes = |layer: &&Layer| {
            let list = layer
                .table
                .get("files")
                .and_then(|files| files.get("exclude"));
            let globs = list.and_then(toml::Value::as_array).map(|globs| {
                let globs = globs.iter().filter_map(toml::Value::as_str);
                globs.map(str::to_owned).collect::<Vec<_>>()
            });
            let rel = crate::engine::relative(&layer.dir, path);
            globs.is_some_and(|globs| globset(&globs).is_ok_and(|globs| globs.is_match(&rel)))
        };
        let layers = self.layers.iter().rev();
        let layer = layers.clone().find(excludes).or_else(|| self.layers.last());
        layer.map(|layer| layer.file.as_path())
    }

    pub(crate) fn excludes_folder(&self, folder: &Path) -> bool {
        !self.excludes.is_empty() && covers_folder(&self.excludes, &self.rel(folder))
    }

    pub(crate) fn shown(&self, root: &Path, rel: &str) -> String {
        if self.base == root {
            rel.to_owned()
        } else {
            crate::engine::relative(root, &self.base.join(rel))
        }
    }
}

fn in_file(error: anyhow::Error, file: &Path) -> anyhow::Error {
    let context = format!("invalid config {}", dunce::simplified(file).display());
    if error.to_string() == context {
        error
    } else {
        error.context(context)
    }
}

#[derive(Debug)]
pub(crate) struct Group {
    pub(crate) home: Arc<Home>,
    pub(crate) files: Vec<PathBuf>,
}

fn holds(dir: &Path, file: &Path) -> bool {
    let separator = |byte: &u8| *byte == b'/' || (cfg!(windows) && *byte == b'\\');
    file.as_os_str()
        .as_encoded_bytes()
        .strip_prefix(dir.as_os_str().as_encoded_bytes())
        .and_then(<[u8]>::split_first)
        .is_some_and(|(first, name)| separator(first) && !name.iter().any(separator))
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
        let single = match explicit.or_else(named) {
            Some(path) => {
                let text = crate::engine::read_text(path)
                    .with_context(|| format!("cannot read {}", path.display()))?;
                let mut table = table(&text, path)?;
                anchor_lint(&mut table, root);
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
                Some(self.home(parent)?)
            }
            _ => None,
        };
        let own = file_in(dir);
        let home = match (own, above) {
            (Some(file), above) if !self.skips(dir, above.as_deref()) => {
                let home = Self::layered(dir, file, above.as_deref());
                Arc::new(home.map_err(|error| self.name_the_way_out(dir, error))?)
            }
            (_, Some(above)) => above,
            (_, None) => Arc::clone(&self.fallback),
        };
        Ok(Arc::clone(
            self.homes
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .entry(dir.as_os_str().to_owned())
                .or_insert(home),
        ))
    }

    fn name_the_way_out(&self, dir: &Path, error: anyhow::Error) -> anyhow::Error {
        if !self.inside(dir) {
            return error;
        }
        let folder = crate::engine::relative(&self.root, dir);
        let glob = globset::escape(&folder);
        error.context(format!(
            "cannot check {folder}; to leave the folder out, add `{glob}/**` to `exclude` under [files] in the rasp.toml above it"
        ))
    }

    pub(crate) fn homes(&self) -> Vec<Arc<Home>> {
        let homes = self.homes.lock();
        homes
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .values()
            .cloned()
            .collect()
    }

    fn inside(&self, dir: &Path) -> bool {
        crate::engine::plain_below(&self.root, dir).is_some()
            || dir != self.root && dir.starts_with(&self.root)
    }

    fn skips(&self, dir: &Path, above: Option<&Home>) -> bool {
        const ANY_FILE: &str = "_";
        !self.root.starts_with(dir) && above.is_some_and(|home| home.excludes(&dir.join(ANY_FILE)))
    }

    fn layered(dir: &Path, file: PathBuf, above: Option<&Home>) -> Result<Home> {
        let text = text_of(&file)?;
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
        });
        let home = Home::new(base, layers)?;
        crate::skipped::exclude(home.key(), &home.base, home.excludes.clone());
        Ok(home)
    }

    pub(crate) fn one_group(&self, mut files: Vec<PathBuf>) -> Result<Vec<Group>> {
        let home = self.home(&self.root)?;
        if !home.excludes.is_empty() {
            files.retain(|file| !home.excludes(file));
        }
        Ok(if files.is_empty() {
            Vec::new()
        } else {
            vec![Group { home, files }]
        })
    }

    pub(crate) fn groups(&self, files: Vec<PathBuf>) -> Result<Vec<Group>> {
        self.grouped(files, true)
    }

    pub(crate) fn partition(&self, files: Vec<PathBuf>) -> Result<Vec<Group>> {
        self.grouped(files, false)
    }

    fn grouped(&self, files: Vec<PathBuf>, exclude: bool) -> Result<Vec<Group>> {
        let mut groups: Vec<Group> = Vec::new();
        let mut last: Option<(PathBuf, Arc<Home>, usize)> = None;
        for file in files {
            if last.as_ref().is_none_or(|(dir, ..)| !holds(dir, &file)) {
                let dir = file.parent().unwrap_or(&self.root);
                let home = self.home(dir)?;
                let at = groups
                    .iter()
                    .position(|group| Arc::ptr_eq(&group.home, &home))
                    .unwrap_or(groups.len());
                last = Some((dir.to_path_buf(), home, at));
            }
            let Some((_, home, at)) = &last else {
                continue;
            };
            if exclude && home.excludes(&file) {
                continue;
            }
            if *at == groups.len() {
                groups.push(Group {
                    home: Arc::clone(home),
                    files: Vec::new(),
                });
            }
            if let Some(group) = groups.get_mut(*at) {
                group.files.push(file);
            }
        }
        Ok(groups)
    }
}

fn glob_prefix(base: &Path, dir: &Path) -> String {
    let Ok(rel) = dir.strip_prefix(base) else {
        return String::new();
    };
    rel.components()
        .map(|part| globset::escape(&part.as_os_str().to_string_lossy()))
        .collect::<Vec<_>>()
        .join("/")
}

pub(crate) fn anchored(prefix: &str, pattern: &str) -> String {
    let bare = pattern.trim_start_matches("./");
    let is_at_the_top = bare.len() < pattern.len();
    let pattern = bare;
    if prefix.is_empty() {
        pattern.to_owned()
    } else if is_at_the_top || pattern.contains('/') || pattern.starts_with("**") {
        format!("{prefix}/{pattern}")
    } else {
        format!("{prefix}/**/{pattern}")
    }
}

fn below(prefix: &str, pattern: &str) -> String {
    if let Some(taken_back) = pattern.strip_prefix('!') {
        return format!("!{}", below(prefix, taken_back));
    }
    if let Some(rest) = from_its_folder(pattern) {
        return format!("/{prefix}/{rest}");
    }
    let name = pattern.trim_end_matches('/');
    if name.contains('/') || name.starts_with("**") {
        format!("{prefix}/{pattern}")
    } else {
        format!("{prefix}/**/{pattern}")
    }
}

fn anchor(table: &mut toml::Table, prefix: &str) {
    if prefix.is_empty() {
        return;
    }
    if let Some(toml::Value::Table(files)) = table.get_mut("files") {
        anchor_list(files, "exclude", prefix, below);
    }
    if let Some(toml::Value::Table(spell)) = table.get_mut("spell") {
        anchor_list(spell, "exclude", prefix, below);
    }
    for key in ["overrides", "custom"] {
        for entry in entries(table, key) {
            anchor_list(entry, "files", prefix, below);
        }
    }
    if let Some(toml::Value::Table(fmt)) = table.get_mut("fmt") {
        anchor_list(fmt, "exclude", prefix, below);
        for entry in entries(fmt, "overrides") {
            anchor_list(entry, "files", prefix, anchored);
            anchor_list(entry, "exclude_files", prefix, anchored);
        }
    }
    allow_below(table, prefix);
    for entry in entries(table, "overrides") {
        allow_below(entry, prefix);
    }
}

fn allow_below(table: &mut toml::Table, prefix: &str) {
    if let Some(toml::Value::Array(paths)) = table
        .get_mut("rules")
        .and_then(toml::Value::as_table_mut)
        .and_then(|rules| rules.get_mut("debug-leftovers"))
        .and_then(toml::Value::as_table_mut)
        .and_then(|options| options.get_mut("allow_paths"))
    {
        for path in paths {
            if let toml::Value::String(text) = path {
                *text = format!("{prefix}/{text}");
            }
        }
    }
}

const LINT_PATHS: [(&str, &str); 3] = [
    ("cpp", "compile_commands"),
    ("java", "config"),
    ("terraform", "config"),
];

fn anchor_lint(table: &mut toml::Table, dir: &Path) {
    let Some(toml::Value::Table(lint)) = table.get_mut("lint") else {
        return;
    };
    let dir = dunce::simplified(dir);
    for (language, key) in LINT_PATHS {
        if let Some(toml::Value::String(path)) = lint
            .get_mut(language)
            .and_then(toml::Value::as_table_mut)
            .and_then(|options| options.get_mut(key))
        {
            *path = dir.join(&*path).to_string_lossy().into_owned();
        }
    }
    if let Some(toml::Value::String(against)) = lint
        .get_mut("protobuf")
        .and_then(toml::Value::as_table_mut)
        .and_then(|options| options.get_mut("against"))
        && crate::tools::names_a_folder(against)
    {
        let folder =
            crate::engine::without_parents(&dir.join(&*against).components().collect::<PathBuf>());
        *against = folder.to_string_lossy().into_owned();
    }
    if let Some(toml::Value::Table(python)) = lint.get_mut("python") {
        let base = globset::escape(&dir.to_string_lossy());
        anchor_ruff(python, &base);
        for key in ["lint", "format"] {
            if let Some(toml::Value::Table(section)) = python.get_mut(key) {
                anchor_ruff(section, &base);
            }
        }
    }
}

const RUFF_EXCLUDES: [&str; 2] = ["exclude", "extend-exclude"];
const RUFF_INCLUDES: [&str; 2] = ["include", "extend-include"];
const RUFF_GLOB_TABLES: [&str; 3] = [
    "per-file-ignores",
    "extend-per-file-ignores",
    "per-file-target-version",
];

const RUFF_FOLDERS: [&str; 2] = ["src", "namespace-packages"];

fn anchor_ruff(options: &mut toml::Table, base: &str) {
    for key in RUFF_FOLDERS {
        if let Some(toml::Value::Array(folders)) = options.get_mut(key) {
            for folder in folders {
                if let toml::Value::String(text) = folder
                    && !Path::new(&*text).is_absolute()
                {
                    let below = text.trim_start_matches("./");
                    *text = if matches!(below, "" | ".") {
                        base.to_owned()
                    } else {
                        format!("{base}/{below}")
                    };
                }
            }
        }
    }
    for key in RUFF_EXCLUDES {
        if let Some(toml::Value::Array(patterns)) = options.get_mut(key) {
            patterns.retain_mut(|pattern| {
                let toml::Value::String(text) = pattern else {
                    return true;
                };
                below_folder(base, text).is_some_and(|below| {
                    *text = below;
                    true
                })
            });
        }
    }
    for key in RUFF_INCLUDES {
        if let Some(toml::Value::Array(patterns)) = options.get_mut(key) {
            for pattern in patterns {
                if let toml::Value::String(text) = pattern {
                    *text = from_folder(base, text);
                }
            }
        }
    }
    for key in RUFF_GLOB_TABLES {
        if let Some(toml::Value::Table(patterns)) = options.get_mut(key) {
            *patterns = std::mem::take(patterns)
                .into_iter()
                .map(|(pattern, value)| (from_folder(base, &pattern), value))
                .collect();
        }
    }
}

fn from_folder(base: &str, pattern: &str) -> String {
    let (not, glob) = pattern
        .strip_prefix('!')
        .map_or(("", pattern), |glob| ("!", glob));
    if !glob.contains('/') || glob.starts_with("**/") || Path::new(glob).is_absolute() {
        return pattern.to_owned();
    }
    format!("{not}{base}/{}", glob.trim_start_matches("./"))
}

fn below_folder(base: &str, pattern: &str) -> Option<String> {
    let glob = pattern.trim_start_matches("./");
    if matches!(glob, "" | ".") {
        return None;
    }
    Some(if pattern.contains('/') {
        from_folder(base, pattern)
    } else {
        format!("{base}/**/{pattern}")
    })
}

fn entries<'a>(table: &'a mut toml::Table, key: &str) -> impl Iterator<Item = &'a mut toml::Table> {
    let items = match table.get_mut(key) {
        Some(toml::Value::Array(items)) => items.as_mut_slice(),
        _ => &mut [],
    };
    items.iter_mut().filter_map(toml::Value::as_table_mut)
}

fn anchor_list(table: &mut toml::Table, key: &str, prefix: &str, place: fn(&str, &str) -> String) {
    if let Some(toml::Value::Array(patterns)) = table.get_mut(key) {
        for pattern in patterns {
            if let toml::Value::String(text) = pattern {
                *text = place(prefix, text);
            }
        }
    }
}

#[derive(Debug)]
pub(crate) struct Own<T> {
    pub(crate) dir: PathBuf,
    pub(crate) file: PathBuf,
    pub(crate) settings: T,
}

pub(crate) fn own_table<T: serde::de::DeserializeOwned>(
    start: &Path,
    explicit: Option<&Path>,
    name: &str,
) -> Result<Option<Own<T>>> {
    for (file, table) in layers(start, explicit)?.files {
        let table = table?;
        if !table.contains_key(name) {
            continue;
        }
        let dir = file.parent().unwrap_or(start).to_path_buf();
        let found = section(vec![(file.clone(), Ok(table))], name)?;
        return Ok(found.map(|settings| Own {
            dir,
            file,
            settings,
        }));
    }
    Ok(None)
}

pub(crate) fn table_in<T: serde::de::DeserializeOwned>(
    file: &Path,
    path: &[&str],
) -> Result<Option<T>> {
    let text = crate::engine::read_text(file)
        .with_context(|| format!("cannot read {}", file.display()))?;
    let mut value = toml::Value::Table(table(&text, file)?);
    for key in path {
        let next = value.as_table_mut().and_then(|table| table.remove(*key));
        let Some(next) = next else {
            return Ok(None);
        };
        value = next;
    }
    value
        .try_into()
        .map(Some)
        .map_err(|error: toml::de::Error| anyhow::anyhow!(one_line(&error)))
        .with_context(|| format!("invalid [{}]", path.join(".")))
}

fn written(file: &Path) -> Option<toml::Table> {
    table(&crate::engine::read_text(file).ok()?, file).ok()
}

pub(crate) fn is_root(file: &Path) -> bool {
    written(file).is_some_and(|table| table.get("root") == Some(&toml::Value::Boolean(true)))
}

pub(crate) fn names_a_preset(file: &Path) -> bool {
    written(file).is_some_and(|table| table.contains_key("preset"))
}

pub(crate) fn preset_of(file: &Path) -> Preset {
    let above = || {
        let layers = layers(file.parent()?, named()).ok()?;
        let mut tables = layers.files.into_iter().filter_map(|(_, table)| table.ok());
        tables.find_map(|table| table.get("preset")?.clone().try_into().ok())
    };
    above().unwrap_or_default()
}

pub(crate) fn schema_settings(
    start: &Path,
    explicit: Option<&Path>,
) -> Result<(Result<crate::schema::SchemaConfig>, PathBuf)> {
    let Layers { root, files } = layers(start, explicit)?;
    Ok((
        section(files, "schema").map(Option::unwrap_or_default),
        root,
    ))
}

const TABLES: &[&str] = &[
    "agents",
    "audit",
    "audit.web",
    "audit.web.budgets",
    "audit.web.budgets.desktop",
    "audit.web.budgets.desktop.resources.*",
    "audit.web.budgets.mobile",
    "audit.web.budgets.mobile.resources.*",
    "audit.web.budgets.resources.*",
    "audit.web.group-budgets.*",
    "audit.web.group-budgets.*.desktop",
    "audit.web.group-budgets.*.desktop.resources.*",
    "audit.web.group-budgets.*.mobile",
    "audit.web.group-budgets.*.mobile.resources.*",
    "audit.web.group-budgets.*.resources.*",
    "audit.web.page-budgets.*",
    "audit.web.page-budgets.*.desktop",
    "audit.web.page-budgets.*.desktop.resources.*",
    "audit.web.page-budgets.*.mobile",
    "audit.web.page-budgets.*.mobile.resources.*",
    "audit.web.page-budgets.*.resources.*",
    "audit.web.regression",
    "audit.web.site-budgets",
    "audit.web.site-budgets.desktop",
    "audit.web.site-budgets.desktop.resources.*",
    "audit.web.site-budgets.mobile",
    "audit.web.site-budgets.mobile.resources.*",
    "audit.web.site-budgets.resources.*",
    "audit.web.static",
    "audit.web.static.limits",
    "check",
    "ci",
    "custom.[]",
    "daemon",
    "deadcode",
    "deadcode.ignore_issues",
    "deadcode.paths",
    "deadcode.plugins",
    "deadcode.rules",
    "deadcode.workspaces.*",
    "deadcode.workspaces.*.ignore_issues",
    "deadcode.workspaces.*.paths",
    "deadcode.workspaces.*.plugins",
    "doctor",
    "doctor.packs.[]",
    "env",
    "env.vars.*",
    "files",
    "fix",
    "fmt",
    "fmt.css",
    "fmt.go",
    "fmt.graphql",
    "fmt.html",
    "fmt.java",
    "fmt.javascript",
    "fmt.json",
    "fmt.markdown",
    "fmt.overrides.[]",
    "fmt.overrides.[].options",
    "fmt.python",
    "fmt.shell",
    "fmt.swift",
    "fmt.swift.file_scoped_declaration_privacy",
    "fmt.swift.no_assignment_in_expressions",
    "fmt.swift.ordered_imports",
    "fmt.swift.rules",
    "fmt.toml",
    "fmt.yaml",
    "hooks.*",
    "hooks.*.commands.[]",
    "hooks.*.conventional",
    "i18n",
    "i18n.extract",
    "i18n.translate",
    "i18n.translate.agents.*",
    "i18n.usage",
    "limits",
    "lint",
    "lint.actions",
    "lint.actions.ignore",
    "lint.cpp",
    "lint.java",
    "lint.javascript",
    "lint.javascript.categories",
    "lint.javascript.env",
    "lint.javascript.globals",
    "lint.javascript.overrides.[]",
    "lint.javascript.overrides.[].env",
    "lint.javascript.overrides.[].globals",
    "lint.javascript.overrides.[].rules",
    "lint.javascript.overrides.[].rules.*",
    "lint.javascript.rules",
    "lint.javascript.rules.*",
    "lint.javascript.settings",
    "lint.links",
    "lint.markdown",
    "lint.markdown.rules",
    "lint.markdown.rules.*",
    "lint.protobuf",
    "lint.terraform",
    "lint.yaml",
    "lint.yaml.rules",
    "lint.yaml.rules.*",
    "loc",
    "overrides.[]",
    "overrides.[].rules.*",
    "pipelines.*",
    "ruby",
    "rules.*",
    "schema",
    "schema.mappings.[]",
    "schema.rules.[]",
    "schema.rules.[].shape.*",
    "schema.rules.[].shape.*.items",
    "schema.rules.[].shape.*.keys",
    "schema.rules.[].shape.*.of.[]",
    "schema.rules.[].shape.*.shape.*",
    "spell",
    "spell.corrections",
    "spell.identifier_corrections",
    "spell.types",
    "spell.types.*",
    "spell.types.*.corrections",
    "spell.types.*.identifier_corrections",
    "sql",
    "tasks.*",
];

fn tables_of(name: &str) -> Vec<&'static str> {
    let is_of_it = |known: &&str| {
        let below = known.strip_prefix(name);
        below.is_some_and(|below| below.is_empty() || below.starts_with('.'))
    };
    TABLES.iter().copied().filter(is_of_it).collect()
}

fn is_a_table(path: &[&str], tables: &[&str]) -> bool {
    tables.iter().any(|known| {
        let mut parts = known.split('.');
        let mut path = path.iter();
        path.by_ref().all(|key| {
            let part = parts.next();
            part == Some(key) || part == Some("*")
        }) && parts.next().is_none()
    })
}

fn refuse_lists(table: &toml::Table) -> Result<()> {
    table
        .iter()
        .try_for_each(|(name, value)| refuse_list(value, &mut vec![name], &tables_of(name)))
}

fn refuse_list<'t>(value: &'t toml::Value, path: &mut Vec<&'t str>, tables: &[&str]) -> Result<()> {
    match value {
        toml::Value::Table(table) => {
            for (key, value) in table {
                path.push(key);
                refuse_list(value, path, tables)?;
                _ = path.pop();
            }
            Ok(())
        }
        toml::Value::Array(_) if is_a_table(path, tables) => {
            let place = path.join(".").replace(".[]", "");
            bail!("invalid type: a list, expected a table in [{place}]")
        }
        toml::Value::Array(items) => {
            path.push("[]");
            for item in items {
                refuse_list(item, path, tables)?;
            }
            _ = path.pop();
            Ok(())
        }
        _ => Ok(()),
    }
}

fn section<T: serde::de::DeserializeOwned>(
    files: Vec<(PathBuf, Result<toml::Table>)>,
    name: &str,
) -> Result<Option<T>> {
    let origin = files.first().map(|(origin, _)| origin.clone());
    let tables = files
        .into_iter()
        .map(|(_, table)| table)
        .collect::<Result<Vec<_>>>()?;
    let Some(section) = merged(tables.into_iter()).remove(name) else {
        return Ok(None);
    };
    refuse_list(&section, &mut vec![name], &tables_of(name))?;
    section
        .try_into()
        .map(Some)
        .map_err(|error: toml::de::Error| {
            let origin = origin.unwrap_or_default();
            anyhow::anyhow!(
                "invalid [{name}] in {}: {}",
                dunce::simplified(&origin).display(),
                one_line(&error)
            )
        })
}

fn one_line(error: &toml::de::Error) -> String {
    let text = error
        .to_string()
        .replace("a nonzero usize", "a whole number of 1 or more")
        .replace("a nonzero u64", "a whole number of 1 or more")
        .replace("expected usize", "expected a whole number of 0 or more")
        .replace("expected u64", "expected a whole number of 0 or more")
        .replace(
            "invalid type: unit variant, expected string only",
            "expected one of the names of this setting in quotes",
        );
    let text = text.trim_end();
    let hint = meant(text);
    match text.rsplit_once("\nin `") {
        Some((message, keys)) if !message.contains('\n') => {
            format!("{message} in [{}]{hint}", keys.trim_end_matches('`'))
        }
        _ => format!("{text}{hint}"),
    }
}

fn meant(message: &str) -> String {
    let unknown = message
        .split_once("unknown field `")
        .or_else(|| message.split_once("unknown variant `"))
        .and_then(|(_, rest)| rest.split_once('`'));
    unknown.map_or_default(|(name, rest)| {
        if rest.contains("\nin `fmt.off") && LANGUAGES.contains(&name) {
            return format!(
                " (`off` takes names of formatters; set `enabled = false` under [fmt.{name}] instead)"
            );
        }
        if let Some((_, expected)) = rest.split_once("expected one of ") {
            let expected = expected.lines().next().unwrap_or_default();
            let names: Vec<&str> = expected.split('`').skip(1).step_by(2).collect();
            return crate::rules::closest(name, &names);
        }
        if rest.contains("expected `") {
            return String::new();
        }
        let place = rest.rsplit_once("\nin `").map_or("", |(_, place)| place);
        let names = keys_at(place.trim_end_matches('`'));
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        crate::rules::closest(name, &names)
    })
}

const LANGUAGES: [&str; 9] = [
    "python",
    "javascript",
    "json",
    "markdown",
    "css",
    "html",
    "yaml",
    "toml",
    "graphql",
];

fn keys_at(place: &str) -> Vec<String> {
    let schema = schema();
    let resolved = |at: &serde_json::Value| {
        let name = at.get("$ref").and_then(serde_json::Value::as_str);
        name.and_then(|name| schema.pointer(name.trim_start_matches('#')))
            .unwrap_or(at)
            .clone()
    };
    let mut at = schema.clone();
    for key in place.split('.').filter(|key| !key.is_empty()) {
        let Some(next) = at.get("properties").and_then(|known| known.get(key)) else {
            return Vec::new();
        };
        at = resolved(next);
    }
    let known = at.get("properties").and_then(serde_json::Value::as_object);
    known.map_or_default(|known| known.keys().cloned().collect())
}

fn table(text: &str, origin: &Path) -> Result<toml::Table> {
    text.parse::<toml::Table>()
        .with_context(|| format!("invalid config {}", dunce::simplified(origin).display()))
}

const CONCATENATED: &[&str] = &[
    "overrides",
    "custom",
    "files.exclude",
    "fmt.exclude",
    "fmt.overrides",
    "spell.exclude",
    "spell.words",
    "spell.identifiers",
    "spell.ignore_patterns",
    "spell.ignore_word_patterns",
    "spell.ignore_identifier_patterns",
    "schema.mappings",
    "schema.rules",
    "i18n.exclude",
];

fn adds_up(path: &str) -> bool {
    let of_a_type = path
        .strip_prefix("spell.types.")
        .and_then(|rest| rest.rsplit_once('.'));
    of_a_type.map_or_else(
        || CONCATENATED.contains(&path),
        |(_, key)| key == "files" || CONCATENATED.contains(&format!("spell.{key}").as_str()),
    )
}

fn merge(base: &mut toml::Table, layer: toml::Table, prefix: &str) {
    for (key, value) in layer {
        let path = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{prefix}.{key}")
        };
        if key == "root" && prefix.is_empty() && value.is_bool() {
            continue;
        }
        match (base.get_mut(&key), value) {
            (Some(toml::Value::Table(existing)), toml::Value::Table(incoming)) => {
                merge(existing, incoming, &path);
            }
            (Some(toml::Value::Array(existing)), toml::Value::Array(incoming))
                if adds_up(&path) =>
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
#[serde(untagged, expecting = "expected a string or a list of strings")]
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

pub(crate) fn patterns<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<String>, D::Error> {
    named_files(Vec::deserialize(deserializer)?)
}

pub(crate) fn one_or_more<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<String>, D::Error> {
    named_files(one_or_many(deserializer)?)
}

pub(crate) fn filled<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let text = String::deserialize(deserializer)?;
    if text.is_empty() {
        return Err(serde::de::Error::custom(
            "an empty text (it needs at least one character)",
        ));
    }
    Ok(text)
}

fn named_files<E: serde::de::Error>(files: Vec<String>) -> Result<Vec<String>, E> {
    if files.is_empty() {
        return Err(E::custom(
            "an empty list of files (name at least one glob, such as `src/**`)",
        ));
    }
    filled_globs(files)
}

fn filled_globs<E: serde::de::Error>(globs: Vec<String>) -> Result<Vec<String>, E> {
    if globs.iter().any(|glob| glob.trim().is_empty()) {
        return Err(E::custom(
            "an empty glob, which matches no file (`**` matches every file)",
        ));
    }
    Ok(globs)
}

pub(crate) fn globs<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<String>, D::Error> {
    filled_globs(Vec::deserialize(deserializer)?)
}

type NameOfSchema = fn() -> Cow<'static, str>;

const APART: [(&str, NameOfSchema); 2] = [
    (
        "lint.yaml",
        <crate::tools::YamlLint as JsonSchema>::schema_name,
    ),
    (
        "lint.markdown",
        <crate::tools::markdown::MarkdownLint as JsonSchema>::schema_name,
    ),
];

pub(crate) fn tables_apart(is_set: impl Fn(&str, &str) -> bool) -> impl Iterator<Item = String> {
    APART
        .iter()
        .filter(move |(table, _)| {
            let place = table.split_once('.');
            place.is_some_and(|(above, name)| is_set(above, name))
        })
        .map(|(table, _)| (*table).to_owned())
}

pub(crate) fn schema() -> serde_json::Value {
    schemars::schema_for!(Config).to_value()
}

fn schema_without(is_left_out: impl Fn(&str) -> bool) -> serde_json::Value {
    let mut generator = SchemaGenerator::default();
    for (_, name) in APART.iter().filter(|(table, _)| is_left_out(table)) {
        let known = generator.definitions_mut();
        drop(known.insert(name().into_owned(), serde_json::Value::Bool(true)));
    }
    generator.into_root_schema_for::<Config>().to_value()
}

pub(crate) fn schema_of(tables: &[String]) -> serde_json::Value {
    let mut schema = schema_without(|table| tables.iter().all(|named| named != table));
    let Some(root) = schema.as_object_mut() else {
        return schema;
    };
    if let Some(known) = root
        .get_mut("properties")
        .and_then(serde_json::Value::as_object_mut)
    {
        for (name, table) in known.iter_mut() {
            if !tables.contains(name) {
                *table = serde_json::Value::Bool(true);
            }
        }
    }
    let Some(serde_json::Value::Object(mut all)) = root.remove("$defs") else {
        return schema;
    };
    let mut names = Vec::new();
    for part in root.values() {
        definitions(part, &mut names);
    }
    let mut used = serde_json::Map::new();
    while let Some(name) = names.pop() {
        if let Some(definition) = all.remove(&name) {
            definitions(&definition, &mut names);
            drop(used.insert(name, definition));
        }
    }
    drop(root.insert("$defs".to_owned(), used.into()));
    schema
}

fn definitions(part: &serde_json::Value, names: &mut Vec<String>) {
    match part {
        serde_json::Value::Object(fields) => {
            let name = fields
                .get("$ref")
                .and_then(serde_json::Value::as_str)
                .and_then(|place| place.strip_prefix("#/$defs/"));
            names.extend(name.map(str::to_owned));
            for part in fields.values() {
                definitions(part, names);
            }
        }
        serde_json::Value::Array(items) => {
            for part in items {
                definitions(part, names);
            }
        }
        _ => {}
    }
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
        if pattern.trim().is_empty() {
            bail!("a glob may not be empty: it matches no file");
        }
        let stays_in_folder = from_its_folder(pattern).is_some();
        for glob in exclude_globs(pattern) {
            let glob = GlobBuilder::new(&glob)
                .literal_separator(stays_in_folder)
                .build()
                .with_context(|| format!("bad glob `{pattern}`"))?;
            _ = builder.add(glob);
        }
    }
    Ok(builder.build()?)
}

pub(crate) fn covers_folder(globs: &GlobSet, folder: &str) -> bool {
    let probe = "\u{1}".repeat(64);
    if matches!(folder, "" | ".") {
        return globs.is_match(probe);
    }
    globs.is_match(format!("{folder}/{probe}"))
}

fn from_its_folder(pattern: &str) -> Option<&str> {
    pattern
        .strip_prefix("./")
        .or_else(|| pattern.strip_prefix('/'))
        .map(|rest| rest.trim_start_matches("./"))
}

pub(crate) fn has_anchored_star(pattern: &str) -> bool {
    from_its_folder(pattern).is_some_and(|rest| rest.contains(['*', '?', '[', '{']))
}

pub(crate) fn exclude_globs(pattern: &str) -> Vec<String> {
    let anchored = from_its_folder(pattern);
    let folder = anchored.unwrap_or(pattern).trim_end_matches('/');
    if matches!(folder, "" | ".") {
        return Vec::new();
    }
    let whole = if anchored.is_some() || folder.contains('/') || folder.starts_with("**") {
        folder.to_owned()
    } else {
        format!("**/{folder}")
    };
    let is_folder = pattern.ends_with('/');
    let ends_open = whole.ends_with('*') && !whole.ends_with("[*]");
    if whole.ends_with("**") || (anchored.is_none() && !is_folder && ends_open) {
        vec![whole]
    } else if is_folder {
        vec![format!("{whole}/**")]
    } else {
        let below = format!("{whole}/**");
        vec![whole, below]
    }
}

pub(crate) fn key_globset(patterns: &[String]) -> Result<GlobSet> {
    let mut builder = GlobSetBuilder::new();
    for pattern in patterns {
        let whole = if pattern.contains('/') || pattern.starts_with("**") {
            pattern.trim_start_matches("./").to_owned()
        } else {
            format!("**/{pattern}")
        };
        let glob = Glob::new(&whole).with_context(|| format!("bad glob `{pattern}`"))?;
        _ = builder.add(glob);
        if !whole.contains('*') {
            _ = builder.add(Glob::new(&format!("{whole}/**"))?);
        }
    }
    Ok(builder.build()?)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Config, Preset, RuleSetting, Tree};
    use crate::diagnostic::Severity;

    #[cfg(unix)]
    #[test]
    fn a_path_after_the_equals_sign_need_not_be_utf_8() {
        use std::os::unix::ffi::OsStrExt as _;
        let arg = std::ffi::OsStr::from_bytes(b"--config=d\xff/team.toml");
        let path = super::after_equals(arg).unwrap();
        assert_eq!(path.as_bytes(), b"d\xff/team.toml");
        assert_eq!(super::after_equals("--configs=a".as_ref()), None);
        for arg in ["-c=a.toml", "-ca.toml"] {
            assert_eq!(super::after_equals(arg.as_ref()).unwrap(), "a.toml");
        }
        assert_eq!(super::after_equals("-c".as_ref()), None);
    }

    #[test]
    fn the_schema_of_one_table_knows_every_name_and_all_that_the_table_needs() {
        let whole = super::schema();
        let names = |schema: &serde_json::Value| -> Vec<String> {
            let known = schema["properties"].as_object().unwrap();
            known.keys().cloned().collect()
        };
        let apart: Vec<String> = super::tables_apart(|_, _| true).collect();
        for name in names(&whole) {
            let below = apart
                .iter()
                .filter(|table| table.starts_with(&format!("{name}.")));
            let tables: Vec<String> = below.chain([&name]).cloned().collect();
            let part = super::schema_of(&tables);
            assert_eq!(names(&part), names(&whole));
            assert_eq!(part["properties"][&name], whole["properties"][&name]);
            let mut used = Vec::new();
            super::definitions(&part, &mut used);
            for definition in used {
                assert!(part["$defs"][&definition].is_object(), "{definition}");
                assert_eq!(part["$defs"][&definition], whole["$defs"][&definition]);
            }
        }
        let empty = super::schema_of(&[]);
        assert_eq!(empty["$defs"], serde_json::json!({}));
    }

    #[test]
    fn a_table_that_is_not_named_is_left_out_of_the_schema_of_the_one_above() {
        let whole = super::schema();
        let named = ["lint", "lint.yaml"].map(str::to_owned);
        let part = super::schema_of(&named);
        assert_eq!(part["$defs"]["LintConfig"], whole["$defs"]["LintConfig"]);
        assert_eq!(part["$defs"]["YamlLint"], whole["$defs"]["YamlLint"]);
        assert_eq!(part["$defs"]["MarkdownLint"], serde_json::json!(true));
        assert!(whole["$defs"]["MarkdownLint"].is_object());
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
    fn an_excluded_folder_takes_its_files_along_however_it_is_written() {
        let hits = |pattern: &str, path: &str| {
            super::globset(&[pattern.to_owned()])
                .unwrap()
                .is_match(path)
        };
        for (pattern, path, wanted) in [
            ("data", "data/a.txt", true),
            ("data", "lib/data/deep/a.txt", true),
            ("data", "data", true),
            ("data", "mydata/a.txt", false),
            ("data", "data.txt", false),
            ("data/", "data/a.txt", true),
            ("data/", "lib/data/a.txt", true),
            ("/data", "data/a.txt", true),
            ("/data/", "lib/data/a.txt", false),
            ("./src/gen/", "src/gen/a.txt", true),
            ("./data", "data/a.txt", true),
            ("./data", "lib/data/a.txt", false),
            ("./a.js", "a.js", true),
            ("./a.js", "lib/a.js", false),
            ("test*/", "tests.txt", false),
            ("test*/", "tests/a.txt", true),
            ("test*/", "b/tests/a.txt", true),
            ("src/*/", "src/a.txt", false),
            ("src/*/", "src/a/b.txt", true),
            ("*.txt/", "a.txt", false),
            ("/*/", "a.txt", false),
            ("./*/", "a.txt", false),
            ("/*/", "a/b.txt", true),
            ("data/", "data", false),
            ("/*.js", "a.js", true),
            ("/*.js", "lib/a.js", false),
            ("./*.js", "lib/a.js", false),
            ("/lib/*.js", "lib/a.js", true),
            ("/lib/*.js", "lib/deep/a.js", false),
            ("/lib/*", "lib/deep/a.js", true),
            ("/lib/**", "lib/deep/a.js", true),
            ("/lib/**", "a/lib/a.js", false),
            ("/", "a.js", false),
            ("./", "a.js", false),
            (".", "a.js", false),
            ("*/", "a.js", false),
            ("*/", "lib/a.js", true),
            ("src/gen", "lib/src/gen/a.txt", false),
            ("**/legacy", "a/legacy/b.txt", true),
            ("*.egg-info", "x.egg-info/PKG", true),
            ("*.gen.ts", "src/a.gen.ts", true),
            ("*.gen.ts", "src/a.ts", false),
            ("fixtures/**", "fixtures/a/b.txt", true),
        ] {
            assert_eq!(hits(pattern, path), wanted, "{pattern} on {path}");
        }
    }

    #[test]
    fn a_key_with_a_slash_in_front_is_no_path() {
        let hits = |pattern: &str, key: &str| {
            super::key_globset(&[pattern.to_owned()])
                .unwrap()
                .is_match(key)
        };
        assert!(hits("/about", "/about"));
        assert!(hits("about", "about"));
        assert!(!hits("/about", "/contact"));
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
