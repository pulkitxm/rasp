use std::borrow::Cow;
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, anyhow, bail};
use mago_allocator::LocalArena;
use mago_database::exclusion::Exclusion;
use mago_database::file::File;
use mago_database::loader::DatabaseLoader;
use mago_database::{DatabaseConfiguration, DatabaseReader as _, GlobSettings};
use mago_formatter::Formatter;
use mago_formatter::presets::FormatterPreset;
use mago_formatter::settings::RawFormatSettings;
use mago_php_version::PHPVersion;
use mago_syntax::cst::{Node, Program};
use mago_syntax::parser::parse_file_with_settings;
use mago_syntax::settings::{LexerSettings, ParserSettings};
use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::{Map, Value};

use super::php::MAGO;
use super::tool_key::Key;
use crate::fmt::depth::MAX_NESTING;

const MAX_TREE_DEPTH: usize = 5_000;
const MAX_TYPE_MEMBERS: usize = 8_000;

const CONFIG_NAMES: [&str; 8] = [
    "mago.toml",
    "mago.yaml",
    "mago.yml",
    "mago.json",
    "mago.dist.toml",
    "mago.dist.yaml",
    "mago.dist.yml",
    "mago.dist.json",
];

fn shared_names() -> impl Iterator<Item = &'static str> {
    CONFIG_NAMES
        .into_iter()
        .filter(|name| !name.contains(".dist."))
}

