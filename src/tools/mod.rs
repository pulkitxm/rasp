mod actions;
mod batch;
mod build_blocks;
mod build_options;
pub(crate) mod cache_home;
pub(crate) mod cfamily;
mod checkstyle_compat;
mod checkstyle_config;
pub(crate) mod dart;
mod dart_fix;
mod docker;
pub(crate) mod golang;
mod infra;
mod install;
pub(crate) mod java;
mod java_rules;
pub(crate) mod jvm;
pub(crate) mod kotlin;
mod ktlint_options;
mod links;
mod lint_cache;
pub(crate) mod managed;
mod message;
mod mirror;
pub(crate) mod other_setups;
pub(crate) mod php;
mod plugin_pom;
mod pmd_config;
pub(crate) mod project_formatter;
pub(crate) mod proto;
pub(crate) mod relative;
mod rubocop_args;
pub(crate) mod ruby;
pub(crate) mod rust;
pub(crate) mod rust_format;
mod settings_keys;
pub(crate) mod shell;
mod spotless;
#[cfg(feature = "sql")]
mod sql;
mod sql_config;
pub(crate) mod swift;
pub(crate) mod terraform;
pub(crate) mod tool_key;
mod unchecked;

pub(crate) use self::cfamily::CppLint;
pub(crate) use self::golang::GoFormat;
pub(crate) use self::java::{JavaFormat, JavaLint};
pub(crate) use self::links::LinksLint;
pub(crate) use self::proto::ProtobufLint;
pub(crate) use self::shell::ShellFormat;
pub(crate) use self::sql_config::{SqlConfig, configure_sql, say_sql_dialects};
pub(crate) use self::terraform::TerraformLint;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Output};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

use anyhow::{Result, bail};
use rayon::prelude::*;
use twox_hash::XxHash3_128;

use crate::config::{Config, FmtConfig, Group, Home, Tree};
use crate::diagnostic::{Diagnostic, Fix, LineIndex, Severity};
use crate::engine::{self, Outcome, Plan, ToolFailure};
pub(crate) use settings_keys::SettingsKeys;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Formatter {
    Shfmt,
    Gofmt,
    SwiftFormat,
    Ktlint,
    Dart,
    Terraform,
    Rustfmt,
    ClangFormat,
    Java,
    Buf,
    Mago,
    Rubocop,
    #[cfg(feature = "sql")]
    Sqruff,
}

impl Formatter {
    pub(crate) const fn is_built_in(self) -> bool {
        match self {
            Self::Gofmt => true,
            #[cfg(feature = "sql")]
            Self::Sqruff => true,
            _ => false,
        }
    }

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Shfmt => "shfmt",
            Self::Gofmt => "gofmt",
            Self::SwiftFormat => "swift-format",
            Self::Ktlint => "ktlint",
            Self::Dart => "dart format",
            Self::Terraform => "terraform fmt",
            Self::Rustfmt => "rustfmt",
            Self::ClangFormat => "clang-format",
            Self::Java => "google-java-format",
            Self::Buf => "buf format",
            Self::Mago => "mago format",
            Self::Rubocop => "rubocop",
            #[cfg(feature = "sql")]
            Self::Sqruff => "sqruff fix",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Linter {
    Shellcheck,
    Hadolint,
    Actionlint,
    Govet,
    Swiftlint,
    Ktlint,
    Dart,
    Clippy,
    Buf,
    Mago,
    Rubocop,
    Lychee,
    ClangTidy,
    Java,
    Tflint,
    #[cfg(feature = "sql")]
    Sqruff,
}

impl Linter {
    pub(crate) const fn tool(self) -> &'static str {
        match self {
            Self::Shellcheck => "shellcheck",
            Self::Hadolint => "hadolint",
            Self::Actionlint => "actionlint",
            Self::Govet => "go vet",
            Self::Swiftlint => "swiftlint",
            Self::Ktlint => "ktlint",
            Self::Dart => "dart analyze",
            Self::Clippy => "clippy",
            Self::Buf => "buf lint",
            Self::Mago => "mago",
            Self::Rubocop => "rubocop",
            Self::Lychee => "lychee",
            Self::ClangTidy => "clang-tidy",
            Self::Java => "checkstyle or pmd",
            Self::Tflint => "tflint",
            #[cfg(feature = "sql")]
            Self::Sqruff => "sqruff",
        }
    }
}

pub(crate) type EngineFailure = (Linter, anyhow::Error);

#[derive(Debug, Clone)]
pub(crate) struct FileFailure {
    pub(crate) tool: &'static str,
    pub(crate) path: String,
    pub(crate) reason: String,
    pub(crate) stopped: bool,
}

impl FileFailure {
    pub(crate) fn new(tool: &'static str, path: &str, error: &anyhow::Error) -> Self {
        Self {
            tool,
            path: if path.is_empty() { "the project" } else { path }.to_owned(),
            reason: format!("{error:#}"),
            stopped: hit_a_limit(error),
        }
    }

    pub(crate) fn left_out(engine: &'static str, file: &Path, path: &str) -> Option<Self> {
        let reason = rasp_crash::left_out(engine, file)?;
        rasp_crash::tell(engine, file);
        Some(Self {
            tool: engine,
            path: path.to_owned(),
            reason,
            stopped: false,
        })
    }

    pub(crate) fn leaves_sql_unread(&self) -> bool {
        self.tool == "sqruff"
    }
}

impl std::fmt::Display for FileFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} could not lint {}: {}",
            self.tool, self.path, self.reason
        )
    }
}

impl std::error::Error for FileFailure {}

#[derive(Debug)]
pub(crate) struct LostCheck(pub(crate) FileFailure);

impl std::fmt::Display for LostCheck {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for LostCheck {}

#[derive(Debug)]
pub(crate) struct FixFailure {
    tool: &'static str,
    reason: String,
    stopped: bool,
}

impl std::fmt::Display for FixFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} could not fix its files: {}", self.tool, self.reason)
    }
}

impl std::error::Error for FixFailure {}

pub(crate) fn leaves_unchecked(error: &anyhow::Error) -> bool {
    hit_a_limit(error)
        || error
            .downcast_ref::<FileFailure>()
            .is_some_and(|failure| failure.tool == Linter::Ktlint.tool())
}

pub(crate) fn hit_a_limit(error: &anyhow::Error) -> bool {
    error.is::<crate::child::Stopped>()
        || error
            .downcast_ref::<FileFailure>()
            .is_some_and(|failure| failure.stopped)
        || error
            .downcast_ref::<FixFailure>()
            .is_some_and(|failure| failure.stopped)
}

#[derive(Debug)]
struct Crashed(String);

impl std::fmt::Display for Crashed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Crashed {}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct Found {
    pub(crate) rule: String,
    pub(crate) severity: Severity,
    pub(crate) path: String,
    pub(crate) line: usize,
    pub(crate) column: usize,
    pub(crate) end_line: usize,
    pub(crate) end_column: usize,
    pub(crate) message: String,
    pub(crate) fixes: Vec<Fix>,
}

pub(crate) fn run_tool(
    tool: &'static managed::Tool,
    args: &[String],
    stdin: Option<&str>,
    cwd: Option<&Path>,
    limits: crate::child::Limits,
) -> Result<Output> {
    run_tool_with(tool, args, &[], stdin, cwd, limits)
}

fn run_tool_with(
    tool: &'static managed::Tool,
    args: &[String],
    settings: &[(&str, &Path)],
    stdin: Option<&str>,
    cwd: Option<&Path>,
    limits: crate::child::Limits,
) -> Result<Output> {
    let binary = tool.binary()?;
    let mut command = Command::new(&binary);
    _ = command.args(args).envs(settings.iter().copied());
    if let Some(dir) = cwd.filter(|dir| !dir.as_os_str().is_empty()) {
        _ = command.current_dir(dir);
    }
    crate::child::output(&mut command, stdin, limits)
        .map_err(|error| tool.without_loader(&binary, error))
}

