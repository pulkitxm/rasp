mod defaults;
mod environment;
mod erb;
mod fnmatch;
mod gems;
mod loader;
mod merge;
mod obsoletion;
mod path;
mod presets;
mod registry;
mod remote;
pub(crate) mod similar;
mod standard;
mod store;
mod target_finder;
mod target_ruby;
#[cfg(test)]
mod tests;
mod validator;
mod value;
mod yaml;

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use rustc_hash::FxHashMap;

pub use environment::Environment;
pub use gems::{GemSource, GemVersion, LockedGem, Lockfile};
pub use registry::cop_names;
pub use standard::is_standard;
pub use store::ConfigStore;
pub(crate) use value::inspect_sym;
pub use value::{Map, Regexp, Value};

use crate::cops::rspec::language::Language;
use crate::cops::{Cops, is_built_in};
use crate::directive::Registry;

use loader::Context;
pub(crate) use path::slashes;
use path::{Patterns, expand, relative};
use target_ruby::{TargetRuby, lockfile_path};
use value::union;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfigError {
    NotFound(String),
    MissingGem(String),
    Syntax(String),
    Invalid(String),
    Unsupported(String),
}

impl ConfigError {
    pub fn message(&self) -> &str {
        match self {
            Self::NotFound(message)
            | Self::MissingGem(message)
            | Self::Syntax(message)
            | Self::Invalid(message)
            | Self::Unsupported(message) => message,
        }
    }