const fn latest() -> PHPVersion {
    PHPVersion::LATEST
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
struct Settings {
    #[serde(rename = "$schema")]
    _schema: Option<IgnoredAny>,
    version: Option<String>,
    #[serde(default, rename = "threads")]
    _threads: usize,
    #[serde(default, rename = "stack-size")]
    _stack_size: usize,
    #[serde(default = "latest")]
    php_version: PHPVersion,
    #[serde(default)]
    allow_unsupported_php_version: bool,
    #[serde(default)]
    no_version_check: bool,
    #[serde(default)]
    version_drift_fail_level: DriftLevel,
    #[serde(default)]
    source: Source,
    #[serde(default)]
    parser: Parser,
    #[serde(default)]
    formatter: Format,
    #[serde(rename = "extension-hosts")]
    _extension_hosts: Option<IgnoredAny>,
    #[serde(rename = "linter")]
    _linter: Option<IgnoredAny>,
    #[serde(rename = "twig")]
    _twig: Option<IgnoredAny>,
    #[serde(rename = "analyzer")]
    _analyzer: Option<IgnoredAny>,
    #[serde(rename = "guard")]
    _guard: Option<IgnoredAny>,
    #[serde(rename = "editor-url")]
    _editor_url: Option<String>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
enum DriftLevel {
    Patch,
    Minor,
    #[default]
    Major,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
struct Source {
    workspace: PathBuf,
    #[serde(rename = "paths")]
    _paths: Vec<String>,
    includes: Vec<String>,
    #[serde(rename = "patches")]
    _patches: Vec<String>,
    excludes: Vec<String>,
    #[serde(rename = "extensions")]
    _extensions: Vec<String>,
    glob: Glob,
}

#[derive(Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one field per option of mago's [source.glob] table"
)]
struct Glob {
    case_insensitive: bool,
    literal_separator: bool,
    backslash_escape: bool,
    empty_alternates: bool,
}

impl Default for Glob {
    fn default() -> Self {
        Self {
            case_insensitive: false,
            literal_separator: false,
            backslash_escape: true,
            empty_alternates: false,
        }
    }
}

#[derive(Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
struct Parser {
    enable_short_tags: bool,
}

impl Default for Parser {
    fn default() -> Self {
        Self {
            enable_short_tags: true,
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
struct Format {
    #[serde(default)]
    excludes: Vec<String>,
    preset: Option<FormatterPreset>,
    #[serde(flatten)]
    settings: RawFormatSettings,
}

impl Settings {
    fn load(root: &Path) -> Result<Self> {
        let layers = match local_config(root).or_else(shared_config) {
            Some(path) => load_layer(&path, &mut HashSet::new())
                .with_context(|| format!("cannot read {}", path.display()))?,
            None => Value::Object(Map::new()),
        };
        let mut settings: Self = serde_json::from_value(layers)
            .map_err(|error| anyhow!("invalid mago configuration: {error}"))?;
        if let Ok(version) = std::env::var("MAGO_PHP_VERSION") {
            settings.php_version = version
                .parse()
                .map_err(|error| anyhow!("invalid MAGO_PHP_VERSION: {error}"))?;
        }
        if let Ok(value) = std::env::var("MAGO_ALLOW_UNSUPPORTED_PHP_VERSION") {
            settings.allow_unsupported_php_version = parse_bool(&value)?;
        }
        if let Ok(value) = std::env::var("MAGO_NO_VERSION_CHECK") {
            settings.no_version_check = parse_bool(&value)?;
        }
        for name in ["MAGO_THREADS", "MAGO_STACK_SIZE"] {
            if let Ok(value) = std::env::var(name) {
                _ = value
                    .parse::<usize>()
                    .with_context(|| format!("invalid {name}"))?;
            }
        }
        settings.check_pin()?;
        settings.check_php_version()?;
        settings.source.workspace = root
            .join(&settings.source.workspace)
            .canonicalize()
            .with_context(|| format!("cannot open {}", settings.source.workspace.display()))?;
        Ok(settings)
    }

    fn check_php_version(&self) -> Result<()> {
        let supported = PHPVersion::PHP80..=PHPVersion::NEXT;
        if !self.allow_unsupported_php_version && !supported.contains(&self.php_version) {
            bail!(
                "mago supports PHP {} to {}, but the project is set to PHP {}",
                supported.start(),
                supported.end(),
                self.php_version
            );
        }
        Ok(())
    }

    fn check_pin(&self) -> Result<()> {
        let Some(pin) = self.version.as_deref().map(str::trim) else {
            return Ok(());
        };
        let parts = pin
            .split('.')
            .map(str::parse)
            .collect::<Result<Vec<u64>, _>>()
            .ok()
            .filter(|parts| parts.len() <= 3)
            .with_context(|| format!("invalid mago `version` pin `{pin}`"))?;
        let installed = MAGO.version.split('.').map(str::parse::<u64>);
        let drift = parts
            .iter()
            .zip(installed)
            .zip([DriftLevel::Major, DriftLevel::Minor, DriftLevel::Patch])
            .find(|((wanted, installed), _)| installed.as_ref() != Ok(*wanted))
            .map(|(_, level)| level);
        let fatal = drift.is_some_and(|drift| {
            drift == DriftLevel::Major
                || (!self.no_version_check && drift >= self.version_drift_fail_level)
        });
        if fatal {
            bail!(
                "the project is pinned to mago {pin}, but rasp formats with mago {}",
                MAGO.version
            );
        }
        Ok(())
    }

    fn excludes(&self) -> Vec<Exclusion<'_>> {
        [
            &self.source.excludes,
            &self.formatter.excludes,
            &self.source.includes,
        ]
        .into_iter()
        .flatten()
        .map(|pattern| self.exclusion(pattern))
        .collect()
    }

    fn exclusion<'a>(&'a self, pattern: &'a str) -> Exclusion<'a> {
        let workspace = &self.source.workspace;
        if !pattern.contains('*') {
            let path = workspace.join(pattern);
            return Exclusion::Path(Cow::Owned(path.canonicalize().unwrap_or(path)));
        }
        Exclusion::Pattern(
            pattern
                .strip_prefix("./")
                .map_or(Cow::Borrowed(pattern), |stripped| {
                    Cow::Owned(workspace.join(stripped).to_string_lossy().into_owned())
                }),
        )
    }

    fn select(&self, path: &Path, text: &str) -> Result<Option<File>> {
        let workspace = &self.source.workspace;
        let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        let name = crate::engine::relative(workspace, &canonical);
        let glob = &self.source.glob;
        let configuration = DatabaseConfiguration {
            workspace: Cow::Borrowed(workspace),
            paths: vec![Cow::Owned(path.to_string_lossy().into_owned().into_bytes())],
            includes: Vec::new(),
            patches: Vec::new(),
            excludes: self.excludes(),
            extensions: Vec::new(),
            glob: GlobSettings {
                case_insensitive: glob.case_insensitive,
                literal_separator: glob.literal_separator,
                backslash_escape: glob.backslash_escape,
                empty_alternates: glob.empty_alternates,
            },
        };
        let database = DatabaseLoader::new(configuration)
            .with_stdin_override(&name, text.as_bytes().to_vec())
            .load()?;
        let selected = database.get_by_name(name.as_bytes()).is_ok();
        Ok(selected.then(|| {
            File::ephemeral(
                Cow::Owned(name.into_bytes()),
                Cow::Owned(text.as_bytes().to_vec()),
            )
        }))
    }
}

fn parse_bool(value: &str) -> Result<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Ok(true),
        "" | "0" | "false" | "no" | "off" => Ok(false),
        _ => bail!("invalid boolean `{value}` in the mago environment"),
    }
}

fn local_config(dir: &Path) -> Option<PathBuf> {
    CONFIG_NAMES
        .into_iter()
        .map(|name| dir.join(name))
        .find(|path| path.is_file())
}

fn shared_config() -> Option<PathBuf> {
    let home = std::env::home_dir();
    [
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from),
        home.as_ref().map(|home| home.join(".config")),
        home,
    ]
    .into_iter()
    .flatten()
    .flat_map(|dir| shared_names().map(move |name| dir.join(name)))
    .find(|path| path.is_file())
}

