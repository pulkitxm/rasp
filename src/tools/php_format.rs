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
use mago_span::HasSpan as _;
use mago_syntax::cst::{
    Access, Argument, ArgumentList, Call, Construct, Expression, Literal, Node, Program,
};
use mago_syntax::lexer::Lexer;
use mago_syntax::parser::parse_file_with_settings;
use mago_syntax::settings::{LexerSettings, ParserSettings};
use mago_syntax::token::TokenKind;
use mago_syntax_core::input::Input;
use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::{Map, Value};

use super::php::{CONFIG_NAMES, MAGO, OLDEST_PHP, project_version};
use super::php_meaning::{Meaning, Reordered, with_unix_lines};
use super::tool_key::Key;
use crate::fmt::depth::MAX_NESTING;

const MAX_TREE_DEPTH: usize = 5_000;
const MAX_TYPE_MEMBERS: usize = 8_000;
const MAX_COPIED_NODES: u64 = 500_000;
const MAX_COPIES: u64 = 8;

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
    fn load(root: &Path, dir: &Path) -> Result<Self> {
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
        if let Some(version) = project_version(dir, Some(OLDEST_PHP)) {
            settings.php_version = version
                .parse()
                .map_err(|error| anyhow!("invalid PHP version {version}: {error}"))?;
            settings.allow_unsupported_php_version = true;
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

fn parser_overflows(file: &File, settings: LexerSettings) -> Option<String> {
    let mut lexer = Lexer::new(Input::from_file(file), settings);
    let mut parens = 0_usize;
    let mut members = 0_usize;
    while let Some(Ok(token)) = lexer.advance() {
        match token.kind {
            TokenKind::LeftParenthesis => parens += 1,
            TokenKind::RightParenthesis => parens = parens.saturating_sub(1),
            TokenKind::Pipe | TokenKind::Ampersand | TokenKind::Question => members += 1,
            TokenKind::QualifiedIdentifier | TokenKind::FullyQualifiedIdentifier => {}
            kind if kind.is_trivia() || kind.is_identifier_maybe_reserved() => {}
            _ => members = 0,
        }
        if parens > MAX_NESTING {
            return Some(format!(
                "nested more than {MAX_NESTING} levels deep, too deep to format"
            ));
        }
        if members > MAX_TYPE_MEMBERS {
            return Some(format!(
                "a type with more than {MAX_TYPE_MEMBERS} members, too long to format"
            ));
        }
    }
    None
}

fn too_deep(program: &Program<'_>, text: &[u8], width: usize) -> Option<String> {
    let mut nodes = 0_u64;
    let mut extra = 0_u64;
    let mut pending = vec![(Node::Program(program), 0_usize, 1_u64)];
    while let Some((node, depth, copies)) = pending.pop() {
        nodes += 1;
        extra = extra.saturating_add(copies - 1);
        if depth > MAX_TREE_DEPTH {
            return Some(format!(
                "nested more than {MAX_TREE_DEPTH} levels deep, too deep to format"
            ));
        }
        if let Some(problem) = misread(node) {
            return Some(problem.to_owned());
        }
        let copies = copies.saturating_mul(match node {
            Node::ArgumentList(list) => {
                let values: Vec<_> = list
                    .arguments
                    .iter()
                    .map(|one| (one.start_offset(), Some(one.value())))
                    .collect();
                copies_of(&values, text, width)
            }
            Node::PartialArgumentList(list) => {
                let values: Vec<_> = list
                    .arguments
                    .iter()
                    .map(|one| (one.start_offset(), one.value()))
                    .collect();
                copies_of(&values, text, width)
            }
            _ => 1,
        });
        node.visit_children(|child| pending.push((child, depth + 1, copies)));
    }
    (extra > MAX_COPIED_NODES.saturating_add(nodes.saturating_mul(MAX_COPIES)))
        .then(|| "too many calls inside closures and arrays of other calls to format".to_owned())
}

fn misread(node: Node<'_, '_>) -> Option<&'static str> {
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
        Node::MethodCall(call) => call.object,
        Node::NullSafeMethodCall(call) => call.object,
        Node::StaticMethodCall(call) => call.class,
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
            | Expression::Construct(Construct::Exit(_) | Construct::Die(_))
    )
    .then_some("mago would remove parentheses that PHP needs around a number or an `exit`")
}