    fn within(self, path: &str) -> Self {
        let place = |message: String| format!("{path}: {message}");
        match self {
            Self::NotFound(message) => Self::NotFound(place(message)),
            Self::MissingGem(message) => Self::MissingGem(place(message)),
            Self::Syntax(message) => Self::Syntax(place(message)),
            Self::Invalid(message) => Self::Invalid(place(message)),
            Self::Unsupported(message) => Self::Unsupported(place(message)),
        }
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for ConfigError {}

#[derive(Clone, Debug, Default)]
pub struct Options {
    pub config: Option<PathBuf>,
    pub force_default_config: bool,
    pub force_exclusion: bool,
    pub ignore_parent_exclusion: bool,
    pub ignore_unrecognized_cops: bool,
    pub only_recognized_file_types: bool,
    pub enable_pending_cops: bool,
    pub disable_pending_cops: bool,
    pub enable_all_cops: bool,
    pub disable_all_cops: bool,
    pub safe: bool,
    pub preview: Option<bool>,
    pub beside_files: bool,
    pub files_from: Option<PathBuf>,
}

fn join_url(base: &str, url: &str) -> String {
    if base.is_empty() || url.contains("://") {
        return url.to_owned();
    }
    let base = base.split('#').next().unwrap_or_default();
    if url.starts_with('#') {
        return format!("{base}{url}");
    }
    let start = base.find("://").map_or(0, |at| at + 3);
    let origin = base[start..].find('/').map_or(base.len(), |at| start + at);
    if url.starts_with('/') {
        return format!("{}{url}", &base[..origin]);
    }
    let folder = base[origin..].rfind('/').map_or(origin, |at| origin + at);
    format!("{}/{url}", &base[..folder])
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unsupported {
    Plugin(String),
    RequiredFile(String),
    Cop(String),
    Erb {
        file: String,
        code: String,
    },
    Remote(String),
    GemVersion {
        gem: String,
        wanted: String,
        used: &'static str,
    },
    Pattern {
        cop: String,
        pattern: String,
    },
}

impl fmt::Display for Unsupported {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Plugin(name) => write!(f, "the extension {name}"),
            Self::RequiredFile(name) => write!(f, "the required Ruby file {name}"),
            Self::Cop(name) => write!(f, "the cop or department {name}"),
            Self::Erb { file, code } => write!(f, "{code} in {file}"),
            Self::Remote(uri) => write!(f, "the remote configuration {uri}"),
            Self::GemVersion { gem, wanted, used } => {
                write!(f, "version {wanted} of {gem}, for which {used} was used")
            }
            Self::Pattern { cop, pattern } => write!(f, "the pattern {pattern} of {cop}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Enabled {
    True,
    False,
    Pending,
}

impl Enabled {
    pub fn is_true(self) -> bool {
        self == Self::True
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CopConfig(Map);

impl CopConfig {
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0.get(key)
    }

    pub fn str(&self, key: &str) -> Option<&str> {
        self.get(key)?.as_str()
    }

    pub fn int(&self, key: &str) -> Option<i64> {
        self.get(key)?.as_int()
    }

    pub fn float(&self, key: &str) -> Option<f64> {
        self.get(key)?.as_float()
    }

    pub fn bool(&self, key: &str) -> Option<bool> {
        self.get(key)?.as_bool()
    }

    pub fn truthy(&self, key: &str) -> bool {
        self.get(key).is_some_and(Value::truthy)
    }

    pub fn strings(&self, key: &str) -> Vec<String> {
        self.get(key).map(Value::strings).unwrap_or_default()
    }

    pub fn includes(&self, key: &str, text: &str) -> bool {
        self.get(key).is_some_and(|value| value.includes(text))
    }

    pub fn map(&self, key: &str) -> Option<&Map> {
        self.get(key)?.as_map()
    }

    pub fn as_map(&self) -> &Map {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[derive(Debug, Default)]
struct Cop {
    own: OnceLock<CopConfig>,
    merged: OnceLock<CopConfig>,
    files: OnceLock<Files>,
    status: OnceLock<Enabled>,
}

#[derive(Debug, Default)]
struct Files {
    include: Option<Patterns>,
    exclude: Option<Patterns>,
}

impl Files {
    fn new(config: &CopConfig, name: &str) -> Result<Self, ConfigError> {
        let patterns = |key: &str| {
            config
                .get(key)
                .filter(|value| value.truthy())
                .map(|value| Patterns::new(value, &format!("{name}/{key}")))
                .transpose()
        };
        Ok(Self {
            include: patterns("Include")?,
            exclude: patterns("Exclude")?,
        })
    }
}

#[derive(Debug)]
pub struct Config {
    map: Map,
    all_cops: Map,
    path: Option<String>,
    cwd: String,
    files_from: String,
    has_gemfile: bool,
    base_dir: String,
    options: Options,
    cops: FxHashMap<String, Cop>,
    unlisted: CopConfig,
    files: Files,
    target_ruby: TargetRuby,
    gems: OnceLock<Option<Lockfile>>,
    rspec_language: OnceLock<Language>,
    warnings: Vec<String>,
    unsupported: Vec<Unsupported>,
    extensions: Vec<String>,
    registry: Cops,
}

impl Config {
    fn new(
        context: &Context,
        map: Map,
        path: Option<String>,
        warnings: Vec<String>,
        unsupported: Vec<Unsupported>,
        extensions: Vec<String>,
    ) -> Result<Self, ConfigError> {
        let base_dir = context.base_dir(path.as_deref());
        let target_ruby = context.lookup(&map, path.as_deref(), &base_dir).find()?;
        target_ruby.check()?;
        let all_cops = CopConfig(
            map.get("AllCops")
                .and_then(Value::as_map)
                .cloned()
                .unwrap_or_default(),
        );
        for (name, section) in &map {
            if let Value::Map(section) = section
                && (section.contains_key("Include") || section.contains_key("Exclude"))
            {
                Files::new(&CopConfig(section.clone()), name)?;
            }
        }
        let cops = map
            .keys()
            .cloned()
            .chain(cop_names().map(ToOwned::to_owned))
            .map(|name| (name, Cop::default()))
            .collect();
        let enabled = Value::Bool(!all_cops.truthy("DisabledByDefault"));
        Ok(Self {
            files: Files::new(&all_cops, "AllCops")?,
            all_cops: all_cops.0,
            map,
            path,
            files_from: context
                .options
                .files_from
                .as_deref()
                .map_or_else(|| context.cwd.clone(), slashes),
            cwd: context.cwd.clone(),
            has_gemfile: context.gemfile().is_some(),
            base_dir,
            options: context.options.clone(),
            cops,
            unlisted: CopConfig(Map::from_iter([("Enabled".to_owned(), enabled)])),
            target_ruby,
            gems: OnceLock::new(),
            rspec_language: OnceLock::new(),
            warnings,
            unsupported,
            registry: Cops::with_extensions(&extensions),
            extensions,
        })
    }

    pub fn default_config() -> Result<Self, ConfigError> {
        let context = Context::new(
            store::current_dir(),
            Options::default(),
            Environment::from_process(),
        );
        loader::Loader::new(&context, &mut Vec::new(), &mut loader::defaults(&context))
            .default_config()
    }

    pub fn for_file(path: &Path) -> Result<Arc<Self>, ConfigError> {
        static STORE: OnceLock<ConfigStore> = OnceLock::new();
        STORE
            .get_or_init(|| {
                let environment = Environment::from_process();
                ConfigStore::new(
                    Path::new(&store::current_dir()),
                    Options::default(),
                    environment,
                )
            })
            .for_file(path)
    }

    pub fn loaded_path(&self) -> Option<&str> {
        self.path.as_deref()
    }

    pub fn is_standard(&self) -> bool {
        self.loaded_path().is_some_and(is_standard)
    }

    pub(crate) fn foreign_extensions(&self) -> impl Iterator<Item = &str> {
        let extensions = self.extensions.iter().map(String::as_str);
        extensions.filter(|gem| !is_built_in(gem))
    }

    pub fn has_extension(&self, gem: &str) -> bool {
        self.extensions.iter().any(|name| name == gem)
    }

    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    pub fn unsupported(&self) -> &[Unsupported] {
        &self.unsupported
    }

    pub fn extensions(&self) -> &[String] {
        &self.extensions
    }

    pub fn registry(&self) -> &Cops {
        &self.registry
    }

    pub fn is_known_cop(&self, name: &str) -> Result<bool, ConfigError> {
        Ok(self.registry.is_department(name)
            || self.is_registered(name)
            || self.is_registered(&self.qualify(name)?))
    }

    pub fn full_cop_name(&self, name: &str) -> Result<Option<String>, ConfigError> {
        let qualified = self.qualify(name)?;
        Ok(if qualified.contains('/') {
            Some(qualified)
        } else {
            obsoletion::full_old_name(name).map(str::to_owned)
        })
    }

    fn qualify(&self, name: &str) -> Result<String, ConfigError> {
        if registry::is_cop(name) {
            return Ok(name.to_owned());
        }
        let cops = self.registry.names().iter().copied();
        Ok(registry::qualify(name, "", cops)?.name)
    }

    fn is_registered(&self, name: &str) -> bool {
        let name = self.registry.qualified_cop_name(name);
        self.registry.contains(&name)
    }

    pub fn options(&self) -> &Options {
        &self.options
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        self.map.get(name)
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.map.keys().map(String::as_str)
    }

    pub fn for_cop(&self, name: &str) -> &CopConfig {
        match self.cops.get(name) {
            Some(cop) => cop.own.get_or_init(|| self.own_config(name)),
            None => &self.unlisted,
        }
    }

    pub fn for_badge(&self, name: &str) -> &CopConfig {
        match self.cops.get(name) {
            Some(cop) => cop.merged.get_or_init(|| self.merged_config(name)),
            None => &self.unlisted,
        }
    }

    pub fn for_enabled_cop(&self, name: &str) -> &CopConfig {
        static EMPTY: OnceLock<CopConfig> = OnceLock::new();
        if self.cop_enabled(name) {
            self.for_cop(name)
        } else {
            EMPTY.get_or_init(CopConfig::default)
        }
    }

    fn own_config(&self, name: &str) -> CopConfig {
        let section = |name: &str| self.map.get(name).and_then(Value::as_map).cloned();
        if obsoletion::is_deprecated(name) {
            return CopConfig(section(name).unwrap_or_default());
        }
        let name = self.qualify(name).unwrap_or_else(|_| name.to_owned());
        let mut config = section(&name).unwrap_or_default();
        let enabled = self.enabled_value(&name, &config);
        config.insert("Enabled".to_owned(), enabled);
        for old in obsoletion::old_names(&name) {
            config.extend(section(old).unwrap_or_default());
        }
        CopConfig(config)
    }

    fn enabled_value(&self, name: &str, config: &Map) -> Value {
        let own = config.get("Enabled");
        if own.is_some_and(Value::is_true) || name == "Lint/Syntax" {
            return Value::Bool(true);
        }
        let default = Value::Bool(
            !self
                .all_cops
                .get("DisabledByDefault")
                .is_some_and(Value::truthy),
        );
        let enabled = own.unwrap_or(&default);
        if enabled.is_str("override_department") {
            return Value::Bool(true);
        }
        if self
            .department_of(name)
            .is_some_and(|department| department.get("Enabled").is_some_and(Value::is_false))
        {
            return Value::Bool(false);
        }
        enabled.clone()
    }

    fn department_of(&self, name: &str) -> Option<&Map> {
        self.map.get(&name[..name.rfind('/')?])?.as_map()
    }

    fn merged_config(&self, name: &str) -> CopConfig {
        let own = self.for_cop(name);
        let Some(department) = self.department_of(name) else {
            return own.clone();
        };
        let mut merged = department.clone();
        merged.extend(own.0.clone());
        if let (Some(theirs), Some(ours)) = (department.get("Exclude"), own.get("Exclude"))
            && theirs.truthy()
            && ours.truthy()
        {
            merged.insert("Exclude".to_owned(), union(theirs, ours));
        }
        CopConfig(merged)
    }

    pub fn for_department(&self, name: &str) -> Option<&Map> {
        self.map.get(name)?.as_map()
    }

    pub fn all_cops(&self) -> &Map {
        &self.all_cops
    }

    pub fn annotate(&self, cop: &str, message: &mut String) {
        let all_cops = self.all_cops();
        let is_on = |key| all_cops.get(key).is_some_and(Value::truthy);
        let section = self.for_cop(cop);
        if is_on("ExtraDetails")
            && let Some(details) = section.str("Details").filter(|text| !text.is_empty())
        {
            message.push(' ');
            message.push_str(details);
        }
        if !is_on("DisplayStyleGuide") {
            return;
        }
        let department = cop.rsplit_once('/').map_or("", |(name, _)| name);
        let base = self
            .for_department(department)
            .and_then(|section| section.get("StyleGuideBaseURL"))
            .or_else(|| all_cops.get("StyleGuideBaseURL"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        let guide = section.str("StyleGuide").filter(|url| !url.is_empty());
        let mut links: Vec<String> = guide.map(|url| join_url(base, url)).into_iter().collect();
        for key in ["References", "Reference"] {
            links.extend(
                section
                    .strings(key)
                    .into_iter()
                    .filter(|url| !url.is_empty()),
            );
        }
        if !links.is_empty() {
            message.push_str(&format!(" ({})", links.join(", ")));
        }
    }

    pub fn cop_enabled(&self, name: &str) -> bool {
        self.for_cop(name).truthy("Enabled")
    }

    pub fn status(&self, name: &str) -> Enabled {
        match self.cops.get(name) {
            Some(cop) => *cop.status.get_or_init(|| self.own_status(name)),
            None => self.own_status(name),
        }
    }

    fn own_status(&self, name: &str) -> Enabled {
        let config = self.for_cop(name);
        let safe = !self.options.safe || config.get("Safe").is_none_or(Value::truthy);
        let state = |on: bool| {
            if on && safe {
                Enabled::True
            } else {
                Enabled::False
            }
        };
        match config.get("Enabled") {
            Some(Value::Bool(true)) => state(true),
            Some(Value::Str(text)) if text == "preview" => state(self.preview()),
            Some(Value::Str(text)) if text == "pending" => {
                if self.options.disable_pending_cops {
                    return Enabled::False;
                }
                if self.options.enable_pending_cops {
                    return state(true);
                }
                match self.new_cops(name) {
                    Some(on) => state(on),
                    None => Enabled::Pending,
                }
            }
            _ => Enabled::False,
        }
    }

    fn new_cops(&self, name: &str) -> Option<bool> {
        let setting = self
            .department_of(name)
            .and_then(|department| department.get("NewCops"))
            .filter(|setting| setting.truthy())
            .or_else(|| self.all_cops.get("NewCops"))?
            .to_string();
        let version = |text: &str| {
            GemVersion::parse(text).filter(|_| text.starts_with(|c: char| c.is_ascii_digit()))
        };
        match setting.as_str() {
            "enable" => Some(true),
            "disable" => Some(false),
            "" | "pending" => None,
            _ => {
                let added = self.map.get(name)?.get("VersionAdded")?.to_string();
                (version(&added)? <= version(&setting)?).then_some(true)
            }
        }
    }

    pub fn preview(&self) -> bool {
        self.options
            .preview
            .unwrap_or_else(|| self.all_cops.get("Preview").is_some_and(Value::is_true))
    }

    pub fn disabled_by_preview(&self, name: &str) -> bool {
        self.preview()
            && !self.cop_enabled(name)
            && defaults::DEFAULTS
                .get(name)
                .and_then(|cop| cop.as_map()?.get("Preview")?.as_map()?.get("Enabled"))
                .is_some_and(|enabled| !enabled.truthy())
    }

    pub fn target_ruby_version(&self) -> u16 {
        (self.target_ruby.version * 10.0).round() as u16
    }

    pub fn target_ruby_source(&self) -> &str {
        &self.target_ruby.source
    }

    pub fn parser_engine(&self) -> Result<&str, ConfigError> {
        let engine = match self.all_cops.get("ParserEngine") {
            Some(Value::Str(name) | Value::Sym(name)) => name,
            _ => "default",
        };
        match engine {
            "default" | "parser_whitequark" => Ok(engine),
            "parser_prism" | "prism" if self.target_ruby_version() < 33 => {
                Err(ConfigError::Invalid(format!(
                    "The `{engine}` parser engine supports target Ruby versions 3.3 and above, but \
                     RuboCop found Ruby version {} in {}.",
                    value::float_text(self.target_ruby.version),
                    self.target_ruby.source
                )))
            }
            "parser_prism" | "prism" => Ok(engine),
            _ => Err(ConfigError::Invalid(format!(
                "The keyword argument `parser_engine` accepts `default`, `parser_whitequark`, \
                 `parser_prism`, or `prism`, but `{engine}` was passed."
            ))),
        }
    }

    pub fn active_support_extensions_enabled(&self) -> bool {
        self.all_cops
            .get("ActiveSupportExtensionsEnabled")
            .is_some_and(Value::truthy)
    }

    pub fn string_literals_frozen_by_default(&self) -> Option<bool> {
        let value = self.all_cops.get("StringLiteralsFrozenByDefault")?;
        (*value != Value::Nil).then(|| value.truthy())
    }

    pub fn gem_versions_in_target(&self) -> Option<&Lockfile> {
        self.gems
            .get_or_init(|| {
                let text = rasp_write::own_utf8(Path::new(&lockfile_path(&self.base_dir)?))?;
                let local = |gems: &Lockfile| gems.values().any(LockedGem::is_local);
                let gems = gems::parse_lockfile(&text);
                Some(
                    gems.filter(|gems| self.has_gemfile || !local(gems))
                        .unwrap_or_default(),
                )
            })
            .as_ref()
    }

    pub(crate) fn rspec_language(&self) -> &Language {
        self.rspec_language.get_or_init(|| Language::new(self))
    }

    pub fn path_sourced_gems_in_target(&self) -> Option<Vec<&str>> {
        let gems = self.gem_versions_in_target()?.iter();
        Some(
            gems.filter(|(_, gem)| gem.is_local())
                .map(|(name, _)| name.as_str())
                .collect(),
        )
    }

    pub fn base_dir_for_path_parameters(&self) -> &str {
        &self.base_dir
    }

    pub fn smart_path(&self, path: &str) -> String {
        target_ruby::smart_path(path, &self.cwd)
    }

    pub(crate) fn absolute(&self, path: &Path) -> String {
        expand(&slashes(path), &self.files_from)
    }

    pub fn path_relative_to_config(&self, path: &Path) -> String {
        relative(&self.absolute(path), &self.base_dir, &self.cwd)
    }

    pub fn file_excluded(&self, path: &Path) -> bool {
        let path = self.absolute(path);
        let exclude = self.files.exclude.as_ref();
        exclude.is_some_and(|patterns| patterns.matches_each(&path, &path, &self.cwd))
    }

    pub fn file_to_include(&self, path: &Path) -> bool {
        self.includes(path, |_| true)
    }

    pub fn hidden_file_to_include(&self, path: &Path) -> bool {
        let absolute = self.absolute(path);
        absolute.contains("/.")
            && self.files.include.as_ref().is_some_and(|patterns| {
                let relative = self.path_relative_to_config(path);
                patterns.matches_hidden(&relative, &absolute, &self.cwd)
            })
    }

    pub fn is_in_hidden_folder(&self, path: &Path) -> bool {
        let relative = self.path_relative_to_config(path);
        let mut parts = relative.split('/');
        parts.any(|part| part.starts_with('.') && part != "." && part != "..")
    }

    pub fn allowed_camel_case_file(&self, path: &Path) -> bool {
        path::extname(&slashes(path)) == ".gemspec"
            || self.includes(path, |pattern| {
                pattern.contains(|c: char| c.is_ascii_uppercase())
            })
    }

    fn includes(&self, path: &Path, relevant: impl Fn(&str) -> bool) -> bool {
        let Some(patterns) = &self.files.include else {
            return false;
        };
        let relative = self.path_relative_to_config(path);
        let hidden = relative.starts_with('.') && !relative.starts_with("..");
        if hidden && !patterns.may_match_hidden() {
            return false;
        }
        let absolute = self.absolute(path);
        patterns.matches_some(&relative, &absolute, &self.cwd, relevant)
    }

    pub fn cop_relevant_file(&self, cop: &str, path: &Path) -> bool {
        let Some(entry) = self.cops.get(cop) else {
            return true;
        };
        let files = entry
            .files
            .get_or_init(|| Files::new(self.for_badge(cop), cop).unwrap_or_default());
        if files.include.is_none() && files.exclude.is_none() {
            return true;
        }
        let file = self.absolute(path);
        let relative = relative(&file, &self.base_dir, &self.cwd);
        let included = files.include.as_ref().is_none_or(|patterns| {
            patterns.matches(&relative, &self.cwd)
                || if relative.starts_with("..") {
                    patterns.matches(&file, &self.cwd)
                } else {
                    patterns.matches_absolute(&file, &self.cwd)
                }
        });
        included
            && !files.exclude.as_ref().is_some_and(|patterns| {
                patterns.matches(&relative, &self.cwd) || patterns.matches(&file, &self.cwd)
            })
    }
}
