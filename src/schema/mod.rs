pub(crate) mod document;
pub(crate) mod fetch;
mod locate;
pub(crate) mod resolve;
mod yaml;
pub(crate) mod zod;

use std::cell::LazyCell;
use std::collections::{BTreeMap, HashMap};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, LazyLock};
use std::time::Instant;

use anyhow::{Context as _, Result, anyhow};
use clap::{Args, Subcommand};
use globset::{Glob, GlobBuilder, GlobMatcher, GlobSet, GlobSetBuilder};
use rayon::prelude::*;
use regex::Regex;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use self::document::{DocumentJson, DocumentNode};
use self::fetch::{Fetcher, as_ajv_reads, file_uri, is_remote};
use self::zod::Field;
use crate::diagnostic::{Diagnostic, Severity};
use crate::engine::Outcome;
use crate::output::Format;

pub(crate) const SCHEMASTORE_CATALOG: &str = "https://www.schemastore.org/api/json/catalog.json";

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Mapping {
    #[serde(deserialize_with = "crate::config::one_or_more")]
    #[schemars(with = "crate::config::OneOrMany")]
    pub(crate) files: Vec<String>,
    #[serde(deserialize_with = "crate::config::filled")]
    #[schemars(length(min = 1))]
    pub(crate) schema: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Rule {
    #[serde(default)]
    pub(crate) name: Option<String>,
    #[serde(deserialize_with = "crate::config::one_or_more")]
    #[schemars(with = "crate::config::OneOrMany")]
    pub(crate) files: Vec<String>,
    #[serde(default)]
    pub(crate) strict: bool,
    #[serde(default)]
    pub(crate) shape: BTreeMap<String, Field>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum Catalog {
    Enabled(bool),
    Location(String),
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SchemaConfig {
    #[serde(default)]
    pub(crate) mappings: Vec<Mapping>,
    #[serde(default)]
    pub(crate) rules: Vec<Rule>,
    #[serde(default)]
    pub(crate) catalog: Option<Catalog>,
    #[serde(default)]
    pub(crate) discover: Option<bool>,
    #[serde(default)]
    pub(crate) exclude: Vec<String>,
}

#[derive(Debug, Subcommand)]
pub(crate) enum SchemaCommand {
    #[command(
        about = "Validate JSON, YAML and TOML files against JSON Schema from $schema, [schema] mappings, rules or the SchemaStore catalog"
    )]
    Validate(ValidateArgs),
    #[command(
        about = "Print the JSON Schema for the page lists that urls-from under [audit.web] reads"
    )]
    AuditUrls,
}

#[derive(Debug, Args)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent CLI flags map naturally to bools"
)]
pub(crate) struct ValidateArgs {
    #[arg(
        help = "Files or directories to validate, defaults to every file with a schema in the project"
    )]
    paths: Vec<PathBuf>,
    #[arg(
        long,
        conflicts_with = "paths",
        help = "Only validate files staged in git"
    )]
    staged: bool,
    #[arg(
        long,
        value_name = "SCHEMA",
        help = "Validate the files against this schema path or URL instead"
    )]
    schema: Option<String>,
    #[arg(
        long,
        value_enum,
        help = "Output format, defaults to pretty, or github inside GitHub Actions"
    )]
    format: Option<Format>,
    #[arg(
        long,
        help = "Never fetch remote schemas; use only the cache under .rasp/cache/schemas"
    )]
    offline: bool,
    #[arg(long, help = "Fetch remote schemas again instead of using the cache")]
    refresh: bool,
    #[arg(long, help = "Exit non-zero when warnings are found")]
    deny_warnings: bool,
    #[arg(long, help = "Path to a rasp.toml")]
    config: Option<PathBuf>,
    #[arg(
        long,
        short,
        help = "Print only the problem count; machine formats print in full"
    )]
    quiet: bool,
    #[arg(
        long,
        help = "Show offending values in messages, as rasp.toml messages always do; values of secret keys stay masked"
    )]
    show_values: bool,
}