fn load_layer(path: &Path, visited: &mut HashSet<PathBuf>) -> Result<Value> {
    if !visited.insert(path.canonicalize()?) {
        bail!("{} extends itself", path.display());
    }
    let text = std::fs::read_to_string(path)?;
    let extension = path
        .extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase());
    let mut layer: Value = match extension.as_deref() {
        Some("toml") => toml::from_str(&text)?,
        Some("yaml" | "yml") => serde_yaml_ng::from_str(&text)?,
        Some("json") => serde_json::from_str(&text)?,
        _ => bail!("{} is not TOML, YAML or JSON", path.display()),
    };
    let Some(extends) = layer
        .as_object_mut()
        .and_then(|table| table.remove("extends"))
    else {
        return Ok(layer);
    };
    let parents: Vec<String> = match extends {
        Value::String(parent) => vec![parent],
        many => serde_json::from_value(many)
            .with_context(|| format!("invalid `extends` in {}", path.display()))?,
    };
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let mut merged = Value::Object(Map::new());
    for parent in parents {
        let mut target = dir.join(&parent);
        let kind = std::fs::metadata(&target)
            .with_context(|| format!("cannot extend {}", target.display()))?;
        if kind.is_dir() {
            let Some(found) = shared_names()
                .map(|name| target.join(name))
                .find(|path| path.exists())
            else {
                continue;
            };
            target = found;
        }
        merge(&mut merged, load_layer(&target, visited)?);
    }
    merge(&mut merged, layer);
    Ok(merged)
}

fn merge(target: &mut Value, source: Value) {
    match (target, source) {
        (Value::Object(target), Value::Object(source)) => {
            for (key, value) in source {
                match target.get_mut(&key) {
                    Some(existing) => merge(existing, value),
                    None => drop(target.insert(key, value)),
                }
            }
        }
        (Value::Array(target), Value::Array(source)) => target.extend(source),
        (target, source) => *target = source,
    }
}

fn parser_overflows(text: &str) -> bool {
    let mut parens = 0_usize;
    let mut members = 0_usize;
    text.bytes().any(|byte| {
        match byte {
            b'(' => parens += 1,
            b')' => parens = parens.saturating_sub(1),
            b'|' | b'&' | b'?' => members += 1,
            b';' | b'{' | b'}' => members = 0,
            _ => {}
        }
        parens > MAX_NESTING || members > MAX_TYPE_MEMBERS
    })
}

fn too_deep(program: &Program<'_>) -> bool {
    let mut pending = vec![(Node::Program(program), 0)];
    while let Some((node, depth)) = pending.pop() {
        if depth > MAX_TREE_DEPTH {
            return true;
        }
        node.visit_children(|child| pending.push((child, depth + 1)));
    }
    false
}

fn parse<'arena>(
    arena: &'arena LocalArena,
    file: &File,
    enable_short_tags: bool,
) -> &'arena Program<'arena> {
    parse_file_with_settings(
        arena,
        file,
        ParserSettings {
            lexer: LexerSettings { enable_short_tags },
            ..ParserSettings::default()
        },
    )
}

pub(crate) fn format_identity(key: &mut Key, files: &[PathBuf]) -> Option<()> {
    let mut dirs = BTreeSet::new();
    for file in files {
        for dir in std::path::absolute(file).ok()?.ancestors().skip(1) {
            if !dirs.insert(dir.to_path_buf()) {
                break;
            }
        }
    }
    let local = dirs.iter().filter_map(|dir| local_config(dir));
    for config in local.chain(shared_config()) {
        let mut layers = HashSet::new();
        drop(load_layer(&config, &mut layers).ok()?);
        key.file(config);
        key.files(layers);
    }
    key.env(&["MAGO_"]);
    key.part(Some(MAGO.version.to_owned()))
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    let path = std::path::absolute(path)?;
    let dir = path.parent().unwrap_or(&path);
    let root = dir
        .ancestors()
        .find(|dir| local_config(dir).is_some())
        .unwrap_or(dir);
    let settings = Settings::load(root)?;
    let Some(file) = settings.select(&path, text)? else {
        return Ok(text.to_owned());
    };
    if parser_overflows(text) {
        bail!("nested more than {MAX_NESTING} levels deep, too deep to format");
    }
    let arena = LocalArena::new();
    let short_tags = settings.parser.enable_short_tags;
    let program = parse(&arena, &file, short_tags);
    if let Some(error) = program.errors.first() {
        bail!("{error}");
    }
    if too_deep(program) {
        bail!("nested more than {MAX_TREE_DEPTH} levels deep, too deep to format");
    }
    let base = settings
        .formatter
        .preset
        .map_or_default(FormatterPreset::settings);
    let style = settings.formatter.settings.merge_with(base);
    let formatted = Formatter::new(&arena, settings.php_version, style).format(&file, program);
    let output = File::ephemeral(file.name.clone(), Cow::Owned(formatted.to_vec()));
    if let Some(error) = parse(&arena, &output, short_tags).errors.first() {
        bail!("mago would break this file, so it is left as it is: {error}");
    }
    Ok(String::from_utf8(output.contents.into_owned())?)
}