pub(crate) struct Corrected {
    pub(crate) path: PathBuf,
    pub(crate) before: Vec<u8>,
    pub(crate) after: Vec<u8>,
}

#[derive(Default)]
pub(crate) struct Fixed {
    files: usize,
    failures: Vec<anyhow::Error>,
    notes: Vec<String>,
}

const SAVED: &str = "saved by a fixer";

fn saved_before(file: &Path) -> bool {
    rasp_crash::kept(SAVED, file).is_some()
}

impl Fixed {
    pub(crate) fn save(&mut self, files: impl IntoIterator<Item = Corrected>) {
        let writers = crate::write::writers();
        for file in files.into_iter().filter(|file| file.before != file.after) {
            self.files += usize::from(!saved_before(&file.path));
            let saved = file.path.clone();
            writers.update_and(&file.path, file.before, file.after, move || {
                rasp_crash::keep(SAVED, &saved, String::new());
            });
        }
        for unsaved in writers.finish() {
            self.files -= usize::from(!saved_before(&unsaved.path));
            self.fail(engine::Unsaved::new(&unsaved.path, unsaved.error));
        }
    }

    pub(crate) fn fail(&mut self, error: impl Into<anyhow::Error>) {
        self.failures.push(error.into());
    }

    pub(crate) fn note(&mut self, note: String) {
        self.notes.push(note);
    }

    fn and(mut self, other: Self) -> Self {
        self.files += other.files;
        self.failures.extend(other.failures);
        self.notes.extend(other.notes);
        self
    }
}

impl From<Result<usize>> for Fixed {
    fn from(result: Result<usize>) -> Self {
        let mut fixed = Self::default();
        match result {
            Ok(files) => fixed.files = files,
            Err(error) => fixed.fail(error),
        }
        fixed
    }
}

pub(crate) fn is_encoded(tool: Formatter, text: &str) -> bool {
    tool == Formatter::Rubocop && ruby::other_encoding(text.as_bytes()).is_some()
}

pub(crate) fn formatter(name: &str) -> Option<Formatter> {
    #[cfg(feature = "sql")]
    if sql::is_sql(name) {
        return Some(Formatter::Sqruff);
    }
    if golang::is_go(name) {
        return Some(Formatter::Gofmt);
    }
    if terraform::is_terraform(name) {
        return Some(Formatter::Terraform);
    }
    if cfamily::is_c_family(name) {
        return Some(Formatter::ClangFormat);
    }
    if java::is_java(name) {
        return Some(Formatter::Java);
    }
    if proto::is_proto(name) {
        return Some(Formatter::Buf);
    }
    if php::is_php(name) {
        return Some(Formatter::Mago);
    }
    if ruby::is_ruby(name) && ruby::available() {
        return Some(Formatter::Rubocop);
    }
    if rust::is_rust(name) && rust::can_format() {
        return Some(Formatter::Rustfmt);
    }
    if dart::is_dart(name) && dart::available() {
        return Some(Formatter::Dart);
    }
    if kotlin::is_kotlin(name) {
        return Some(Formatter::Ktlint);
    }
    if swift::is_swift(name) && swift::can_format() {
        return Some(Formatter::SwiftFormat);
    }
    shell::is_shell(name).then_some(Formatter::Shfmt)
}

fn not_emptied(text: &str, formatted: String) -> Result<String> {
    if formatted.trim().is_empty() && !text.trim().is_empty() {
        bail!("the formatter printed nothing, so the file was left as it is");
    }
    Ok(formatted)
}

#[cfg(feature = "sql")]
pub(crate) fn has_settings_in_key(path: &Path) -> bool {
    sql::is_sql(&path.to_string_lossy())
}

#[cfg(not(feature = "sql"))]
pub(crate) const fn has_settings_in_key(_: &Path) -> bool {
    false
}

#[cfg(feature = "sql")]
pub(crate) fn settings_in_key(path: &Path) -> Option<u128> {
    sql::settings_hash(path).ok()
}

#[cfg(not(feature = "sql"))]
pub(crate) const fn settings_in_key(_: &Path) -> Option<u128> {
    None
}

#[cfg(feature = "sql")]
pub(crate) fn asked_the_project(path: &Path) -> bool {
    sql::asked_the_project(path)
}

#[cfg(not(feature = "sql"))]
pub(crate) const fn asked_the_project(_: &Path) -> bool {
    false
}

#[cfg(feature = "sql")]
pub(crate) fn is_refused_fix(error: &anyhow::Error) -> bool {
    error.is::<sql::RefusedFix>()
}

#[cfg(not(feature = "sql"))]
pub(crate) const fn is_refused_fix(_: &anyhow::Error) -> bool {
    false
}

pub(crate) fn is_refused_run(error: &anyhow::Error) -> bool {
    format!("{error:#}").contains(rubocop_args::REFUSED)
}

#[cfg(feature = "sql")]
pub(crate) fn keeps_code(path: &Path, before: &str, formatted: &str, after: &str) -> bool {
    !sql::is_sql(&path.to_string_lossy())
        || sql::keeps_code(path, before, formatted, after).unwrap_or(false)
}

#[cfg(not(feature = "sql"))]
pub(crate) const fn keeps_code(_: &Path, _: &str, _: &str, _: &str) -> bool {
    true
}

pub(crate) fn format(
    formatter: Formatter,
    path: &Path,
    text: &str,
    config: &FmtConfig,
) -> Result<String> {
    if formatter == Formatter::Mago && text.is_empty() {
        return Ok(String::new());
    }
    if docker::is_image(path, text) {
        return Ok(text.to_owned());
    }
    let output = match formatter {
        Formatter::Shfmt => shell::format(path, text, &config.shell),
        Formatter::Gofmt => golang::format(path, text, &config.go),
        Formatter::SwiftFormat => swift::format(path, text),
        Formatter::Ktlint => kotlin::format(path, text),
        Formatter::Dart => dart::format(path, text),
        Formatter::Terraform => terraform::format(text),
        Formatter::Rustfmt => rust::format(path, text),
        Formatter::ClangFormat => cfamily::format(path, text),
        Formatter::Java => java::format(path, text, &config.java),
        Formatter::Buf => proto::format(text),
        Formatter::Mago => php::format(path, text),
        Formatter::Rubocop => ruby::format(path, text),
        #[cfg(feature = "sql")]
        Formatter::Sqruff => sql::format(path, text),
    }?;
    not_emptied(text, output)
}

const LARGE_FILE: usize = 128 * 1024;

pub(crate) const BATCHED: [Formatter; 4] = [
    Formatter::Rubocop,
    Formatter::Dart,
    Formatter::Rustfmt,
    Formatter::SwiftFormat,
];

pub(crate) fn format_all(
    formatter: Formatter,
    files: &[(&Path, &str)],
    config: &FmtConfig,
) -> Result<Vec<Result<String>>> {
    let output = match formatter {
        Formatter::Rubocop => Ok(ruby::format_all(files)),
        Formatter::Dart => Ok(dart::format_all(files)),
        Formatter::Rustfmt => Ok(rust_format::format_all(files)),
        Formatter::SwiftFormat => swift::format_all(files),
        _ => Ok(files
            .iter()
            .map(|(path, text)| format(formatter, path, text, config))
            .collect()),
    }?;
    Ok(files
        .iter()
        .zip(output)
        .map(|((path, text), result)| {
            if docker::is_image(path, text) {
                return Ok((*text).to_owned());
            }
            not_emptied(text, result?)
        })
        .collect())
}