fn copies_of(values: &[(u32, Option<&Expression<'_>>)], text: &[u8], width: usize) -> u64 {
    match values {
        [(start, Some(only))] if hugs(only) && !commented(*start, only, text) => 1,
        [(_, Some(first)), (_, Some(last))]
            if breaks(last) && (breaks(first) || fits_on_a_line(first, width)) =>
        {
            1
        }
        [(_, Some(first)), _] if may_break(first, text) => 3,
        [.., (_, Some(before)), (_, Some(last))] if before.node_kind() == last.node_kind() => 1,
        [.., (_, Some(last))] if may_break(last, text) => 2,
        _ => 1,
    }
}

fn commented(start: u32, value: &Expression<'_>, text: &[u8]) -> bool {
    text.get(start as usize..value.start_offset() as usize)
        .is_none_or(|before| before.iter().any(|byte| matches!(byte, b'/' | b'#')))
}

fn hugs(value: &Expression<'_>) -> bool {
    let list = match value {
        Expression::Call(Call::Function(call)) => &call.argument_list,
        Expression::Call(Call::StaticMethod(call)) => &call.argument_list,
        _ => return breaks(value),
    };
    match list.arguments.as_slice() {
        [] => false,
        [only] => !matches!(
            only.value(),
            Expression::Call(inner) if inner.get_argument_list().arguments.is_empty()
        ),
        _ => true,
    }
}

const fn breaks(value: &Expression<'_>) -> bool {
    matches!(
        value,
        Expression::Array(_)
            | Expression::LegacyArray(_)
            | Expression::List(_)
            | Expression::Closure(_)
            | Expression::AnonymousClass(_)
            | Expression::Match(_)
    )
}

fn fits_on_a_line(value: &Expression<'_>, width: usize) -> bool {
    match value {
        Expression::Literal(Literal::String(string)) => {
            string.raw.len() < width && !string.raw.contains(&b'\n')
        }
        Expression::Parenthesized(inner) => fits_on_a_line(inner.expression, width),
        Expression::UnaryPrefix(operation) => fits_on_a_line(operation.operand, width),
        Expression::Binary(operation) => {
            fits_on_a_line(operation.lhs, width) && fits_on_a_line(operation.rhs, width)
        }
        Expression::ArrayAccess(access) => {
            fits_on_a_line(access.array, width) && fits_on_a_line(access.index, width)
        }
        Expression::Call(call) if call.get_argument_list().arguments.is_empty() => match call {
            Call::Function(call) => fits_on_a_line(call.function, width),
            Call::Method(call) => call.method.is_identifier() && fits_on_a_line(call.object, width),
            Call::NullSafeMethod(call) => {
                call.method.is_identifier() && fits_on_a_line(call.object, width)
            }
            Call::StaticMethod(call) => {
                call.method.is_identifier() && fits_on_a_line(call.class, width)
            }
        },
        Expression::Literal(_)
        | Expression::Static(_)
        | Expression::Parent(_)
        | Expression::Self_(_)
        | Expression::Identifier(_)
        | Expression::Variable(_)
        | Expression::ConstantAccess(_)
        | Expression::MagicConstant(_)
        | Expression::Access(Access::ClassConstant(_)) => true,
        _ => false,
    }
}

fn may_break(value: &Expression<'_>, text: &[u8]) -> bool {
    let mut pending = vec![value];
    while let Some(value) = pending.pop() {
        let list = match value {
            Expression::ArrowFunction(_) | Expression::CompositeString(_) => return true,
            value if breaks(value) => return true,
            Expression::Literal(Literal::String(string)) => {
                if string.raw.iter().any(|byte| matches!(byte, b'\n' | b'\r')) {
                    return true;
                }
                None
            }
            Expression::Binary(operation) => {
                pending.push(operation.lhs);
                None
            }
            Expression::Parenthesized(inner) => {
                pending.push(inner.expression);
                None
            }
            Expression::Instantiation(new) => new.argument_list.as_ref(),
            Expression::Call(call) => Some(call.get_argument_list()),
            _ => None,
        };
        if let Some(list) = list {
            if written_broken(list, text) {
                return true;
            }
            pending.extend(list.arguments.iter().map(Argument::value));
        }
    }
    false
}

fn written_broken(list: &ArgumentList<'_>, text: &[u8]) -> bool {
    let arguments = list.arguments.as_slice();
    let Some(first) = arguments.first() else {
        return false;
    };
    let gap = list.left_parenthesis.start.offset as usize..first.span().start.offset as usize;
    arguments.len() > 1
        && (text.get(gap).is_some_and(|gap| gap.contains(&b'\n'))
            || arguments
                .iter()
                .all(|argument| matches!(argument, Argument::Named(_))))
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
    if text.is_empty() {
        return Ok(String::new());
    }
    let path = std::path::absolute(path)?;
    let dir = path.parent().unwrap_or(&path);
    let root = dir
        .ancestors()
        .find(|dir| local_config(dir).is_some())
        .unwrap_or(dir);
    let settings = Settings::load(root, dir)?;
    let Some(file) = settings.select(&path, text)? else {
        return Ok(text.to_owned());
    };
    let short_tags = settings.parser.enable_short_tags;
    let lexer = LexerSettings {
        enable_short_tags: short_tags,
    };
    if let Some(problem) = parser_overflows(&file, lexer) {
        bail!("{problem}");
    }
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
    if let Some(problem) = too_deep(program, text.as_bytes(), style.print_width) {
        bail!("{problem}");
    }
    let formatted = Formatter::new(&arena, settings.php_version, style).format(&file, program);
    let formatted = if settings.php_version < PHPVersion::PHP84 {
        without_exit_commas(formatted.to_vec(), lexer)
    } else {
        formatted.to_vec()
    };
    if formatted == text.as_bytes() {
        return Ok(text.to_owned());
    }
    let reordered = Reordered::by(&style);
    let before = Meaning::of(&file, program, lexer, reordered);
    drop(arena);
    let output = File::ephemeral(file.name.clone(), Cow::Owned(formatted));
    let arena = LocalArena::new();
    let written = parse(&arena, &output, short_tags);
    if let Some(error) = written.errors.first() {
        bail!("mago would break this file, so it is left as it is: {error}");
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
