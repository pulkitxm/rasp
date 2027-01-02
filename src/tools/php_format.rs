use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::ffi::{OsStr, OsString};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::LazyLock;

use anyhow::{Context as _, Error, Result, anyhow, bail};
use mago_allocator::LocalArena;
use mago_database::exclusion::Exclusion;
use mago_database::file::File;
use mago_database::loader::DatabaseLoader;
use mago_database::{DatabaseConfiguration, DatabaseReader as _, GlobSettings, ReadDatabase};
use mago_formatter::Formatter;
use mago_formatter::presets::FormatterPreset;
use mago_formatter::settings::RawFormatSettings;
use mago_php_version::PHPVersion;
use mago_span::HasSpan;
use mago_syntax::cst::{Construct, Expression, Literal, Node, Program, Statement};
use mago_syntax::lexer::Lexer;
use mago_syntax::parser::parse_file_with_settings;
use mago_syntax::settings::{LexerSettings, ParserSettings};
use mago_syntax::token::TokenKind;
use mago_syntax_core::input::Input;
use regex::Regex;
use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::other_setups::MAGO_CONFIGS;
use super::php::{MAGO_VERSION, OLDEST_PHP, project_version};
use super::php_meaning::{Meaning, Reordered, with_unix_lines};
use super::tool_key::{Above, Key};
use crate::child::Stopped;
use crate::fmt::discover::ConfigError;

pub(crate) const CHILD: &str = "--serve-php-format";
pub(super) const STACK: usize = 256 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
enum Progress {
    Started(usize),
    Finished(usize, Result<String, Refusal>),
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Refusal {
    config: Option<PathBuf>,
    reason: String,
}

impl Refusal {
    pub(super) fn new(error: &Error) -> Self {
        error.downcast_ref::<ConfigError>().map_or_else(
            || Self {
                config: None,
                reason: format!("{error:#}"),
            },
            |refused| Self {
                config: Some(refused.path.clone()),
                reason: refused.reason.clone(),
            },
        )
    }