pub(crate) fn linter(path: &Path) -> Option<Linter> {
    if actions::is_workflow(path) {
        return Some(Linter::Actionlint);
    }
    let name = &*path.file_name()?.to_string_lossy();
    if docker::may_be_image(name)
        && std::fs::read_to_string(path).is_ok_and(|text| docker::is_image(path, &text))
    {
        return Some(Linter::Hadolint);
    }
    if shell::is_shell(name) {
        return Some(Linter::Shellcheck);
    }
    if golang::is_go(name) || golang::is_go_mod(name) {
        return Some(Linter::Govet);
    }
    if swift::is_swift(name) {
        return Some(Linter::Swiftlint);
    }
    if kotlin::is_kotlin(name) {
        return Some(Linter::Ktlint);
    }
    if dart::is_dart(name) || dart::is_dart_config(name) {
        return Some(Linter::Dart);
    }
    if rust::is_rust(name) {
        return Some(Linter::Clippy);
    }
    if proto::is_proto(name) {
        return Some(Linter::Buf);
    }
    if php::is_php(name) {
        return Some(Linter::Mago);
    }
    if ruby::is_ruby(name) {
        return Some(Linter::Rubocop);
    }
    if links::is_markdown(name) {
        return Some(Linter::Lychee);
    }
    if cfamily::is_c_family(name) && !cfamily::is_include_fragment(name) {
        return Some(Linter::ClangTidy);
    }
    if java::is_java(name) {
        return Some(Linter::Java);
    }
    if terraform::is_linted(name) {
        return Some(Linter::Tflint);
    }
    #[cfg(feature = "sql")]
    if sql::is_sql(name) {
        return Some(Linter::Sqruff);
    }
    (docker::is_dockerfile(name) && !crate::python::is_python(path)).then_some(Linter::Hadolint)
}

fn named(config: &Config, key: &str) -> bool {
    config.rules.contains_key(key) || config.overrides.iter().any(|o| o.rules.contains_key(key))
}

fn configured(config: &Config, rule: &str) -> bool {
    let family = rule.split_once('/').map_or(rule, |(family, _)| family);
    named(config, rule) || named(config, family)
}

fn reported_rule(config: &Config, rule: String) -> String {
    let Some((family, names)) = rule
        .split_once('/')
        .filter(|(_, names)| names.contains(','))
    else {
        return rule;
    };
    let aliases: Vec<String> = names
        .split(',')
        .map(|name| format!("{family}/{name}"))
        .collect();
    aliases
        .iter()
        .find(|alias| named(config, alias))
        .or_else(|| aliases.first())
        .cloned()
        .unwrap_or(rule)
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct LintOptions {
    pub(crate) fix: bool,
    pub(crate) online: bool,
}

#[cfg(feature = "sql")]
pub(crate) fn in_scope(
    root: &Path,
    files: Vec<PathBuf>,
    formats: bool,
    stdin: Option<&str>,
) -> Result<Vec<PathBuf>> {
    if files
        .iter()
        .any(|file| linter(file) == Some(Linter::Sqruff))
    {
        sql::in_scope(root, files, formats, stdin)
    } else {
        Ok(files)
    }
}

#[cfg(not(feature = "sql"))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "the signature is the one of the build with SQL"
)]
pub(crate) fn in_scope(
    _: &Path,
    files: Vec<PathBuf>,
    _: bool,
    _: Option<&str>,
) -> Result<Vec<PathBuf>> {
    Ok(files)
}

type Shares = BTreeMap<(Linter, String), (Arc<Home>, Vec<PathBuf>)>;

fn shares(root: &Path, tree: &Tree, files: &[PathBuf]) -> Result<Shares> {
    let mut homes: Vec<Arc<Home>> = Vec::new();
    let mut known = HashMap::new();
    let mut parts: BTreeMap<(usize, Linter), Vec<PathBuf>> = BTreeMap::new();
    let mut last: Option<(&Path, usize)> = None;
    for file in files {
        let Some(linter) = linter(file) else {
            continue;
        };
        let dir = file.parent().unwrap_or(root);
        let place = match last {
            Some((seen, place)) if seen.as_os_str() == dir.as_os_str() => place,
            _ => {
                let home = tree.home(dir)?;
                *known.entry(Arc::as_ptr(&home)).or_insert_with(|| {
                    homes.push(home);
                    homes.len() - 1
                })
            }
        };
        last = Some((dir, place));
        parts.entry((place, linter)).or_default().push(file.clone());
    }
    let mut shares = Shares::new();
    for ((place, linter), files) in parts {
        let Some(home) = homes.get(place) else {
            continue;
        };
        let (_, all) = shares
            .entry((linter, lint_settings(linter, &home.config)))
            .or_insert_with(|| (Arc::clone(home), Vec::new()));
        let joins = !all.is_empty();
        all.extend(files);
        if joins {
            all.sort();
        }
    }
    Ok(shares)
}

fn collect(
    root: &Path,
    shares: &Shares,
    options: LintOptions,
    jobs: usize,
    failures: &mut Vec<(Linter, anyhow::Error)>,
) -> Vec<Found> {
    let mut found = Vec::new();
    let mut prepared = BTreeMap::new();
    let mut work = Vec::new();
    for (share, (home, files)) in shares {
        let (linter, settings) = share;
        let files = files.clone();
        let online =
            *linter == Linter::Lychee && (options.online || home.config.lint.links.online());
        let mut ready = if options.fix || online {
            lint_cache::Prepared::uncached(files)
        } else {
            lint_cache::prepare(root, *linter, files, settings)
        };
        found.append(&mut ready.hits);
        let misses = std::mem::take(&mut ready.misses);
        if !misses.is_empty() {
            work.push((share, home, misses, ready.caching()));
        }
        drop(prepared.insert(share, ready));
    }
    managed::prefetch(
        work.iter()
            .flat_map(|((linter, _), _, files, _)| linter_tools(*linter, root, files)),
    );
    let engines: Vec<_> = work.iter().map(|(share, ..)| *share).collect();
    let results = run_bounded(work, jobs, |((linter, _), home, files, track)| {
        run_linter(*linter, root, &home.config, &files, options, track)
    });
    for (share, result) in engines.into_iter().zip(results) {
        let linter = share.0;
        match result {
            Ok(Ok(linted)) => {
                if let Some(ready) = prepared.remove(share) {
                    ready.finish(&linted);
                }
                found.extend(linted.found);
                failures.extend(
                    linted
                        .failed
                        .into_iter()
                        .map(|failure| (linter, anyhow::Error::new(failure))),
                );
                failures.extend(
                    linted
                        .lost
                        .into_iter()
                        .map(|failure| (linter, anyhow::Error::new(LostCheck(failure)))),
                );
            }
            Ok(Err(error)) => failures.push((linter, error)),
            Err(panic) => failures.push((
                linter,
                anyhow::anyhow!(
                    "{} panicked: {}",
                    linter.tool(),
                    panic_message(panic.as_ref())
                ),
            )),
        }
    }
    found
}

pub(crate) fn take_notes() -> impl Iterator<Item = String> {
    rust::take_notes()
        .into_iter()
        .chain(swift::take_notes())
        .chain(project_formatter::take_notes())
        .chain(infra::take_notes())
}

fn reason(output: &Output) -> String {
    let stderr = message::message(&String::from_utf8_lossy(&output.stderr));
    if !stderr.is_empty() {
        return stderr;
    }
    #[cfg(unix)]
    if let Some(signal) = std::os::unix::process::ExitStatusExt::signal(&output.status) {
        return format!("killed by signal {signal}");
    }
    output.status.code().map_or_else(
        || "exited without a status".to_owned(),
        |code| format!("exited with code {code} and printed no error"),
    )
}

fn reason_from(output: &Output, marker: &str) -> String {
    message::message_from(&String::from_utf8_lossy(&output.stderr), marker)
        .unwrap_or_else(|| reason(output))
}