pub(crate) fn command(command: SchemaCommand) -> Result<ExitCode> {
    match command {
        SchemaCommand::Validate(args) => validate(&args),
        SchemaCommand::AuditUrls => {
            let text = crate::audit::pages::listed_schema_text();
            std::io::Write::write_all(&mut std::io::stdout().lock(), text.as_bytes())?;
            crate::footer::say_beside_data("Printed the schema for urls-from");
            Ok(ExitCode::SUCCESS)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Syntax {
    Json,
    Json5,
    Yaml,
    Toml,
}

impl Syntax {
    fn of(path: &Path) -> Option<Self> {
        let name = path.file_name()?.to_string_lossy().to_ascii_lowercase();
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase());
        Some(match ext.as_deref() {
            Some("json" | "webmanifest" | "har" | "geojson") => Self::Json,
            Some("jsonc" | "json5") => Self::Json5,
            Some("yaml" | "yml") => Self::Yaml,
            Some("toml") => Self::Toml,
            _ if name.ends_with("rc") || name == "composer.lock" => Self::Json5,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Source {
    Location(String),
    Rule(usize),
    Rasp(Vec<String>),
}

#[derive(Debug, Clone)]
struct Assigned {
    source: Source,
    label: String,
}

#[derive(Debug)]
struct Matchers {
    mappings: Vec<(GlobSet, String, String)>,
    rules: Vec<GlobSet>,
    catalog: Vec<(Vec<GlobMatcher>, Vec<GlobMatcher>, String, String)>,
    exclude: GlobSet,
}

fn glob_set(patterns: &[String]) -> Result<GlobSet> {
    let mut builder = GlobSetBuilder::new();
    for pattern in patterns {
        let trimmed = pattern.trim_start_matches("./");
        let normalized = if trimmed.contains('/') || trimmed.starts_with("**") {
            trimmed.to_owned()
        } else {
            format!("**/{trimmed}")
        };
        _ = builder.add(Glob::new(&normalized).with_context(|| format!("bad glob `{pattern}`"))?);
    }
    Ok(builder.build()?)
}

fn catalog_entries(value: &Value) -> Vec<(Vec<GlobMatcher>, Vec<GlobMatcher>, String, String)> {
    let Some(schemas) = value.get("schemas").and_then(Value::as_array) else {
        return Vec::new();
    };
    schemas
        .iter()
        .filter_map(|entry| {
            let url = entry.get("url")?.as_str()?.to_owned();
            let name = entry
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(&url)
                .to_owned();
            let mut include = Vec::new();
            let mut exclude = Vec::new();
            for pattern in entry
                .get("fileMatch")?
                .as_array()?
                .iter()
                .filter_map(Value::as_str)
            {
                let (target, raw) = pattern
                    .strip_prefix('!')
                    .map_or((&mut include, pattern), |rest| (&mut exclude, rest));
                let raw = raw.trim_start_matches('/');
                let normalized = if raw.contains('/') && !raw.starts_with("**") {
                    format!("**/{raw}")
                } else if raw.contains('/') {
                    raw.to_owned()
                } else {
                    format!("**/{raw}")
                };
                let glob = GlobBuilder::new(&normalized)
                    .literal_separator(true)
                    .build();
                if let Ok(glob) = glob {
                    target.push(glob.compile_matcher());
                }
            }
            (!include.is_empty()).then_some((include, exclude, url, name))
        })
        .collect()
}

static JSON: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"["'{,\s]\$schema["']?\s*:\s*["']([^"']+)["']"#).ok());
static YAML: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"(?m)^["']?\$schema["']?\s*:\s*["']?([^"'\s#]+)"#).ok());
static TOML: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"(?m)^["']?\$schema["']?\s*=\s*["']([^"']+)["']"#).ok());

fn discover_reference(text: &str, syntax: Syntax) -> Option<String> {
    let head: Vec<&str> = text.lines().take(20).collect();
    match syntax {
        Syntax::Yaml => {
            for line in &head {
                if let Some(rest) = line.trim().strip_prefix('#')
                    && let Some(at) = rest.find("yaml-language-server:")
                    && let Some(found) = rest.get(at..).and_then(|r| r.split("$schema=").nth(1))
                {
                    return Some(found.trim().to_owned());
                }
            }
        }
        Syntax::Toml => {
            for line in &head {
                if let Some(rest) = line.trim().strip_prefix("#:schema") {
                    return Some(rest.trim().to_owned());
                }
            }
        }
        Syntax::Json | Syntax::Json5 => {}
    }
    let regex = match syntax {
        Syntax::Json | Syntax::Json5 => &JSON,
        Syntax::Yaml => &YAML,
        Syntax::Toml => &TOML,
    };
    let found = regex.as_ref()?.captures(text)?.get(1)?.as_str().trim();
    let named = match parse_documents(text, syntax) {
        Ok(documents) => {
            let first = documents.first().and_then(|first| first.get("$schema"));
            first.and_then(Value::as_str)?.trim().to_owned()
        }
        Err(_) => found.to_owned(),
    };
    (!named.is_empty()).then_some(named)
}

fn resolve_reference(reference: &str, base_dir: &Path) -> String {
    if is_remote(reference) || reference.starts_with("file://") {
        return reference.to_owned();
    }
    let path = base_dir.join(reference);
    path.canonicalize()
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}

fn without_schema_key(mut document: Value) -> Value {
    if let Value::Object(map) = &mut document {
        drop(map.remove("$schema"));
    }
    document
}

fn is_meta_schema(reference: &str) -> bool {
    reference.starts_with("http://json-schema.org/")
        || reference.starts_with("https://json-schema.org/")
}

fn parse_documents(text: &str, syntax: Syntax) -> Result<Vec<Value>> {
    match syntax {
        Syntax::Json => serde_json::from_str(text)
            .map(|v| vec![v])
            .or_else(|_| {
                crate::deep_json::from_str(text)
                    .map(|v| vec![v])
                    .map_err(|e| anyhow!("{e}"))
            })
            .or_else(|error: anyhow::Error| {
                serde_json::from_str::<Value>(text)
                    .map(|v| vec![v])
                    .map_err(|e| anyhow!("{e}").context(error))
            }),
        Syntax::Json5 => crate::deep_json::from_str(text)
            .map(|v| vec![v])
            .map_err(|e| anyhow!("{e}")),
        Syntax::Yaml => yaml::documents(text),
        Syntax::Toml => {
            let table: toml::Value = toml::from_str(text)?;
            Ok(vec![zod::toml_to_json(&table)])
        }
    }
}

type Compiled = Result<Arc<jsonschema::Validator<DocumentJson>>, String>;

#[derive(Debug)]
struct Loader {
    fetcher: Fetcher,
    compiled: std::sync::Mutex<HashMap<Source, Compiled>>,
    rules: Vec<Value>,
    show_values: bool,
}

const ENGINE: &str = "the schema check";
const SECRET_WORDS: &[&str] = &["password", "passwd", "token", "secret", "key", "credential"];

fn secret_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    SECRET_WORDS.iter().any(|word| lower.contains(word))
}

fn holds_secret(value: &Value) -> bool {
    match value {
        Value::Object(map) => map
            .iter()
            .any(|(name, item)| secret_name(name) || holds_secret(item)),
        Value::Array(items) => items.iter().any(holds_secret),
        _ => false,
    }
}

fn marks_secret(node: &Value) -> bool {
    [("secret", true), ("x-secret", true), ("writeOnly", true)]
        .iter()
        .any(|(name, flag)| node.get(name).and_then(Value::as_bool) == Some(*flag))
        || node.get("format").and_then(Value::as_str) == Some("password")
}

fn resolve<'v>(root: &'v Value, node: &'v Value) -> &'v Value {
    let mut current = node;
    for _ in 0..16 {
        let Some(reference) = current.get("$ref").and_then(Value::as_str) else {
            break;
        };
        let Some(pointer) = reference.strip_prefix('#') else {
            break;
        };
        match root.pointer(pointer) {
            Some(next) => current = next,
            None => break,
        }
    }
    current
}

fn secret_in_schema(root: &Value, node: &Value, segments: &[String], depth: usize) -> bool {
    let node = resolve(root, node);
    if marks_secret(node) {
        return true;
    }
    if depth > 32 {
        return false;
    }
    let branches = ["allOf", "anyOf", "oneOf"].iter().any(|combinator| {
        node.get(combinator)
            .and_then(Value::as_array)
            .is_some_and(|items| {
                items
                    .iter()
                    .any(|branch| secret_in_schema(root, branch, segments, depth + 1))
            })
    });
    if branches {
        return true;
    }
    let Some((first, rest)) = segments.split_first() else {
        return false;
    };
    let child = node
        .get("properties")
        .and_then(|p| p.get(first))
        .or_else(|| {
            first
                .parse::<usize>()
                .ok()
                .and_then(|_| node.get("items").filter(|i| i.is_object()))
        })
        .or_else(|| node.get("additionalProperties").filter(|a| a.is_object()));
    child.is_some_and(|child| secret_in_schema(root, child, rest, depth + 1))
}

impl Loader {
    fn errors<'i>(
        &self,
        source: &Source,
        validator: &'i jsonschema::Validator<DocumentJson>,
        documents: &'i [Value],
        toml: bool,
    ) -> Vec<(usize, String, String, String)> {
        documents
            .iter()
            .enumerate()
            .flat_map(|(number, document)| {
                validator
                    .iter_errors(DocumentNode::new(document, toml))
                    .map(move |error| {
                        let pointer = error.instance_path().to_string();
                        let key = match error.kind() {
                            jsonschema::error::ValidationErrorKind::AdditionalProperties {
                                unexpected,
                            } => unexpected.first().map(String::as_str),
                            jsonschema::error::ValidationErrorKind::PropertyNames { error } => {
                                error.instance().as_str()
                            }
                            _ => None,
                        };
                        let at = key.map_or_else(
                            || pointer.clone(),
                            |key| {
                                format!("{pointer}/{}", key.replace('~', "~0").replace('/', "~1"))
                            },
                        );
                        (number, pointer, at, self.message(source, &error))
                    })
            })
            .collect()
    }

    fn schema_value(&self, source: &Source) -> Option<Value> {
        match source {
            Source::Rule(index) => self.rules.get(*index).cloned(),
            Source::Location(location) => self.fetcher.value(location).ok(),
            Source::Rasp(_) => Some(crate::config::schema()),
        }
    }

    fn message(&self, source: &Source, error: &jsonschema::ValidationError<'_>) -> String {
        let segments: Vec<String> = error
            .instance_path()
            .to_string()
            .split('/')
            .skip(1)
            .map(|s| s.replace("~1", "/").replace("~0", "~"))
            .collect();
        let secret = segments.iter().any(|s| secret_name(s))
            || holds_secret(error.instance())
            || self
                .schema_value(source)
                .is_some_and(|schema| secret_in_schema(&schema, &schema, &segments, 0));
        if secret || !(self.show_values || matches!(source, Source::Rasp(_))) {
            error.masked_with("***").to_string()
        } else {
            error.to_string()
        }
    }
}

static STRICT_REGEX: LazyLock<Option<jsonschema::Validator>> = LazyLock::new(|| {
    let schema = serde_json::json!({ "format": "regex" });
    let options = jsonschema::options().should_validate_formats(true);
    options.build(&schema).ok()
});

fn with_escaped_braces(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len());
    let mut rest = pattern;
    let mut is_class = false;
    while let Some(c) = rest.chars().next() {
        let mut length = c.len_utf8();
        match c {
            '\\' => {
                length += rest.chars().nth(1).map_or(0, char::len_utf8);
                let after = rest.get(length..).unwrap_or_default();
                let set = rest.chars().nth(1);
                let is_set = matches!(set, Some('w' | 'W' | 'd' | 'D' | 's' | 'S'));
                if is_class && is_set && after.starts_with('-') {
                    out.push_str(rest.get(..length).unwrap_or_default());
                    out.push('\\');
                    rest = after;
                    length = 1;
                }
            }
            '[' if !is_class => is_class = true,
            ']' if is_class => is_class = false,
            '{' if !is_class => {
                let end = rest.find('}').unwrap_or_default();
                let count = rest.get(1..end).unwrap_or_default();
                let is_count = count.starts_with(|c: char| c.is_ascii_digit())
                    && count.matches(',').count() < 2
                    && count.chars().all(|c| c.is_ascii_digit() || c == ',');
                if is_count {
                    length = end + 1;
                } else {
                    out.push('\\');
                }
            }
            ']' | '}' if !is_class => out.push('\\'),
            _ => {}
        }
        out.push_str(rest.get(..length).unwrap_or_default());
        rest = rest.get(length..).unwrap_or_default();
    }
    out
}

fn is_script_regex(pattern: &str) -> bool {
    STRICT_REGEX.as_ref().is_none_or(|strict| {
        let is_valid = |pattern: String| strict.is_valid(&Value::String(pattern));
        is_valid(pattern.to_owned()) || is_valid(with_escaped_braces(pattern))
    })
}

impl Loader {
    fn validator(&self, source: &Source) -> Compiled {
        if let Ok(cache) = self.compiled.lock()
            && let Some(found) = cache.get(source)
        {
            return found.clone();
        }
        let built = self.build(source);
        if let Ok(mut cache) = self.compiled.lock() {
            drop(cache.insert(source.clone(), built.clone()));
        }
        built
    }

    fn build(&self, source: &Source) -> Compiled {
        let (schema, base) = match source {
            Source::Rule(index) => (self.rules.get(*index).cloned().ok_or("missing rule")?, None),
            Source::Rasp(tables) => (crate::config::schema_of(tables), None),
            Source::Location(location) => {
                let schema = self.fetcher.value(location).map_err(|e| format!("{e:#}"))?;
                let base = if is_remote(location) || location.starts_with("file://") {
                    location.clone()
                } else {
                    file_uri(Path::new(location))
                };
                (as_ajv_reads(schema), Some(base))
            }
        };
        let options = || {
            ["base64", "base64url", "base32", "base32hex", "base16"]
                .into_iter()
                .fold(
                    jsonschema::ValidationOptions::<_, DocumentJson>::default(),
                    jsonschema::ValidationOptions::without_content_encoding_support,
                )
                .without_content_media_type_support("application/json")
                .with_retriever(self.fetcher.clone())
                .should_validate_formats(true)
                .with_format("regex", is_script_regex)
        };
        let strict = base.as_ref().map_or_else(
            || options().build(&schema),
            |base| options().with_base_uri(base.clone()).build(&schema),
        );
        match (strict, base) {
            (Ok(validator), _) => Ok(Arc::new(validator)),
            (Err(error), Some(base)) => options()
                .build(&serde_json::json!({ "$ref": base }))
                .map(Arc::new)
                .map_err(|_| format!("invalid schema: {error}")),
            (Err(error), None) => Err(format!("invalid schema: {error}")),
        }
    }
}

fn candidates(
    root: &Path,
    paths: &[PathBuf],
    include_unknown: &GlobSet,
    exclude: &GlobSet,
) -> Vec<PathBuf> {
    let starts: Vec<PathBuf> = if paths.is_empty() {
        vec![root.to_path_buf()]
    } else {
        paths.to_vec()
    };
    let mut found = Vec::new();
    for start in starts {
        if start.is_file() {
            found.push(start);
            continue;
        }
        let mut walk = rasp_grep::ignore::WalkBuilder::new(&start);
        _ = walk.hidden(false).filter_entry(|entry| {
            let name = entry.file_name();
            !(entry.depth() > 0
                && entry.file_type().is_some_and(|t| t.is_dir())
                && (name == ".git" || name == ".rasp" || name == "node_modules"))
        });
        let is_excluded = |place: &Path| exclude.is_match(crate::engine::relative(root, place));
        for entry in crate::skipped::walked_but(&walk, is_excluded) {
            if entry.file_type().is_none_or(|t| t.is_dir()) || crate::engine::is_special(&entry) {
                continue;
            }
            let path = entry.into_path();
            let relative = crate::engine::relative(root, &path);
            if Syntax::of(&path).is_some() || include_unknown.is_match(&relative) {
                found.push(path);
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

fn staged(root: &Path, cwd: &Path, include_unknown: &GlobSet) -> Result<Vec<PathBuf>> {
    let mut selected = crate::selection::staged(&crate::hooks::toplevel(cwd)?)?;
    selected.retain(|path| {
        path.is_file()
            && path.starts_with(cwd)
            && (Syntax::of(path).is_some()
                || include_unknown.is_match(crate::engine::relative(root, path)))
    });
    crate::selection::leave_pointers_out(root, &mut selected);
    let mut files: Vec<PathBuf> = selected.into_iter().collect();
    files.sort();
    Ok(files)
}

fn diagnostic(
    path: &str,
    line: usize,
    rule: &str,
    severity: Severity,
    message: String,
) -> Diagnostic {
    Diagnostic {
        rule: rule.into(),
        severity,
        path: path.into(),
        line: line.max(1),
        column: 1,
        end_line: line.max(1),
        end_column: 1,
        message: message.into(),
        source: None,
        fixable: false,
        unsafe_fix: false,
    }
}

fn shapes(config: &SchemaConfig) -> Result<Vec<Value>> {
    let shape = |(index, rule): (usize, &Rule)| {
        zod::object_schema(&rule.shape, rule.strict, false, None).with_context(|| {
            let name = rule.name.clone();
            format!(
                "[[schema.rules]] {}",
                name.unwrap_or_else(|| format!("#{}", index + 1))
            )
        })
    };
    config.rules.iter().enumerate().map(shape).collect()
}

fn failures() -> Result<Vec<crate::engine::ToolFailure>> {
    let mut failed = crate::skipped::failures("schema");
    for failure in &failed {
        let message = crate::style::visible_but_colored(&failure.message);
        writeln!(rasp_write::stderr().lock(), "rasp: {message}")?;
    }
    failed.extend(crate::crash::failures());
    Ok(failed)
}

pub(crate) fn validate(args: &ValidateArgs) -> Result<ExitCode> {
    let started = Instant::now();
    let cwd = crate::canonical::working_folder()?;
    crate::cli::refuse_special(&args.paths)?;
    let (settings, root) = crate::config::schema_settings(&cwd, args.config.as_deref())?;
    let root = root.canonicalize().unwrap_or(root);
    let (config, problem) = match settings {
        Ok(settings) => (settings, None),
        Err(error) => (SchemaConfig::default(), Some(error)),
    };
    let config = &config;
    let fetcher = Fetcher {
        cache: crate::pipeline::cache_dir(&root).join("schemas"),
        offline: args.offline || crate::variables::is_offline(),
        refresh: args.refresh,
    };
    let rules = shapes(config)?;
    let catalog = config.catalog.as_ref();
    let catalog = match catalog.filter(|_| args.schema.is_none()) {
        None | Some(Catalog::Enabled(false)) => Vec::new(),
        Some(Catalog::Enabled(true)) => catalog_entries(&fetcher.value(SCHEMASTORE_CATALOG)?),
        Some(Catalog::Location(location)) => {
            let location = resolve_reference(location, &root);
            catalog_entries(&fetcher.value(&location)?)
        }
    };
    let matchers = Matchers {
        mappings: config
            .mappings
            .iter()
            .map(|m| {
                Ok((
                    glob_set(&m.files)?,
                    resolve_reference(&m.schema, &root),
                    m.schema.clone(),
                ))
            })
            .collect::<Result<Vec<_>>>()?,
        rules: config
            .rules
            .iter()
            .map(|r| glob_set(&r.files))
            .collect::<Result<Vec<_>>>()?,
        catalog,
        exclude: glob_set(&config.exclude)?,
    };
    let mut explicit_globs: Vec<String> = config
        .mappings
        .iter()
        .flat_map(|m| m.files.clone())
        .collect();
    explicit_globs.extend(config.rules.iter().flat_map(|r| r.files.clone()));
    let include_unknown = glob_set(&explicit_globs)?;
    let paths = args
        .paths
        .iter()
        .map(|p| {
            cwd.join(p)
                .canonicalize()
                .with_context(|| format!("no such path {}", p.display()))
        })
        .collect::<Result<Vec<_>>>()?;
    let explicit_files = !paths.is_empty();
    let files = if args.staged {
        staged(&root, &cwd, &include_unknown)?
    } else {
        candidates(&root, &paths, &include_unknown, &matchers.exclude)
    };
    let discover = config.discover.unwrap_or(true);
    let forced = args.schema.as_ref().map(|s| resolve_reference(s, &cwd));
    let schema_loader = Loader {
        fetcher,
        compiled: std::sync::Mutex::new(HashMap::new()),
        rules,
        show_values: args.show_values,
    };
    rasp_write::start_workers(None)?;
    let results: Vec<(bool, Vec<Diagnostic>)> = files
        .par_iter()
        .map(|path| {
            let relative = crate::engine::relative(&root, path);
            if matchers.exclude.is_match(&relative) {
                return (false, Vec::new());
            }
            let Some(_working) = rasp_crash::working(ENGINE, path) else {
                return (false, Vec::new());
            };
            check_file(
                path,
                &relative,
                &matchers,
                &schema_loader,
                forced.as_deref(),
                discover,
                explicit_files,
                &config.rules,
            )
        })
        .collect();
    let files_checked = results.iter().filter(|(checked, _)| *checked).count();
    let mut diagnostics: Vec<Diagnostic> = results.into_iter().flat_map(|(_, d)| d).collect();
    let is_shown = |diagnostic: &Diagnostic| {
        let names = &crate::config::FILE_NAMES;
        diagnostic.severity == Severity::Error
            && names.iter().any(|name| diagnostic.path.ends_with(name))
    };
    if let Some(problem) = problem.filter(|_| !diagnostics.iter().any(is_shown)) {
        return Err(problem);
    }
    diagnostics.sort();
    let outcome = Outcome {
        diagnostics,
        files_checked,
        failed: failures()?,
        duration: started.elapsed(),
        ..Outcome::default()
    };
    crate::env::finish(&outcome, &root, args.format, args.quiet, args.deny_warnings)
}

#[expect(
    clippy::too_many_arguments,
    reason = "the per-file check needs the shared run state"
)]
#[expect(
    clippy::too_many_lines,
    reason = "the schema sources are tried in a fixed order in one place"
)]
fn check_file(
    path: &Path,
    relative: &str,
    matchers: &Matchers,
    loader: &Loader,
    forced: Option<&str>,
    discover: bool,
    explicit: bool,
    rules: &[Rule],
) -> (bool, Vec<Diagnostic>) {
    let mut found = Vec::new();
    let syntax = Syntax::of(path).unwrap_or(Syntax::Json5);
    let mut assigned: Vec<Assigned> = Vec::new();
    if let Some(forced) = forced {
        assigned.push(Assigned {
            source: Source::Location(forced.to_owned()),
            label: forced.to_owned(),
        });
    } else {
        for (set, schema, label) in &matchers.mappings {
            if set.is_match(relative) {
                assigned.push(Assigned {
                    source: Source::Location(schema.clone()),
                    label: label.clone(),
                });
            }
        }
        for (index, set) in matchers.rules.iter().enumerate() {
            if set.is_match(relative) {
                let label = rules
                    .get(index)
                    .and_then(|r| r.name.clone())
                    .unwrap_or_else(|| format!("rasp.toml [[schema.rules]] #{}", index + 1));
                assigned.push(Assigned {
                    source: Source::Rule(index),
                    label,
                });
            }
        }
    }
    let file_name = path
        .file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned());
    let is_config =
        crate::config::is_config_name(&file_name, cfg!(any(target_os = "macos", windows)));
    let text = match crate::engine::read_text(path) {
        Ok(text) => text,
        Err(error) => {
            if !assigned.is_empty() || explicit {
                found.push(diagnostic(
                    relative,
                    1,
                    "schema-parse",
                    Severity::Error,
                    format!("cannot read the file: {error}"),
                ));
            } else if is_config || discover && error.kind() != std::io::ErrorKind::InvalidData {
                drop(crate::skipped::named::<String>(path, Err(error)));
            }
            return (!assigned.is_empty(), found);
        }
    };
    if is_config {
        assigned.push(Assigned {
            source: Source::Rasp(Vec::new()),
            label: "rasp schema".to_owned(),
        });
    }
    if forced.is_none() && discover && assigned.is_empty() {
        let base_dir = path.parent().unwrap_or(path);
        if let Some(reference) =
            discover_reference(&text, syntax).filter(|reference| !is_meta_schema(reference))
        {
            let resolved = resolve_reference(&reference, base_dir);
            assigned.push(Assigned {
                source: Source::Location(resolved),
                label: reference,
            });
        }
    }
    if assigned.is_empty() {
        for (include, exclude, url, name) in &matchers.catalog {
            let hit = |m: &GlobMatcher| m.is_match(relative) || m.is_match(&file_name);
            if include.iter().any(hit) && !exclude.iter().any(hit) {
                assigned.push(Assigned {
                    source: Source::Location(url.clone()),
                    label: format!("{name} (SchemaStore)"),
                });
                break;
            }
        }
    }
    if assigned.is_empty() {
        if explicit {
            found.push(diagnostic(
                relative,
                1,
                "schema-missing",
                Severity::Warn,
                "No schema applies to this file".to_owned(),
            ));
        }
        return (false, found);
    }
    let documents = match parse_documents(&text, syntax) {
        Ok(documents) => documents,
        Err(error) => {
            let message = format!("{error:#}");
            let line = message
                .split("line ")
                .nth(1)
                .and_then(|rest| rest.split(|c: char| !c.is_ascii_digit()).next())
                .and_then(|digits| digits.parse().ok())
                .unwrap_or(1);
            found.push(diagnostic(
                relative,
                line,
                "schema-parse",
                Severity::Error,
                format!("cannot parse the file: {message}"),
            ));
            return (true, found);
        }
    };
    name_the_tables(&mut assigned, &documents);
    let named: Vec<Value> = documents
        .iter()
        .filter(|document| document.get("$schema").is_some())
        .cloned()
        .map(without_schema_key)
        .collect();
    let bare = (named.len() == documents.len()).then_some(named);
    let lines = LazyCell::new(|| locate::Lines::new(&text, syntax));
    for schema in &assigned {
        let reported = loader.validator(&schema.source).map(|validator| {
            let errors = |documents: &[Value]| {
                let is_toml = syntax == Syntax::Toml;
                loader.errors(&schema.source, &validator, documents, is_toml)
            };
            let reported = errors(&documents);
            match bare.as_deref().filter(|_| !reported.is_empty()).map(errors) {
                Some(bare) if bare.len() <= reported.len() => bare,
                _ => reported,
            }
        });
        let reported = match reported {
            Ok(reported) => reported,
            Err(error) => {
                found.push(diagnostic(
                    relative,
                    1,
                    "schema-load",
                    Severity::Error,
                    format!("cannot load schema {}: {error}", schema.label),
                ));
                continue;
            }
        };
        for (number, pointer, at, message) in reported {
            let line = lines.line(&at, number);
            let at = if pointer.is_empty() {
                "/".to_owned()
            } else {
                pointer
            };
            found.push(diagnostic(
                relative,
                line,
                "schema",
                Severity::Error,
                format!("{at}: {message} ({})", schema.label),
            ));
        }
    }
    if assigned
        .iter()
        .any(|schema| matches!(schema.source, Source::Rasp(_)))
    {
        for (at, message) in documents.first().map_or_default(unknown_rule_ids) {
            let line = lines.line(&at, 0);
            found.push(diagnostic(
                relative,
                line,
                "schema",
                Severity::Error,
                format!("{at}: {message} (rasp schema)"),
            ));
        }
    }
    (true, found)
}