    pub(super) fn error(self) -> Error {
        match self.config {
            Some(config) => ConfigError::new(config, self.reason).into(),
            None => Error::msg(self.reason),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Given {
    root: OsString,
    config: Option<OsString>,
    layers: Value,
    version: Option<String>,
}

impl Given {
    fn find(dir: &Path) -> Result<Self> {
        let root = dir
            .ancestors()
            .find(|dir| local_config(dir).is_some())
            .unwrap_or(dir);
        Self::read(root, project_version(dir, root, Some(OLDEST_PHP))?)
    }

    pub(super) fn read(root: &Path, version: Option<String>) -> Result<Self> {
        let config = local_config(root).or_else(shared_config);
        let layers = match &config {
            Some(path) => load_layer(path, &mut HashSet::new())
                .map_err(|error| ConfigError::new(path.clone(), format!("{error:#}")))?,
            None => Value::Object(Map::new()),
        };
        Ok(Self {
            root: root.into(),
            config: config.map(PathBuf::into_os_string),
            layers,
            version,
        })
    }

    pub(super) fn to_parse_in(&self, dir: &Path) -> Self {
        let mut layers = Map::new();
        if let Some(parser) = self.layers.get("parser") {
            drop(layers.insert("parser".to_owned(), parser.clone()));
        }
        Self {
            root: dir.into(),
            config: None,
            layers: Value::Object(layers),
            version: self.version.clone(),
        }
    }

    pub(super) fn php(&self) -> Option<&str> {
        self.version.as_deref()
    }

    pub(super) fn config(&self) -> Option<&Path> {
        self.config.as_deref().map(Path::new)
    }

    pub(super) fn refuse(&self, reason: &str) -> Error {
        self.config().map_or_else(
            || anyhow!("invalid mago configuration: {reason}"),
            |path| ConfigError::new(path.into(), reason.to_owned()).into(),
        )
    }
}

#[derive(Default)]
struct Found(BTreeMap<PathBuf, Result<Given, Refusal>>);

impl Found {
    fn for_file(&mut self, path: &Path) -> Result<Given, Refusal> {
        let path = std::path::absolute(path).map_err(|error| Refusal::new(&error.into()))?;
        let dir = path.parent().unwrap_or(&path);
        let given = self.0.entry(dir.to_path_buf());
        given
            .or_insert_with(|| Given::find(dir).map_err(|error| Refusal::new(&error)))
            .clone()
    }
}

type Asked<'a> = (&'a OsStr, &'a str, Given);

pub(crate) fn serve() -> Result<()> {
    let sources: Vec<(OsString, String, Given)> = serde_json::from_reader(std::io::stdin().lock())?;
    let note = |progress: &Progress| -> Result<()> {
        let mut line = serde_json::to_vec(progress)?;
        line.push(b'\n');
        let mut stdout = std::io::stdout().lock();
        stdout.write_all(&line)?;
        Ok(stdout.flush()?)
    };
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(STACK)
            .spawn_scoped(scope, || {
                for (at, (path, text, given)) in sources.iter().enumerate() {
                    note(&Progress::Started(at))?;
                    let formatted = format_here(Path::new(path), text, given)
                        .map_err(|error| Refusal::new(&error));
                    note(&Progress::Finished(at, formatted))?;
                }
                Ok(())
            })?
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

fn crash(output: &Output) -> String {
    let reason = super::reason(output);
    if output.status.success() {
        "mago's formatter returned no result".to_owned()
    } else if reason.contains("overflowed its stack") {
        "mago's formatter ran out of stack".to_owned()
    } else {
        format!("mago's formatter crashed: {reason}")
    }
}

enum Ending {
    Ended(String),
    Stopped(Stopped),
}

impl Ending {
    fn error(&self) -> Error {
        match self {
            Self::Ended(problem) => Error::msg(problem.clone()),
            Self::Stopped(stopped) => stopped.clone().into(),
        }
    }

    const fn is_worth_a_retry(&self) -> bool {
        matches!(self, Self::Stopped(stopped) if !stopped.ran_out_of_time())
    }
}

struct Attempt {
    started: Option<usize>,
    finished: BTreeMap<usize, Result<String, Refusal>>,
    ending: Ending,
}

fn attempt(files: &[&Asked<'_>]) -> Result<Attempt> {
    let ended = crate::child::output(
        crate::child::rasp()?.arg(CHILD),
        Some(&serde_json::to_string(files)?),
        crate::child::Limits::since_output(),
    );
    let (said, ending) = match ended {
        Ok(output) => {
            let problem = crash(&output);
            (output.stdout, Ending::Ended(problem))
        }
        Err(error) => {
            let mut stopped = error.downcast::<Stopped>()?;
            let said = stopped.take_stdout();
            (said, Ending::Stopped(stopped.of("mago's formatter")))
        }
    };
    let mut attempt = Attempt {
        started: None,
        finished: BTreeMap::new(),
        ending,
    };
    for line in said.split(|byte| *byte == b'\n') {
        match serde_json::from_slice(line) {
            Ok(Progress::Started(at)) => attempt.started = Some(at),
            Ok(Progress::Finished(at, result)) => {
                attempt.started = None;
                drop(attempt.finished.insert(at, result));
            }
            Err(_) => {}
        }
    }
    Ok(attempt)
}

pub(crate) fn format_all(files: &[(&Path, &str)]) -> Result<Vec<Result<String>>> {
    let mut results: BTreeMap<usize, Result<String>> = BTreeMap::new();
    let mut asked: BTreeMap<usize, Asked<'_>> = BTreeMap::new();
    let mut found = Found::default();
    for (at, (path, text)) in files.iter().enumerate() {
        if text.is_empty() {
            drop(results.insert(at, Ok(String::new())));
        } else if let Err(owner) = super::other_setups::php_by_mago(path) {
            drop(results.insert(at, Err(owner.into())));
        } else {
            match found.for_file(path) {
                Ok(given) => drop(asked.insert(at, (path.as_os_str(), text, given))),
                Err(refusal) => drop(results.insert(at, Err(refusal.error()))),
            }
        }
    }
    let mut waiting: Vec<usize> = asked.keys().copied().collect();
    let mut at_once = files.len();
    while !waiting.is_empty() {
        let batch: Vec<usize> = waiting.drain(..waiting.len().min(at_once)).collect();
        let chosen: Vec<&Asked<'_>> = batch.iter().filter_map(|at| asked.get(at)).collect();
        let mut tried = attempt(&chosen)?;
        let settled = tried.finished.len();
        let mut again = Vec::new();
        for (place, at) in batch.iter().copied().enumerate() {
            let guilty = tried.started == Some(place);
            if let Some(result) = tried.finished.remove(&place) {
                drop(results.insert(at, result.map_err(Refusal::error)));
            } else if batch.len() == 1
                || (guilty && (place == 0 || !tried.ending.is_worth_a_retry()))
            {
                drop(results.insert(at, Err(tried.ending.error())));
            } else {
                again.push(at);
            }
        }
        if settled == 0 && tried.started.is_none() {
            at_once = batch.len().div_ceil(2);
        }
        again.append(&mut waiting);
        waiting = again;
    }
    Ok(results.into_values().collect())
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    format_all(&[(path, text)])?
        .pop()
        .unwrap_or_else(|| bail!("the formatter returned no result"))
}

fn shared_names() -> impl Iterator<Item = &'static str> {
    MAGO_CONFIGS
        .into_iter()
        .filter(|name| !name.contains(".dist."))
}

const fn usual_stack() -> usize {
    12 * 1024 * 1024
}

const fn latest() -> PHPVersion {
    PHPVersion::LATEST
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub(super) struct Settings {
    #[serde(rename = "$schema")]
    _schema: Option<IgnoredAny>,
    version: Option<String>,
    #[serde(default)]
    pub(super) threads: usize,
    #[serde(default = "usual_stack")]
    pub(super) stack_size: usize,
    #[serde(default = "latest")]
    pub(super) php_version: PHPVersion,
    #[serde(default)]
    allow_unsupported_php_version: bool,
    #[serde(default)]
    no_version_check: bool,
    #[serde(default)]
    version_drift_fail_level: DriftLevel,
    #[serde(default)]
    pub(super) source: Source,
    #[serde(default)]
    parser: Parser,
    #[serde(default)]
    formatter: Format,
    pub(super) extension_hosts: Option<Value>,
    pub(super) linter: Option<Value>,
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
pub(super) struct Source {
    pub(super) workspace: PathBuf,
    #[serde(rename = "paths")]
    _paths: Vec<String>,
    includes: Vec<String>,
    #[serde(rename = "patches")]
    _patches: Vec<String>,
    excludes: Vec<String>,
    #[serde(rename = "extensions")]
    _extensions: Vec<String>,
    pub(super) glob: Glob,
}

#[derive(Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one field per option of mago's [source.glob] table"
)]
pub(super) struct Glob {
    case_insensitive: bool,
    literal_separator: bool,
    backslash_escape: bool,
    empty_alternates: bool,
}

impl Glob {
    pub(super) const fn settings(&self) -> GlobSettings {
        GlobSettings {
            case_insensitive: self.case_insensitive,
            literal_separator: self.literal_separator,
            backslash_escape: self.backslash_escape,
            empty_alternates: self.empty_alternates,
        }
    }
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
    pub(super) fn of(given: &Given) -> Result<Self> {
        let mut settings =
            Self::deserialize(&given.layers).map_err(|error| given.refuse(&error.to_string()))?;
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
        if let Some(version) = &given.version {
            settings.php_version = version
                .parse()
                .map_err(|error| anyhow!("invalid PHP version {version}: {error}"))?;
            settings.allow_unsupported_php_version = true;
        }
        for (name, setting) in [
            ("MAGO_THREADS", &mut settings.threads),
            ("MAGO_STACK_SIZE", &mut settings.stack_size),
        ] {
            if let Ok(value) = std::env::var(name) {
                *setting = value.parse().with_context(|| format!("invalid {name}"))?;
            }
        }
        if settings.threads == 0 {
            settings.threads = std::thread::available_parallelism().map_or(1, usize::from);
        }
        settings.stack_size = match settings.stack_size {
            0 => STACK,
            size => size.clamp(8 * 1024 * 1024, STACK),
        };
        settings.check_pin()?;
        settings.check_php_version()?;
        let root = Path::new(&given.root);
        settings.source.workspace = if given.config.is_none() && !root.exists() {
            root.to_path_buf()
        } else {
            root.join(&settings.source.workspace)
                .canonicalize()
                .with_context(|| format!("cannot open {}", settings.source.workspace.display()))?
        };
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
        let installed = MAGO_VERSION.split('.').map(str::parse::<u64>);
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
            bail!("the project is pinned to mago {pin}, but rasp has mago {MAGO_VERSION} built in");
        }
        Ok(())
    }

    fn excludes<'a>(&'a self, of_the_tool: &'a [String]) -> Vec<Exclusion<'a>> {
        [&self.source.excludes, of_the_tool, &self.source.includes]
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

    pub(super) fn parser(&self) -> ParserSettings {
        parser_settings(self.parser.enable_short_tags)
    }

    fn database<'a>(
        &'a self,
        paths: impl Iterator<Item = &'a [u8]>,
        excludes: &'a [String],
    ) -> DatabaseConfiguration<'a> {
        DatabaseConfiguration {
            workspace: Cow::Borrowed(&self.source.workspace),
            paths: paths.map(Cow::Borrowed).collect(),
            includes: Vec::new(),
            patches: Vec::new(),
            excludes: self.excludes(excludes),
            extensions: Vec::new(),
            glob: self.source.glob.settings(),
        }
    }

    pub(super) fn load<'a>(
        &'a self,
        paths: impl Iterator<Item = &'a Path>,
        excludes: &'a [String],
    ) -> Result<ReadDatabase> {
        let paths = paths.map(|path| path.as_os_str().as_encoded_bytes());
        let database = DatabaseLoader::new(self.database(paths, excludes)).load()?;
        Ok(database.read_only())
    }

    fn select(&self, path: &Path, text: &str) -> Result<Option<File>> {
        let workspace = &self.source.workspace;
        let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        let name = crate::engine::relative(workspace, &canonical);
        let given = path.to_string_lossy();
        let paths = std::iter::once(given.as_bytes());
        let database = DatabaseLoader::new(self.database(paths, &self.formatter.excludes))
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
    MAGO_CONFIGS
        .into_iter()
        .map(|name| dir.join(name))
        .find(|path| rasp_write::is_there(path))
}

pub(crate) fn shared_places() -> impl Iterator<Item = PathBuf> {
    let home = std::env::home_dir();
    [
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from),
        home.as_ref().map(|home| home.join(".config")),
        home,
    ]
    .into_iter()
    .flatten()
    .flat_map(|dir| shared_names().map(move |name| dir.join(name)))
}

fn shared_config() -> Option<PathBuf> {
    shared_places().find(|path| rasp_write::is_there(path))
}

pub(crate) fn above(folder: &Path) -> impl Iterator<Item = PathBuf> {
    folder.ancestors().skip(1).flat_map(|dir| {
        let names = MAGO_CONFIGS.into_iter().chain(["composer.json"]);
        names.map(|name| dir.join(name))
    })
}

pub(crate) fn places(files: &[PathBuf]) -> Vec<PathBuf> {
    Above::the(files)
        .dirs
        .iter()
        .flat_map(|dir| MAGO_CONFIGS.map(|name| dir.join(name)))
        .chain(shared_places())
        .collect()
}

fn load_layer(path: &Path, visited: &mut HashSet<PathBuf>) -> Result<Value> {
    if !visited.insert(rasp_write::canonicalize(path)?) {
        bail!("{} extends itself", path.display());
    }
    let text = rasp_write::read_to_string(path)?;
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
        let kind = rasp_write::metadata(&target)
            .with_context(|| format!("cannot extend {}", target.display()))?;
        if kind.is_dir() {
            let Some(found) = shared_names()
                .map(|name| target.join(name))
                .find(|path| rasp_write::metadata(path).is_ok())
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

fn parser_settings(enable_short_tags: bool) -> ParserSettings {
    ParserSettings {
        lexer: LexerSettings { enable_short_tags },
        ..ParserSettings::default()
    }
}

fn parse<'arena>(
    arena: &'arena LocalArena,
    file: &File,
    enable_short_tags: bool,
) -> &'arena Program<'arena> {
    parse_file_with_settings(arena, file, parser_settings(enable_short_tags))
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
    key.part(Some(MAGO_VERSION.to_owned()))
}

fn misread(program: &Program<'_>) -> Option<&'static str> {
    let mut pending = vec![Node::Program(program)];
    while let Some(node) = pending.pop() {
        if let Some(problem) = misread_node(node) {
            return Some(problem);
        }
        node.visit_children(|child| pending.push(child));
    }
    None
}

fn misread_node(node: Node<'_, '_>) -> Option<&'static str> {
    let object = match node {
        Node::Binary(binary)
            if binary.operator.is_instanceof() && matches!(binary.rhs, Expression::Binary(_)) =>
        {
            return Some(
                "mago reads the operators after `instanceof` in another order than PHP; \
                 put parentheses around the `instanceof` to format this file",
            );
        }
        Node::FunctionCall(call) => call.function,
        Node::FunctionPartialApplication(call) => call.function,
        Node::MethodCall(call) => call.object,
        Node::MethodPartialApplication(call) => call.object,
        Node::NullSafeMethodCall(call) => call.object,
        Node::StaticMethodCall(call) => call.class,
        Node::StaticMethodPartialApplication(call) => call.class,
        Node::PropertyAccess(access) => access.object,
        Node::NullSafePropertyAccess(access) => access.object,
        Node::StaticPropertyAccess(access) => access.class,
        Node::ClassConstantAccess(access) => access.class,
        Node::ArrayAccess(access) => access.array,
        _ => return None,
    };
    let mut bare = object;
    while let Expression::Parenthesized(inner) = bare {
        bare = inner.expression;
    }
    matches!(
        bare,
        Expression::Literal(Literal::Integer(_) | Literal::Float(_))
            | Expression::Construct(
                Construct::Isset(_)
                    | Construct::Empty(_)
                    | Construct::Eval(_)
                    | Construct::Exit(_)
                    | Construct::Die(_)
            )
    )
    .then_some(
        "mago would remove parentheses that PHP needs around a number, an `isset`, an `empty`, an `eval` or an `exit`",
    )
}

fn format_here(path: &Path, text: &str, given: &Given) -> Result<String> {
    let path = std::path::absolute(path)?;
    let settings = Settings::of(given)?;
    let Some(file) = settings.select(&path, text)? else {
        return Ok(text.to_owned());
    };
    let short_tags = settings.parser.enable_short_tags;
    let lexer = LexerSettings {
        enable_short_tags: short_tags,
    };
    let arena = LocalArena::new();
    let program = parse(&arena, &file, short_tags);
    if let Some(error) = program.errors.first() {
        bail!("{error}");
    }
    let base = settings
        .formatter
        .preset
        .map_or_default(FormatterPreset::settings);
    let style = settings.formatter.settings.merge_with(base);
    if let Some(problem) = misread(program) {
        bail!("{problem}");
    }
    let may_name = CONSTANTS.as_ref().is_none_or(|names| names.is_match(text));
    let constants = if may_name {
        constants(program)
    } else {
        Vec::new()
    };
    let formatted = Formatter::new(&arena, settings.php_version, style).format(&file, program);
    let formatted = if settings.php_version < PHPVersion::PHP84 {
        without_exit_commas(formatted.to_vec(), lexer)
    } else {
        formatted.to_vec()
    };
    let mut formatted = with_constants(formatted, &constants, short_tags)?;
    if ends_in_an_open_line(program) {
        formatted.truncate(formatted.trim_ascii_end().len());
        let end = text.as_bytes().get(text.trim_ascii_end().len()..);
        let end = end.unwrap_or_default();
        if memchr::memmem::find(&formatted, b"\r\n").is_some() {
            formatted.extend(end);
        } else {
            formatted.extend(with_unix_lines(end));
        }
    }
    if formatted == text.as_bytes() {
        return Ok(text.to_owned());
    }
    let reordered = Reordered::by(&style);
    let before = Meaning::of(&file, program, lexer, reordered);
    let freed = yields_in_parentheses(program);
    drop(arena);
    let output = File::ephemeral(file.name.clone(), Cow::Owned(formatted));
    let arena = LocalArena::new();
    let written = parse(&arena, &output, short_tags);
    if let Some(error) = written.errors.first() {
        bail!("mago would break this file, so it is left as it is: {error}");
    }
    if freed > yields_in_parentheses(written) && settings.php_version < PHPVersion::PHP70 {
        bail!(
            "mago would remove the parentheses that PHP 5 needs around a `yield`, so it is left as it is"
        );
    }
    let after = Meaning::of(&output, written, lexer, reordered);
    if before.code != after.code {
        let unix = File::ephemeral(
            file.name.clone(),
            Cow::Owned(with_unix_lines(text.as_bytes())),
        );
        let program = parse(&arena, &unix, short_tags);
        if Meaning::of(&unix, program, lexer, reordered).code == after.code {
            bail!(
                "mago would turn the Windows line endings inside a string of this file into Unix ones, \
                 which changes the string, so it is left as it is; convert the file to Unix line endings first"
            );
        }
        bail!("mago would change what this file does, so it is left as it is");
    }
    if before.comments != after.comments {
        bail!("mago would change the comments of this file, so it is left as it is");
    }
    Ok(String::from_utf8(output.contents.into_owned())?)
}

fn yields_in_parentheses(program: &Program<'_>) -> usize {
    let mut pending = vec![Node::Program(program)];
    let mut found = 0;
    while let Some(node) = pending.pop() {
        if let Node::Parenthesized(inner) = node
            && matches!(inner.expression, Expression::Yield(_))
        {
            found += 1;
        }
        node.visit_children(|child| pending.push(child));
    }
    found
}

fn ends_in_an_open_line(program: &Program<'_>) -> bool {
    let mut last = program.statements.last();
    while let Some(Statement::Namespace(namespace)) = last {
        last = namespace.statements().last();
    }
    matches!(
        last,
        Some(Statement::Inline(page)) if page.value.last().is_some_and(|byte| !matches!(byte, b'\r' | b'\n'))
    )
}

static CONSTANTS: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\b(?:S(?i:elf)|P(?i:arent))\b").ok());

fn constants(program: &Program<'_>) -> Vec<(u32, Vec<u8>)> {
    let mut classes = HashSet::new();
    let mut found = Vec::new();
    let mut pending = vec![Node::Program(program)];
    while let Some(node) = pending.pop() {
        let class = match node {
            Node::Expression(Expression::Self_(name) | Expression::Parent(name)) => {
                found.push((name.span.start.offset, name.value.to_vec()));
                None
            }
            Node::Binary(binary) if binary.operator.is_instanceof() => Some(binary.rhs),
            Node::Instantiation(new) => Some(new.class),
            Node::StaticMethodCall(call) => Some(call.class),
            Node::StaticMethodPartialApplication(call) => Some(call.class),
            Node::StaticPropertyAccess(access) => Some(access.class),
            Node::ClassConstantAccess(access) => Some(access.class),
            _ => None,
        };
        classes.extend(class.map(HasSpan::start_offset));
        node.visit_children(|child| pending.push(child));
    }
    found.retain(|(offset, _)| !classes.contains(offset));
    found.sort_unstable();
    found
}

fn with_constants(
    mut text: Vec<u8>,
    written: &[(u32, Vec<u8>)],
    enable_short_tags: bool,
) -> Result<Vec<u8>> {
    if written.is_empty() {
        return Ok(text);
    }
    let file = File::ephemeral(Cow::Borrowed(b""), Cow::Owned(text.clone()));
    let arena = LocalArena::new();
    let printed = constants(parse(&arena, &file, enable_short_tags));
    let mut is_same = printed.len() == written.len();
    for ((offset, lower), (_, name)) in printed.iter().zip(written) {
        is_same &= lower.eq_ignore_ascii_case(name);
        let start = usize::try_from(*offset)?;
        if let Some(place) = text.get_mut(start..start + name.len()) {
            place.copy_from_slice(name);
        }
    }
    if !is_same {
        bail!("mago would change the name of a constant, so this file is left as it is");
    }
    Ok(text)
}

fn without_exit_commas(text: Vec<u8>, lexer: LexerSettings) -> Vec<u8> {
    let calls = [&b"exit"[..], b"die"];
    if !calls
        .iter()
        .any(|call| memchr::memmem::find(&text, call).is_some())
    {
        return text;
    }
    let commas = exit_commas(&text, lexer);
    let mut kept = 0..;
    text.into_iter()
        .filter(|_| {
            kept.next()
                .is_some_and(|offset| commas.binary_search(&offset).is_err())
        })
        .collect()
}

fn exit_commas(text: &[u8], settings: LexerSettings) -> Vec<u32> {
    let file = File::ephemeral(Cow::Borrowed(b""), Cow::Owned(text.to_vec()));
    let mut lexer = Lexer::new(Input::from_file(&file), settings);
    let mut open = Vec::new();
    let mut commas = Vec::new();
    let mut last: Option<(TokenKind, u32)> = None;
    let mut before = None;
    while let Some(Ok(token)) = lexer.advance() {
        if token.kind.is_trivia() {
            continue;
        }
        let previous = last.replace((token.kind, token.start.offset));
        let named = matches!(
            before,
            Some(
                TokenKind::MinusGreaterThan
                    | TokenKind::QuestionMinusGreaterThan
                    | TokenKind::ColonColon
                    | TokenKind::Function
            )
        );
        before = previous.map(|(kind, _)| kind);
        match token.kind {
            TokenKind::LeftParenthesis => {
                open.push(
                    !named && matches!(previous, Some((TokenKind::Exit | TokenKind::Die, _))),
                );
            }
            TokenKind::RightParenthesis => {
                if open.pop() == Some(true)
                    && let Some((TokenKind::Comma, offset)) = previous
                {
                    commas.push(offset);
                }
            }
            _ => {}
        }
    }
    commas
}

#[cfg(test)]
mod tests {
    use super::{Given, format_here};

    #[test]
    fn the_formatter_opens_no_settings_itself() {
        let folder = tempfile::tempdir().unwrap();
        let settings = [
            ("mago.toml", "extends = \"common.json\"\n"),
            ("common.json", "{\"formatter\": {\"tab-width\": 2}}\n"),
        ];
        for (name, text) in settings {
            std::fs::write(folder.path().join(name), text).unwrap();
        }
        let given = Given::find(folder.path()).unwrap();
        for (name, _) in settings {
            std::fs::remove_file(folder.path().join(name)).unwrap();
        }
        let text = "<?php\n\nfunction one()\n{\n    return 1;\n}\n";
        let formatted = format_here(&folder.path().join("a.php"), text, &given).unwrap();
        assert!(formatted.contains("\n  return 1;\n"), "{formatted}");
    }
}