fn panic_message(panic: &(dyn std::any::Any + Send)) -> &str {
    panic
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| panic.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("no message")
}

fn lint_jobs(value: Option<&str>, cores: usize) -> (usize, Option<String>) {
    let default = cores.div_euclid(4).clamp(1, 4);
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return (default, None);
    };
    match value.parse::<usize>() {
        Ok(jobs) if jobs > 0 => (jobs, None),
        _ => (
            default,
            Some(format!(
                "RASP_LINT_JOBS must be a whole number above 0, not `{value}`, so {default} lint engines run at once"
            )),
        ),
    }
}

fn run_bounded<T, R, F>(items: Vec<T>, jobs: usize, work: F) -> Vec<std::thread::Result<R>>
where
    T: Send,
    R: Send,
    F: Fn(T) -> R + Sync,
{
    let workers = jobs.clamp(1, items.len().max(1));
    let queue = std::sync::Mutex::new(items.into_iter().enumerate());
    let done = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            drop(scope.spawn(|| {
                loop {
                    let next = queue
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .next();
                    let Some((index, item)) = next else {
                        break;
                    };
                    let result =
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(item)));
                    done.lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .push((index, result));
                }
            }));
        }
    });
    let mut done = done
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    done.sort_unstable_by_key(|(index, _)| *index);
    done.into_iter().map(|(_, result)| result).collect()
}

const GIVES_UP_AFTER: usize = 8;

fn lint_or_split(
    tool: &'static str,
    rels: &[String],
    run: impl Fn(&[String]) -> Result<lint_cache::Linted> + Sync,
) -> Result<lint_cache::Linted> {
    let error = match run(rels) {
        Err(error) if ends_one_file(&error) => error,
        done => return done,
    };
    let mut linted = lint_cache::Linted::default();
    if let [rel] = rels {
        linted.failed.push(FileFailure::new(tool, rel, &error));
        return Ok(linted);
    }
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let is_any_done = AtomicBool::new(false);
    let stops = AtomicUsize::new(0);
    let alone = run_bounded(rels.iter().collect(), cores.div_ceil(2), |rel| {
        if !is_any_done.load(Ordering::Relaxed) && stops.load(Ordering::Relaxed) >= GIVES_UP_AFTER {
            return None;
        }
        let result = run(std::slice::from_ref(rel));
        match &result {
            Ok(_) => is_any_done.store(true, Ordering::Relaxed),
            Err(error) if error.is::<crate::child::Stopped>() => {
                _ = stops.fetch_add(1, Ordering::Relaxed);
            }
            Err(_) => {}
        }
        Some(result)
    });
    for (rel, result) in rels.iter().zip(alone) {
        match unpanicked(tool, result.map(Option::transpose)) {
            Ok(Some(one)) => linted.append(one),
            Ok(None) => linted.failed.push(FileFailure::new(tool, rel, &error)),
            Err(one) => linted.failed.push(FileFailure::new(tool, rel, &one)),
        }
    }
    Ok(linted)
}

fn unpanicked<T>(tool: &str, run: std::thread::Result<Result<T>>) -> Result<T> {
    run.unwrap_or_else(|_| Err(anyhow::anyhow!("{tool} panicked")))
}

fn gather(
    tool: &'static str,
    runs: impl IntoIterator<Item = (String, Result<lint_cache::Linted>)>,
) -> Result<lint_cache::Linted> {
    let mut linted = lint_cache::Linted::default();
    let mut errors = Vec::new();
    let mut is_any_done = false;
    for (path, run) in runs {
        match run {
            Ok(one) => {
                is_any_done = true;
                linted.append(one);
            }
            Err(error) if error.is::<managed::NotInstalled>() => return Err(error),
            Err(error) => errors.push((path, error)),
        }
    }
    let is_stopped = errors.iter().any(|(_, error)| hit_a_limit(error));
    if !is_any_done && !is_stopped && !errors.is_empty() {
        return Err(errors.swap_remove(0).1);
    }
    linted.failed.extend(
        errors
            .iter()
            .map(|(path, error)| FileFailure::new(tool, path, error)),
    );
    Ok(linted)
}

fn first_of(paths: &[String]) -> String {
    let first = paths.first().map_or("", String::as_str);
    match paths.len().saturating_sub(1) {
        0 => first.to_owned(),
        more => format!("{first} and {more} more"),
    }
}

fn ends_one_file(error: &anyhow::Error) -> bool {
    error.is::<Crashed>() || error.is::<crate::child::Stopped>()
}

fn lint_batches(
    tool: &'static str,
    root: &Path,
    files: &[PathBuf],
    check: impl Fn(&[String]) -> Result<Vec<Found>> + Sync,
) -> Result<lint_cache::Linted> {
    gather(
        tool,
        batches(root, files).iter().map(|rels| {
            let run = |rels: &[String]| check(rels).map(lint_cache::Linted::from);
            (first_of(rels), lint_or_split(tool, rels, run))
        }),
    )
}

fn batches(root: &Path, files: &[PathBuf]) -> Vec<Vec<String>> {
    files
        .chunks(256)
        .map(|chunk| {
            chunk
                .iter()
                .map(|file| engine::relative(root, file))
                .collect()
        })
        .collect()
}

type FixRun<'a, T> = &'a dyn Fn(&[T], &mut Fixed) -> Result<()>;

fn fix_or_split<T>(
    files: &[T],
    name: &dyn Fn(&T) -> String,
    run: FixRun<'_, T>,
    fixed: &mut Fixed,
) {
    let Err(error) = run(files, fixed) else {
        return;
    };
    match files {
        [file] if ends_one_file(&error) => fixed.fail(error.context(name(file))),
        [_, _, ..] if ends_one_file(&error) => fix_one_at_a_time(files, name, run, fixed, error),
        _ => fixed.fail(error),
    }
}

fn fix_one_at_a_time<T>(
    files: &[T],
    name: &dyn Fn(&T) -> String,
    run: FixRun<'_, T>,
    fixed: &mut Fixed,
    batch: anyhow::Error,
) {
    let mut stops = 0;
    for (index, file) in files.iter().enumerate() {
        if index == stops && stops >= GIVES_UP_AFTER {
            let rest: Vec<String> = files.iter().skip(index).map(name).collect();
            fixed.fail(batch.context(first_of(&rest)));
            return;
        }
        let Err(error) = run(std::slice::from_ref(file), fixed) else {
            continue;
        };
        if error.is::<crate::child::Stopped>() {
            stops += 1;
        }
        fixed.fail(if ends_one_file(&error) {
            error.context(name(file))
        } else {
            error
        });
    }
}

fn lint_settings(linter: Linter, config: &Config) -> String {
    match linter {
        Linter::Lychee => format!("{:?}", config.lint.links),
        Linter::ClangTidy => format!("{:?}", config.lint.cpp),
        Linter::Java => format!("{:?}", config.lint.java),
        Linter::Tflint => format!("{:?}", config.lint.terraform),
        Linter::Buf => format!("{:?}", config.lint.protobuf),
        _ => String::new(),
    }
}