fn name_the_tables(assigned: &mut [Assigned], documents: &[Value]) {
    for schema in assigned {
        if let Source::Rasp(tables) = &mut schema.source {
            *tables = names_of_tables(documents);
        }
    }
}

fn names_of_tables(documents: &[Value]) -> Vec<String> {
    let mut names: Vec<String> = documents
        .iter()
        .filter_map(Value::as_object)
        .flatten()
        .flat_map(|(name, table)| match table.as_object() {
            Some(parts) if !parts.is_empty() => {
                parts.keys().map(|part| format!("{name}.{part}")).collect()
            }
            _ => vec![name.clone()],
        })
        .collect();
    names.sort_unstable();
    names.dedup();
    names
}

fn unknown_rule_ids(document: &Value) -> Vec<(String, String)> {
    let custom: Vec<&str> = document
        .get("custom")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|rule| rule.get("id").and_then(Value::as_str))
        .collect();
    let overrides = document
        .get("overrides")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(index, item)| {
            (
                format!("/overrides/{index}/rules"),
                " in [[overrides]] rules",
                item.get("rules"),
            )
        });
    let custom = custom.as_slice();
    std::iter::once(("/rules".to_owned(), " in [rules]", document.get("rules")))
        .chain(overrides)
        .flat_map(|(pointer, place, rules)| {
            rules
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
                .filter_map(move |(id, _)| {
                    crate::rules::unknown_message(id, place, custom)
                        .map(|message| (format!("{pointer}/{id}"), message))
                })
        })
        .collect()
}