fn run_linter(
    linter: Linter,
    root: &Path,
    config: &Config,
    files: &[PathBuf],
    options: LintOptions,
    track: bool,
) -> Result<lint_cache::Linted> {
    if linter == Linter::Lychee {
        return links::lint(root, files, &config.lint.links, options.online, track);
    }
    let found = match linter {
        Linter::Shellcheck => return shell::lint(root, files),
        Linter::Hadolint => return docker::lint(root, files),
        Linter::Actionlint => return actions::lint(root, files),
        Linter::Govet => return golang::lint(root, files, options.online),
        Linter::Tflint => return terraform::lint(root, files, &config.lint.terraform),
        Linter::Swiftlint => return swift::lint(root, files),
        Linter::Ktlint => return Ok(kotlin::lint(root, files)),
        Linter::Dart => return dart::lint(root, files),
        Linter::Clippy => rust::lint(root, files, options.online),
        Linter::Buf => return proto::lint(root, files, &config.lint.protobuf),
        Linter::Mago => return php::lint(root, files),
        Linter::Rubocop => return ruby::lint(root, files),
        Linter::Lychee => Ok(Vec::new()),
        Linter::ClangTidy => {
            return cfamily::lint(root, files, &config.lint.cpp, !options.fix);
        }
        Linter::Java => return java::lint(root, files, &config.lint.java),
        #[cfg(feature = "sql")]
        Linter::Sqruff => return sql::lint(root, files),
    }?;
    Ok(found.into())
}

fn linter_tools(linter: Linter, root: &Path, files: &[PathBuf]) -> Vec<&'static managed::Tool> {
    match linter {
        Linter::Shellcheck
            if !shell::SHELLCHECK.is_installed() && !shell::scripts(files).is_empty() =>
        {
            vec![&shell::SHELLCHECK]
        }
        Linter::Hadolint => vec![&docker::HADOLINT],
        Linter::Actionlint => vec![&actions::ACTIONLINT, &shell::SHELLCHECK],
        Linter::Swiftlint if !swift::in_scope(root, files).is_empty() => vec![&swift::SWIFTLINT],
        Linter::Mago => vec![&php::MAGO],
        Linter::Lychee => vec![&links::LYCHEE],
        Linter::ClangTidy => vec![&cfamily::CLANG_TIDY],
        _ => Vec::new(),
    }
}

pub(crate) const fn formatter_tool(formatter: Formatter) -> Option<&'static managed::Tool> {
    match formatter {
        Formatter::Shfmt => Some(&shell::SHFMT),
        Formatter::Mago => Some(&php::MAGO),
        _ => None,
    }
}

type Fixer<'a> = &'a dyn Fn(&Path, &[PathBuf]) -> Fixed;

struct Requirement {
    name: &'static str,
    install: &'static str,
    fallback: Option<&'static str>,
    available: fn() -> bool,
}

impl Requirement {
    fn is_met(&self) -> bool {
        self.fallback.is_some() || (self.available)()
    }
}

const JAVA: Requirement = Requirement {
    name: "Java",
    install: "install a JDK or set JAVA_HOME or RASP_JAVA",
    fallback: None,
    available: jvm::available,
};

const DART: Requirement = Requirement {
    name: "the Dart SDK",
    install: "install it or set RASP_DART",
    fallback: None,
    available: dart::available,
};

const RUBOCOP: Requirement = Requirement {
    name: "RuboCop",
    install: "run `gem install rubocop`",
    fallback: None,
    available: ruby::available,
};

const GO: Requirement = Requirement {
    name: "Go",
    install: "install Go or set RASP_GO",
    fallback: Some("were only checked for what vet finds without types"),
    available: golang::available,
};

const CARGO: Requirement = Requirement {
    name: "cargo",
    install: "install Rust with rustup or set RASP_CARGO",
    fallback: None,
    available: rust::available,
};

fn requirement(
    linter: Linter,
    root: &Path,
    config: &Config,
) -> Option<(&'static Requirement, &'static str)> {
    match linter {
        Linter::Java if java::needs_java(root, &config.lint.java) => Some((&JAVA, "Java")),
        Linter::Dart => Some((&DART, "Dart")),
        Linter::Rubocop => Some((&RUBOCOP, "Ruby")),
        Linter::Govet => Some((&GO, "Go")),
        Linter::Clippy => Some((&CARGO, "Rust")),
        _ => None,
    }
}

fn unread_setups(root: &Path, tree: &Tree, files: &[PathBuf]) -> Result<Vec<String>> {
    let mut parts: BTreeMap<String, (Arc<Home>, Vec<PathBuf>)> = BTreeMap::new();
    for Group { home, files } in tree.partition(files.to_vec())? {
        let settings = lint_settings(Linter::Java, &home.config);
        let (_, all) = parts.entry(settings).or_insert_with(|| (home, Vec::new()));
        all.extend(files);
    }
    let mut warnings: Vec<String> = Vec::new();
    for (home, files) in parts.into_values() {
        for warning in other_setups::unread_by_lint(root, &files, &home.config.lint.java) {
            if !warnings.contains(&warning) {
                warnings.push(warning);
            }
        }
    }
    Ok(warnings)
}

fn missing_runtimes(root: &Path, shares: &Shares) -> Vec<String> {
    let mut skipped: BTreeMap<&'static str, (&'static Requirement, BTreeSet<&'static str>)> =
        BTreeMap::new();
    for ((engine, _), (home, _)) in shares {
        if let Some((needed, language)) = requirement(*engine, root, &home.config)
            && !(needed.available)()
        {
            skipped
                .entry(needed.name)
                .or_insert_with(|| (needed, BTreeSet::new()))
                .1
                .extend([language]);
        }
    }
    skipped
        .into_iter()
        .map(|(name, (needed, languages))| {
            let languages: Vec<&str> = languages.into_iter().collect();
            format!(
                "{name} is not installed, so {} files {}; {}",
                languages.join(" and "),
                needed.fallback.unwrap_or("were not linted"),
                needed.install
            )
        })
        .collect()
}

fn digests(files: &[PathBuf]) -> HashMap<PathBuf, u128> {
    files
        .par_iter()
        .filter(|file| linter(file).is_some())
        .filter_map(|file| {
            let bytes = std::fs::read(file).ok()?;
            Some((file.clone(), XxHash3_128::oneshot(&bytes)))
        })
        .collect()
}

const WRITTEN_FIXES: &str = "lint fixes";

fn written_fixes(file: &Path) -> Option<usize> {
    rasp_crash::kept(WRITTEN_FIXES, file)?.parse().ok()
}

fn write_fixes(
    root: &Path,
    found: &mut [Found],
    before: &HashMap<PathBuf, u128>,
    outcome: &mut Outcome,
    unfixed: &mut Vec<EngineFailure>,
) {
    let mut edits: BTreeMap<String, Vec<Fix>> = BTreeMap::new();
    for item in found {
        edits
            .entry(item.path.clone())
            .or_default()
            .append(&mut item.fixes);
    }
    let writers = crate::write::writers();
    let mut unsaved = Vec::new();
    let mut counts: HashMap<PathBuf, usize> = HashMap::new();
    for (path, fixes) in edits.into_iter().filter(|(_, f)| !f.is_empty()) {
        let absolute = root.join(&path);
        let text = match std::fs::read_to_string(&absolute) {
            Err(error) => {
                if error.kind() != std::io::ErrorKind::InvalidData {
                    unsaved.push((absolute, error));
                }
                continue;
            }
            Ok(text) => text,
        };
        let now = XxHash3_128::oneshot(text.as_bytes());
        if before.get(&absolute).is_some_and(|digest| *digest != now) {
            unsaved.push((absolute, crate::write::changed()));
            continue;
        }
        let count = fixes.len();
        if let Some(updated) = engine::apply_fixes(&text, fixes)
            && updated != text
        {
            let fixes = written_fixes(&absolute).unwrap_or(0) + count;
            let saved = absolute.clone();
            writers.update_and(&absolute, text, updated, move || {
                rasp_crash::keep(WRITTEN_FIXES, &saved, fixes.to_string());
            });
            _ = counts.insert(absolute, count);
        }
    }
    let failed = writers.finish().into_iter();
    unsaved.extend(failed.map(|failed| (failed.path, failed.error)));
    for (path, error) in unsaved {
        _ = counts.remove(&path);
        let unsaved = engine::Unsaved::new(&path, error);
        unfixed.extend(linter(&path).map(|tool| (tool, unsaved.into())));
    }
    outcome.files_fixed += counts
        .keys()
        .filter(|path| written_fixes(path).is_none())
        .count();
    outcome.fixes_applied += counts.values().sum::<usize>();
}

fn run_fixers(
    root: &Path,
    files: &[PathBuf],
    online: bool,
    unfixed: &mut Vec<EngineFailure>,
) -> (usize, Vec<String>) {
    let sources = |fixer: Linter| -> Vec<PathBuf> {
        files
            .iter()
            .filter(|file| linter(file) == Some(fixer))
            .cloned()
            .collect()
    };
    let fixers: &[(Linter, Fixer<'_>)] = &[
        #[cfg(feature = "sql")]
        (Linter::Sqruff, &sql::fix),
        (Linter::Clippy, &|root, files| {
            rust::fix(root, files, online)
        }),
        (Linter::Swiftlint, &swift::fix),
        (Linter::Ktlint, &kotlin::fix),
        (Linter::Dart, &|root, files| {
            let is_code = |file: &&PathBuf| file.extension().is_some_and(|ext| ext == "dart");
            let code: Vec<PathBuf> = files.iter().filter(is_code).cloned().collect();
            dart_fix::fix(root, &code)
        }),
        (Linter::Mago, &php::fix),
        (Linter::Rubocop, &ruby::fix),
    ];
    let mut fixed = 0;
    let mut notes = Vec::new();
    for &(fixer, run) in fixers {
        let sources = sources(fixer);
        if sources.is_empty() {
            continue;
        }
        let section = format!("fixes of {fixer:?}");
        let (files, said) = crate::crash::done(&section).unwrap_or_else(|| {
            let result = run(root, &sources);
            let before = sources.iter().filter(|file| saved_before(file)).count();
            let fixed = (result.files + before, result.notes);
            if result.failures.is_empty() {
                crate::crash::finish(&section, &fixed);
            }
            unfixed.extend(result.failures.into_iter().map(|error| (fixer, error)));
            fixed
        });
        fixed += files;
        notes.extend::<Vec<String>>(said);
    }
    (fixed, notes)
}

fn with_readable_names(root: &Path, mut files: Vec<PathBuf>) -> Vec<PathBuf> {
    files.retain(|file| {
        file.to_str().is_some()
            || match linter(file) {
                None => true,
                #[cfg(feature = "sql")]
                Some(Linter::Sqruff) => true,
                Some(linter) => readable(root, file, linter.tool()),
            }
    });
    files
}

pub(crate) fn readable(root: &Path, file: &Path, tool: impl std::fmt::Display) -> bool {
    let readable = file.strip_prefix(root).unwrap_or(file).to_str().is_some();
    if !readable {
        let reason = format!("{tool} cannot be given a path that is not valid UTF-8");
        crate::skipped::report(file, &reason);
    }
    readable
}

struct Levels<'a> {
    root: &'a Path,
    tree: &'a Tree,
    plans: HashMap<PathBuf, Arc<Plan>>,
}

impl Levels<'_> {
    fn home(&self, path: &str) -> Result<(PathBuf, Arc<Home>)> {
        let path = self.root.join(path);
        let home = self.tree.home(path.parent().unwrap_or(self.root))?;
        Ok((path, home))
    }

    fn settle(&mut self, rule: String, path: &str, own: Severity) -> Result<(String, Severity)> {
        let (path, home) = self.home(path)?;
        let rule = reported_rule(&home.config, rule);
        if !configured(&home.config, &rule) {
            return Ok((rule, own));
        }
        let severity = self.level(&rule, &path, &home)?;
        Ok((rule, severity))
    }

    fn level(&mut self, rule: &str, path: &Path, home: &Home) -> Result<Severity> {
        let plan = if let Some(plan) = self.plans.get(home.key()) {
            Arc::clone(plan)
        } else {
            let plan = Arc::new(Plan::new(&home.config, &[])?);
            let key = home.key().to_path_buf();
            drop(self.plans.insert(key, Arc::clone(&plan)));
            plan
        };
        Ok(plan.engine_level(rule, &home.rel(path)))
    }
}

pub(crate) fn lint(
    root: &Path,
    tree: &Tree,
    files: &[PathBuf],
    options: LintOptions,
) -> Result<(Outcome, Vec<EngineFailure>, Vec<String>)> {
    let fix = options.fix;
    let started = Instant::now();
    let files = &with_readable_names(root, in_scope(root, files.to_vec(), false, None)?);
    let shares = shares(root, tree, files)?;
    let mut levels = Levels {
        root,
        tree,
        plans: HashMap::new(),
    };
    let mut outcome = Outcome::default();
    let mut unfixed = Vec::new();
    let mut warnings = Vec::new();
    if fix {
        (outcome.files_fixed, warnings) = run_fixers(root, files, options.online, &mut unfixed);
        for count in files.iter().filter_map(|file| written_fixes(file)) {
            outcome.files_fixed += 1;
            outcome.fixes_applied += count;
        }
    }
    let (jobs, jobs_warning) = lint_jobs(
        std::env::var("RASP_LINT_JOBS").ok().as_deref(),
        std::thread::available_parallelism().map_or(1, std::num::NonZero::get),
    );
    let mut failures = Vec::new();
    let before = if fix { digests(files) } else { HashMap::new() };
    let mut found = collect(root, &shares, options, jobs, &mut failures);
    if fix {
        write_fixes(root, &mut found, &before, &mut outcome, &mut unfixed);
        if outcome.files_fixed > 0 {
            failures.clear();
            found = collect(root, &shares, options, jobs, &mut failures);
        }
    }
    let broken: Vec<Linter> = failures.iter().map(|(linter, _)| *linter).collect();
    for (linter, error) in unfixed {
        if error.is::<engine::Unsaved>() || is_refused_fix(&error) {
            failures.push((linter, error));
            continue;
        }
        if broken.contains(&linter) && !hit_a_limit(&error) {
            continue;
        }
        let error = if error.is::<managed::NotInstalled>() {
            error
        } else {
            anyhow::Error::new(FixFailure {
                tool: linter.tool(),
                reason: format!("{error:#}"),
                stopped: hit_a_limit(&error),
            })
        };
        failures.push((linter, error));
    }
    let unchecked = unchecked::take(&mut found, |tool, path| {
        levels
            .home(path)
            .and_then(|(path, home)| levels.level(tool, &path, &home))
            .map_or(true, |level| level != Severity::Off)
    });
    let mut texts: BTreeMap<String, (String, LineIndex, BTreeMap<usize, String>)> = BTreeMap::new();
    for mut item in found {
        let (rule, severity) = levels.settle(item.rule, &item.path, item.severity)?;
        item.rule = rule;
        if severity == Severity::Off {
            continue;
        }
        let (text, index, lines) = texts.entry(item.path.clone()).or_insert_with(|| {
            let text = std::fs::read_to_string(root.join(&item.path)).unwrap_or_default();
            let index = LineIndex::new(&text);
            (text, index, BTreeMap::new())
        });
        let source = lines
            .entry(item.line)
            .or_insert_with(|| crate::rules::shown_line(index.line_text(text, item.line)));
        outcome.diagnostics.push(Diagnostic {
            source: Some(source.clone()),
            rule: item.rule,
            severity,
            path: item.path,
            line: item.line,
            column: item.column,
            end_line: item.end_line,
            end_column: item.end_column,
            message: item.message,
            fixable: !item.fixes.is_empty(),
        });
    }
    outcome.diagnostics.sort();
    outcome.files_checked = shares
        .iter()
        .filter(|((engine, _), (home, _))| {
            requirement(*engine, root, &home.config).is_none_or(|(needed, _)| needed.is_met())
        })
        .flat_map(|((engine, _), (_, files))| files.iter().map(|file| (*engine, file)))
        .filter(|(engine, file)| crate::crash::was_read(engine.tool(), file))
        .count();
    outcome.duration = started.elapsed();
    outcome.failed = failures
        .iter()
        .map(|(linter, error)| ToolFailure::new(linter.tool(), error))
        .collect();
    warnings.extend(missing_runtimes(root, &shares));
    warnings.extend(unchecked);
    warnings.extend(cfamily::missing_headers(
        root,
        |path| levels.home(path).ok().map(|(_, home)| home),
        &outcome.diagnostics,
    ));
    warnings.extend(unread_setups(root, tree, files)?);
    warnings.extend(java_rules::take_notes());
    warnings.extend(jobs_warning);
    warnings.extend(infra::take_notes());
    Ok((outcome, failures, warnings))
}

#[derive(Debug, Clone, Copy)]
struct Ecosystem {
    name: &'static str,
    tools: &'static [&'static managed::Tool],
}

const ECOSYSTEMS: &[Ecosystem] = &[
    Ecosystem {
        name: "shell",
        tools: &[&shell::SHFMT, &shell::SHELLCHECK],
    },
    Ecosystem {
        name: "dockerfile",
        tools: &[&docker::HADOLINT],
    },
    Ecosystem {
        name: "swift",
        tools: &[&swift::SWIFTLINT],
    },
    Ecosystem {
        name: "c-family",
        tools: &[&cfamily::CLANG_TIDY],
    },
    Ecosystem {
        name: "php",
        tools: &[&php::MAGO],
    },
    Ecosystem {
        name: "markdown",
        tools: &[&links::LYCHEE],
    },
    Ecosystem {
        name: "github-actions",
        tools: &[&actions::ACTIONLINT, &shell::SHELLCHECK],
    },
];

fn ecosystem(path: &Path) -> Option<&'static str> {
    linter(path).map(|linter| match linter {
        Linter::Shellcheck => "shell",
        Linter::Hadolint => "dockerfile",
        Linter::Actionlint => "github-actions",
        Linter::Govet => "go",
        Linter::Swiftlint => "swift",
        Linter::Ktlint => "kotlin",
        Linter::Dart => "dart",
        Linter::Clippy => "rust",
        Linter::Buf => "protobuf",
        Linter::Mago => "php",
        Linter::Rubocop => "ruby",
        Linter::Lychee => "markdown",
        Linter::ClangTidy => "c-family",
        Linter::Java => "java",
        Linter::Tflint => "terraform",
        #[cfg(feature = "sql")]
        Linter::Sqruff => "sql",
    })
}

const TOOLCHAINS: &[(&str, &str)] = &[
    (
        "go",
        "gofmt built into rasp, go vet and go mod tidy from your Go toolchain",
    ),
    ("swift", "swift-format from your Swift toolchain"),
    ("kotlin", "the ktlint rules, compiled into rasp"),
    ("dart", "dart format and dart analyze from your Dart SDK"),
    ("rust", "rustfmt and cargo clippy from your Rust toolchain"),
    ("ruby", "your RuboCop"),
    (
        "java",
        "rules compiled into rasp, and your Java only for a Checkstyle or PMD file of the project",
    ),
    ("sql", "sqruff, compiled into rasp"),
    (
        "terraform",
        "a Terraform formatter and linter, compiled into rasp",
    ),
    (
        "protobuf",
        "a Protocol Buffers formatter and linter, compiled into rasp",
    ),
];

pub(crate) fn walk(roots: &[PathBuf]) -> impl Iterator<Item = PathBuf> {
    paths(roots, |builder| {
        _ = builder
            .hidden(false)
            .filter_entry(|entry| entry.file_name() != ".git");
    })
}

pub(crate) fn walk_sources(roots: &[PathBuf]) -> impl Iterator<Item = PathBuf> {
    paths(roots, |builder| {
        _ = builder.hidden(false).filter_entry(|entry| {
            let hidden = entry.file_name().as_encoded_bytes().starts_with(b".");
            entry.depth() == 0
                || !hidden
                || !entry.file_type().is_some_and(|kind| kind.is_dir())
                || !engine::is_excluded_dir(entry.path(), entry.path())
        });
    })
}

pub(crate) fn walk_lintable(roots: &[PathBuf], vendored: bool) -> impl Iterator<Item = PathBuf> {
    let workflows = paths(roots, |builder| {
        _ = builder
            .hidden(false)
            .git_ignore(false)
            .max_depth(Some(3))
            .filter_entry(|entry| match entry.depth() {
                1 => entry.file_name() == ".github",
                2 => entry.file_name() == "workflows",
                _ => true,
            });
    })
    .filter(|path| actions::is_workflow(path));
    paths(roots, move |builder| {
        _ = builder.hidden(false).filter_entry(move |entry| {
            entry.file_name() != ".git"
                && (vendored
                    || entry.depth() == 0
                    || !entry.file_type().is_some_and(|kind| kind.is_dir())
                    || !engine::is_vendored(entry.path()))
        });
    })
    .chain(workflows)
}

pub(crate) fn paths(
    roots: &[PathBuf],
    configure: impl FnOnce(&mut ignore::WalkBuilder),
) -> impl Iterator<Item = PathBuf> {
    let (files, dirs): (Vec<PathBuf>, Vec<PathBuf>) =
        roots.iter().cloned().partition(|root| root.is_file());
    let walked = dirs.split_first().map(|(first, rest)| {
        let mut builder = ignore::WalkBuilder::new(first);
        for dir in rest {
            _ = builder.add(dir);
        }
        configure(&mut builder);
        builder.build()
    });
    files.into_iter().chain(
        walked
            .into_iter()
            .flatten()
            .filter_map(|entry| {
                entry
                    .map_err(|error| crate::skipped::walk_error(&error))
                    .ok()
            })
            .map(ignore::DirEntry::into_path),
    )
}

pub(crate) fn detect(root: &Path) -> Vec<&'static str> {
    let mut found = Vec::new();
    for path in walk(&[root.to_path_buf()]) {
        if let Some(name) = ecosystem(&path)
            && !found.contains(&name)
        {
            found.push(name);
        }
    }
    found
}

fn suggest_audit(root: &Path, out: &mut impl std::io::Write) -> Result<()> {
    if let Ok(web) = crate::config::load(root, None).map(|loaded| loaded.config.audit.web)
        && web.dir.is_none()
        && web.urls.is_empty()
        && web.urls_from.is_empty()
        && let Some(text) = crate::audit::suggest::suggestion(root)
    {
        write!(out, "{text}")?;
    }
    Ok(())
}

pub(crate) fn init(root: &Path) -> Result<ExitCode> {
    let found = detect(root);
    let mut out = std::io::stdout().lock();
    if found.is_empty() {
        writeln!(
            out,
            "no ecosystem here needs an external tool; run `rasp init --agents` to wire coding agents or `rasp init --ci github` to add a CI workflow"
        )?;
        crate::first_look::print(root, false, &mut out)?;
        suggest_audit(root, &mut out)?;
        crate::footer::say("Looked for ecosystems");
        return Ok(ExitCode::SUCCESS);
    }
    crate::footer::say(format!(
        "Set up {}",
        crate::style::plural(found.len(), "ecosystem")
    ));
    for (name, uses) in TOOLCHAINS.iter().filter(|(name, _)| found.contains(name)) {
        writeln!(out, "{name}: uses {uses}")?;
    }
    let tools = ECOSYSTEMS.iter().filter(|eco| found.contains(&eco.name));
    managed::prefetch(tools.clone().flat_map(|eco| eco.tools.iter().copied()));
    let mut missing = BTreeSet::new();
    for eco in tools {
        for tool in eco.tools.iter().filter(|tool| tool.native()) {
            match tool.binary() {
                Ok(path) => writeln!(
                    out,
                    "{}: {} {} at {}",
                    eco.name,
                    tool.name,
                    tool.version,
                    path.display()
                )?,
                Err(error) => {
                    _ = missing.insert(tool.env);
                    writeln!(out, "{}: {}", eco.name, tool.why_missing(&error))?;
                }
            }
        }
    }
    if let Some(variable) = missing.first() {
        let count = crate::style::plural(missing.len(), "tool");
        let verb = if missing.len() == 1 { "is" } else { "are" };
        writeln!(
            out,
            "{count} {verb} missing, so rasp cannot check every file here; run `rasp init` again when the reasons above are solved, or set a variable such as {variable} to your own copy"
        )?;
    }
    crate::first_look::print(root, true, &mut out)?;
    suggest_audit(root, &mut out)?;
    Ok(ExitCode::from(if missing.is_empty() { 0 } else { 2 }))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn stopped() -> anyhow::Error {
        crate::child::Stopped::nested_too_deeply("tool")
    }

    fn names(count: usize) -> Vec<String> {
        (0..count).map(|index| format!("{index:03}")).collect()
    }

    fn most_runs_of_a_tool_that_always_stops() -> usize {
        let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
        1 + super::GIVES_UP_AFTER + cores.div_ceil(2)
    }

    #[test]
    fn a_tool_that_stops_on_every_file_is_not_run_for_each_of_them() {
        let runs = AtomicUsize::new(0);
        let linted = super::lint_or_split("tool", &names(100), |_| {
            _ = runs.fetch_add(1, Ordering::Relaxed);
            Err(stopped())
        })
        .unwrap();
        assert!(runs.load(Ordering::Relaxed) <= most_runs_of_a_tool_that_always_stops());
        let named: Vec<&str> = linted
            .failed
            .iter()
            .map(|file| file.path.as_str())
            .collect();
        assert_eq!(named, names(100));
        assert!(linted.failed.iter().all(|file| file.stopped));
    }

    #[test]
    fn every_file_is_tried_when_the_tool_works_on_one() {
        let runs = AtomicUsize::new(0);
        let linted = super::lint_or_split("tool", &names(40), |rels| {
            _ = runs.fetch_add(1, Ordering::Relaxed);
            match rels {
                [rel] if rel == "000" => Ok(super::lint_cache::Linted::default()),
                _ => Err(stopped()),
            }
        })
        .unwrap();
        assert_eq!(runs.load(Ordering::Relaxed), 41);
        assert_eq!(linted.failed.len(), 39);
    }

    #[test]
    fn a_fixer_that_stops_on_every_file_is_not_run_for_each_of_them() {
        let runs = AtomicUsize::new(0);
        let mut fixed = super::Fixed::default();
        let run = |_: &[String], _: &mut super::Fixed| {
            _ = runs.fetch_add(1, Ordering::Relaxed);
            Err(stopped())
        };
        super::fix_or_split(&names(100), &|name| name.clone(), &run, &mut fixed);
        assert_eq!(runs.load(Ordering::Relaxed), 1 + super::GIVES_UP_AFTER);
        assert_eq!(fixed.failures.len(), super::GIVES_UP_AFTER + 1);
        let last = fixed.failures.last().unwrap();
        assert!(super::hit_a_limit(last), "{last:#}");
        assert!(
            format!("{last:#}").starts_with("008 and 91 more: "),
            "{last:#}"
        );
    }

    #[test]
    fn no_batch_is_run_after_a_tool_could_not_be_installed() {
        let ran = AtomicUsize::new(0);
        let runs = names(3).into_iter().map(|name| {
            _ = ran.fetch_add(1, Ordering::Relaxed);
            let missing = super::managed::NotInstalled {
                tool: "mago",
                version: "1",
            };
            (name, Err(anyhow::anyhow!("no network").context(missing)))
        });
        assert!(super::gather("mago", runs).is_err());
        assert_eq!(ran.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn a_tool_missing_for_one_batch_fails_the_run() {
        let missing = super::managed::NotInstalled {
            tool: "mago",
            version: "1",
        };
        let runs = [
            ("a".to_owned(), Ok(super::lint_cache::Linted::default())),
            (
                "b".to_owned(),
                Err(anyhow::anyhow!("no network").context(missing)),
            ),
        ];
        let error = super::gather("mago", runs).map(|_| ()).unwrap_err();
        assert!(error.is::<super::managed::NotInstalled>(), "{error:#}");
    }

    #[test]
    fn bounded_runs_keep_order_cap_concurrency_and_keep_going_after_a_panic() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let active = AtomicUsize::new(0);
        let peak = AtomicUsize::new(0);
        let finished = AtomicUsize::new(0);
        let results = super::run_bounded((0..6).collect(), 2, |n: u32| {
            let now = active.fetch_add(1, Ordering::SeqCst) + 1;
            _ = peak.fetch_max(now, Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(30));
            _ = active.fetch_sub(1, Ordering::SeqCst);
            _ = finished.fetch_add(1, Ordering::SeqCst);
            assert_ne!(n, 2, "engine two panics");
            if n == 4 { Err(n) } else { Ok(n) }
        });
        assert_eq!(finished.load(Ordering::SeqCst), 6, "every engine ran");
        assert_eq!(
            peak.load(Ordering::SeqCst),
            2,
            "never more than two at once"
        );
        let outcomes: Vec<Option<Result<u32, u32>>> =
            results.iter().map(|r| r.as_ref().ok().copied()).collect();
        assert_eq!(
            outcomes,
            [
                Some(Ok(0)),
                Some(Ok(1)),
                None,
                Some(Ok(3)),
                Some(Err(4)),
                Some(Ok(5))
            ],
            "results in input order, the panic in its own slot"
        );
        let panic = results.into_iter().nth(2).unwrap().unwrap_err();
        assert_eq!(
            super::panic_message(panic.as_ref()),
            "assertion `left != right` failed: engine two panics\n  left: 2\n right: 2"
        );
    }

    #[test]
    fn lint_jobs_default_override_and_warn_on_bad_values() {
        assert_eq!(super::lint_jobs(None, 8), (2, None));
        assert_eq!(super::lint_jobs(Some(""), 2), (1, None));
        assert_eq!(super::lint_jobs(Some("32"), 64), (32, None));
        assert_eq!(super::lint_jobs(None, 64), (4, None));
        for bad in ["0", "abc", "-1"] {
            let (jobs, warning) = super::lint_jobs(Some(bad), 8);
            assert_eq!(jobs, 2, "{bad}");
            assert_eq!(
                warning.as_deref(),
                Some(
                    format!(
                        "RASP_LINT_JOBS must be a whole number above 0, not `{bad}`, so 2 lint engines run at once"
                    )
                    .as_str()
                ),
                "{bad}"
            );
        }
    }

    use super::detect;

    #[test]
    fn detects_every_ecosystem() {
        let dir = tempfile::tempdir().unwrap();
        let files = [
            ("deploy.sh", "shell"),
            ("Dockerfile", "dockerfile"),
            (".github/workflows/ci.yml", "github-actions"),
            ("main.go", "go"),
            ("App.swift", "swift"),
            ("App.kt", "kotlin"),
            ("lib/main.dart", "dart"),
            ("src/lib.rs", "rust"),
            ("api.proto", "protobuf"),
            ("index.php", "php"),
            ("Gemfile", "ruby"),
            ("README.md", "markdown"),
            ("main.tf", "terraform"),
            ("src/vec.cpp", "c-family"),
            ("App.java", "java"),
        ];
        for (rel, _) in files {
            let path = dir.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        let found = detect(dir.path());
        for (rel, ecosystem) in files {
            assert!(
                found.contains(&ecosystem),
                "{rel} is {ecosystem}: {found:?}"
            );
        }
    }
}
