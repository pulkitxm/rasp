mod actions;
pub(crate) mod batches;
mod build_blocks;
mod build_options;
mod build_scripts;
mod by_name;
pub(crate) mod cache_home;
pub(crate) mod cfamily;
mod checkstyle_compat;
mod checkstyle_config;
mod checkstyle_report;
pub(crate) mod dart;
mod dart_fix;
mod dart_packages;
mod dart_runs;
pub(crate) mod docker;
pub(crate) mod golang;
mod infra;
mod install;
pub(crate) mod java;
mod java_inputs;
mod java_rules;
pub(crate) mod jvm;
pub(crate) mod kept;
pub(crate) mod kotlin;
mod ktlint_options;
mod links;
mod lint_cache;
pub(crate) mod managed;
pub(crate) mod markdown;
mod message;
pub(crate) mod missing;
mod needed;
pub(crate) mod other_setups;
pub(crate) mod php;
#[cfg(feature = "php")]
pub(crate) mod php_format;
#[cfg(feature = "php")]
mod php_meaning;
mod plugin_pom;
mod pmd_config;
mod pmd_level;
pub(crate) mod project_formatter;
pub(crate) mod proto;
mod proto_base;
pub(crate) mod proto_breaking;
mod proto_names;
mod proto_roots;
#[cfg(feature = "python")]
mod python_steps;
#[cfg(not(feature = "python"))]
#[path = "python_steps_lean.rs"]
mod python_steps;
pub(crate) mod rubocop;
pub(crate) mod ruby;
mod ruby_follow;
mod ruby_loads;
pub(crate) mod rust;
mod rust_modules;
mod rust_scope;
pub(crate) mod rustfmt;
mod setting;
mod settings_keys;
pub(crate) mod shell;
mod shell_links;
mod shell_places;
mod shell_scripts;
mod shell_sources;
#[cfg_attr(not(target_os = "linux"), path = "shell_unstaged.rs")]
mod shell_stage;
mod spotless;
mod spotless_ktlint;
#[cfg(feature = "sql")]
mod sql;
#[cfg(feature = "sql")]
pub(crate) use sql::{HELPER as SQL_HELPER, end_helpers as end_sql_helpers, serve as serve_sql};
mod sql_config;
pub(crate) mod swift;
pub(crate) mod swift_format;
mod swift_settings;
pub(crate) mod terraform;
mod threads;
mod tidy_commands;
mod tidy_sources;
pub(crate) use threads::largest_first;
pub(crate) mod tool_key;
mod unchecked;
mod yaml;

pub(crate) use self::actions::ActionsLint;
pub(crate) use self::cfamily::CppLint;
pub(crate) use self::dart::is_left_out;
pub(crate) use self::golang::GoFormat;
use self::infra::note;
pub(crate) use self::java::{JavaFormat, JavaLint};
pub(crate) use self::links::LinksLint;
pub(crate) use self::proto::ProtobufLint;
pub(crate) use self::proto_base::names_a_folder;
pub(crate) use self::ruby_follow::RubySettings;
pub(crate) use self::shell::ShellFormat;
pub(crate) use self::sql_config::{
    SqlConfig, configure_sql, forget_sql_folders, may_choose_sql_dialect, say_sql_dialects,
    signs_of_sql_dialects,
};
pub(crate) use self::swift_settings::SwiftFormat;
pub(crate) use self::terraform::TerraformLint;
pub(crate) use self::yaml::{IDS as YAML_RULES, YamlLint};

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::OsStr;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Output};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use anyhow::{Result, bail};
use rayon::prelude::*;
use rustc_hash::FxHashSet;
use twox_hash::XxHash3_128;

use self::batches::{Formatted, Results};
use crate::config::{Config, FmtConfig, Group, Home, Tree};
use crate::diagnostic::{Diagnostic, Fix, LineIndex, Severity};
use crate::engine::{self, Outcome, Plan, ToolFailure};
use crate::fmt::stable::{Passes, Settled};
use crate::lang::Lang;
use crate::lsp::details::Detail;
use crate::script::ScriptKind;
use crate::skipped::Skipped;
use crate::text::Text;
pub(crate) use settings_keys::SettingsKeys;

pub(crate) fn stops_the_build(rule: &str) -> bool {
    rule == golang::COMPILE || rust::stops_the_build(rule)
}

pub(crate) fn waits_for_the_build(reason: &str) -> bool {
    golang::waits_for_the_build(reason) || rust::waits_for_the_build(reason)
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Formatter {
    Shfmt,
    Gofmt,
    SwiftFormat,
    Ktlint,
    Dart,
    Terraform,
    Rustfmt,
    ClangFormat,
    #[serde(rename = "google-java-format")]
    Java,
    Buf,
    #[cfg(feature = "php")]
    Mago,
    Rubocop,
    #[cfg(feature = "sql")]
    Sqruff,
}

impl Formatter {
    pub(crate) const fn is_built_in(self) -> bool {
        match self {
            Self::Gofmt | Self::Java | Self::Ktlint | Self::Dart => true,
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
            #[cfg(feature = "php")]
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
    Scripts,
    Hadolint,
    Actionlint,
    Govet,
    Swiftlint,
    SwiftFormat,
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
    Yaml,
    Markdown,
    #[cfg(feature = "sql")]
    Sqruff,
}

impl Formatter {
    pub(crate) fn settles(self) -> bool {
        self == Self::Shfmt
    }

    #[cfg(feature = "sql")]
    pub(crate) fn is_sqruff(self) -> bool {
        self == Self::Sqruff
    }

    #[cfg(not(feature = "sql"))]
    pub(crate) const fn is_sqruff(self) -> bool {
        false
    }
}

impl Linter {
    #[cfg(feature = "sql")]
    pub(crate) fn is_sqruff(self) -> bool {
        self == Self::Sqruff
    }

    #[cfg(not(feature = "sql"))]
    pub(crate) const fn is_sqruff(self) -> bool {
        false
    }

    const ALL: &[Self] = &[
        Self::Shellcheck,
        Self::Scripts,
        Self::Hadolint,
        Self::Actionlint,
        Self::Govet,
        Self::Swiftlint,
        Self::SwiftFormat,
        Self::Ktlint,
        Self::Dart,
        Self::Clippy,
        Self::Buf,
        Self::Mago,
        Self::Rubocop,
        Self::Lychee,
        Self::ClangTidy,
        Self::Java,
        Self::Tflint,
        Self::Yaml,
        Self::Markdown,
        #[cfg(feature = "sql")]
        Self::Sqruff,
    ];

    const fn runs_in_process(self) -> bool {
        match self {
            Self::Ktlint | Self::Yaml | Self::Markdown => true,
            #[cfg(feature = "sql")]
            Self::Sqruff => true,
            _ => false,
        }
    }

    pub(crate) const fn tool(self) -> &'static str {
        match self {
            Self::Shellcheck | Self::Scripts => "shellcheck",
            Self::Hadolint => "hadolint",
            Self::Actionlint => "actionlint",
            Self::Govet => "go vet",
            Self::Swiftlint => "swiftlint",
            Self::SwiftFormat => swift_format::FAMILY,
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
            Self::Yaml => "yaml",
            Self::Markdown => "markdown",
            #[cfg(feature = "sql")]
            Self::Sqruff => "sqruff",
        }
    }

    const fn families(self, config: &Config) -> &'static [&'static str] {
        match self {
            Self::Shellcheck | Self::Scripts => &["shellcheck"],
            Self::Hadolint => &["hadolint"],
            Self::Actionlint => &["actionlint"],
            Self::Govet => &["govet", "gomod"],
            Self::Swiftlint => &["swiftlint"],
            Self::SwiftFormat => &[swift_format::FAMILY],
            Self::Ktlint => &["ktlint"],
            Self::Dart => &["dart"],
            Self::Clippy => &["clippy", "rustc", "cargo"],
            Self::Buf => &["buf"],
            Self::Mago => &["mago"],
            Self::Rubocop => &["rubocop"],
            Self::Lychee => &["links"],
            Self::ClangTidy => &["clang-tidy"],
            Self::Java => config.lint.java.families(),
            Self::Tflint => &["tflint", "terraform"],
            Self::Yaml => &["yaml"],
            Self::Markdown => &["markdown"],
            #[cfg(feature = "sql")]
            Self::Sqruff => &["sqruff"],
        }
    }

    fn main_family(self, config: &Config) -> &'static str {
        self.families(config).first().copied().unwrap_or_default()
    }

    pub(crate) fn runner(self) -> &'static str {
        match self {
            Self::Dart if !dart::available() => "rasp",
            _ => self.tool(),
        }
    }
}

pub(crate) type EngineFailure = (Linter, anyhow::Error);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FileFailure {
    pub(crate) tool: &'static str,
    pub(crate) path: String,
    pub(crate) reason: String,
}

#[derive(Debug, Clone)]
pub(crate) struct Behind {
    failure: FileFailure,
    rules: Vec<(String, String)>,
}

impl FileFailure {
    pub(crate) fn left_out(engine: &'static str, file: &Path, path: &str) -> Option<Self> {
        let reason = rasp_crash::left_out(engine, file)?;
        rasp_crash::tell(engine, file);
        Some(Self {
            tool: engine,
            path: path.to_owned(),
            reason,
        })
    }

    pub(crate) fn new(tool: &'static str, path: &str, error: &anyhow::Error) -> Self {
        Self {
            tool,
            path: if path.is_empty() { "the project" } else { path }.to_owned(),
            reason: error
                .downcast_ref::<crate::child::Stopped>()
                .map_or_else(|| format!("{error:#}"), ToString::to_string),
        }
    }
}

impl std::fmt::Display for FileFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} could not lint {}: {}",
            self.tool,
            crate::style::visible(&self.path),
            self.reason
        )
    }
}

impl std::error::Error for FileFailure {}

const UNINSTALLED: &str = "dart/include_file_not_found";

#[derive(Debug)]
pub(crate) struct Unusable {
    pub(crate) tool: &'static str,
    pub(crate) path: String,
    pub(crate) reason: String,
    pub(crate) fatal: bool,
}

impl std::fmt::Display for Unusable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} could not use {}: {}",
            self.tool, self.path, self.reason
        )
    }
}

impl std::error::Error for Unusable {}

#[derive(Debug)]
pub(crate) struct FixFailure {
    tool: &'static str,
    reason: String,
}

impl FixFailure {
    pub(crate) const fn new(tool: &'static str, reason: String) -> Self {
        Self { tool, reason }
    }
}

#[derive(Debug)]
pub(crate) struct WithoutDiff(pub(crate) BTreeSet<String>);

impl std::fmt::Display for WithoutDiff {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let files = &self.0;
        let first = files.first().map_or("the files", String::as_str);
        let (more, them) = match files.len().saturating_sub(1) {
            0 => (String::new(), "it"),
            others => {
                let others = crate::style::plural(others, "other file");
                (format!(" and {others}"), "them")
            }
        };
        write!(
            f,
            "there is no diff of {first}{more}: --diff shows only what would change in Python files, and `rasp lint --fix` would change {them} too"
        )
    }
}

impl std::error::Error for WithoutDiff {}

impl Linter {
    pub(crate) const fn is_built_in(self) -> bool {
        matches!(self, Self::Hadolint | Self::Actionlint)
    }
}

impl std::fmt::Display for FixFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} could not fix its files: {}", self.tool, self.reason)
    }
}

impl std::error::Error for FixFailure {}

#[derive(Debug)]
struct Crashed(String);

impl std::fmt::Display for Crashed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Crashed {}

#[derive(Debug, Clone)]
pub(crate) struct ScriptsUnchecked {
    pub(crate) tool: &'static str,
    paths: Vec<String>,
}

impl std::fmt::Display for ScriptsUnchecked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} could not check the scripts in {}",
            self.tool,
            self.paths.join(", ")
        )
    }
}

impl std::error::Error for ScriptsUnchecked {}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub(crate) struct Found {
    pub(crate) rule: Text,
    pub(crate) severity: Severity,
    pub(crate) path: Text,
    pub(crate) line: usize,
    pub(crate) column: usize,
    pub(crate) end_line: usize,
    pub(crate) end_column: usize,
    pub(crate) message: Text,
    pub(crate) has_fix: bool,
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
    let mut command = tool_command(&binary, args, settings, cwd);
    crate::child::output(&mut command, stdin, limits)
        .map_err(|error| crate::child::blame(error, tool.name, &binary))
        .map_err(|error| tool.without_loader(&binary, error))
        .and_then(|output| tool.started(output))
}

fn tool_command(
    binary: &Path,
    args: &[String],
    settings: &[(&str, &Path)],
    cwd: Option<&Path>,
) -> Command {
    let mut command = Command::new(binary);
    _ = command.args(args).envs(settings.iter().copied());
    if let Some(dir) = cwd.filter(|dir| !dir.as_os_str().is_empty()) {
        _ = command.current_dir(dir);
        if cfg!(unix) && dir.is_absolute() {
            _ = command.env("PWD", dir);
        }
    }
    command
}

pub(crate) struct Corrected {
    pub(crate) path: PathBuf,
    pub(crate) before: Vec<u8>,
    pub(crate) after: Vec<u8>,
    pub(crate) problems: usize,
}

struct Save {
    path: PathBuf,
    before: u128,
    problems: usize,
}

#[derive(Default)]
pub(crate) struct Fixed {
    saves: Vec<Save>,
    failures: Vec<anyhow::Error>,
    notes: Vec<String>,
}

fn begin(tool: &'static str, root: &Path, file: &Path) -> Result<rasp_crash::Working, FileFailure> {
    rasp_crash::working(tool, file).ok_or_else(|| {
        rasp_crash::tell(tool, file);
        FileFailure {
            tool,
            path: engine::relative(root, file),
            reason: rasp_crash::left_out(tool, file).unwrap_or_default(),
        }
    })
}

const SAVED: &str = "saved by a fixer";

fn problems_before(file: &Path) -> Option<usize> {
    rasp_crash::kept(SAVED, file)?.parse().ok()
}

fn keep_saved(file: &Path, problems: usize) {
    let problems = problems_before(file).unwrap_or(0) + problems;
    rasp_crash::keep(SAVED, file, problems.to_string());
}

impl Fixed {
    pub(crate) fn save(&mut self, files: impl IntoIterator<Item = Corrected>) {
        self.save_among(files, crate::write::writers(), &[]);
    }

    pub(crate) fn save_together(
        &mut self,
        files: impl IntoIterator<Item = Corrected>,
        checked: &[PathBuf],
    ) {
        self.save_among(files, crate::write::settling_names(), checked);
    }

    fn save_among(
        &mut self,
        files: impl IntoIterator<Item = Corrected>,
        writers: crate::write::Writers,
        checked: &[PathBuf],
    ) {
        let mut made = Vec::new();
        for file in files.into_iter().filter(|file| file.before != file.after) {
            let (before, after) = (file.before.as_ref(), file.after.as_ref());
            if let Some(error) =
                engine::refusal(&file.path, before, after, crate::keep::Change::Content)
            {
                self.fail(engine::Unsaved::new(&file.path, error));
                continue;
            }
            let count = file.problems.max(1);
            made.push(Save {
                path: file.path.clone(),
                before: XxHash3_128::oneshot(before),
                problems: count,
            });
            let saved = file.path.clone();
            writers.update_and(&file.path, file.before, file.after, move || {
                keep_saved(&saved, count);
            });
        }
        for unsaved in writers.finish_among(checked.iter().map(PathBuf::as_path)) {
            made.retain(|save: &Save| save.path != unsaved.path);
            self.fail(engine::Unsaved::new(&unsaved.path, unsaved.error));
        }
        self.saves.append(&mut made);
    }

    fn tally(&self, mut earlier: HashMap<PathBuf, usize>) -> rasp_write::Tally {
        let mut problems = rasp_write::tally(&earlier).problems;
        let mut same_text: BTreeMap<u128, HashMap<PathBuf, usize>> = BTreeMap::new();
        for save in &self.saves {
            let names = same_text.entry(save.before).or_default();
            *names.entry(save.path.clone()).or_default() += save.problems;
            _ = earlier.entry(save.path.clone()).or_default();
        }
        for names in same_text.values() {
            problems += rasp_write::tally(names).problems;
        }
        rasp_write::Tally {
            files: rasp_write::tally(&earlier).files,
            problems,
        }
    }

    pub(crate) fn fail(&mut self, error: impl Into<anyhow::Error>) {
        self.failures.push(error.into());
    }

    pub(crate) fn note(&mut self, note: String) {
        self.notes.push(note);
    }

    fn absorb(&mut self, other: Self) {
        self.saves.extend(other.saves);
        self.failures.extend(other.failures);
        self.notes.extend(other.notes);
    }
}

impl From<anyhow::Error> for Fixed {
    fn from(error: anyhow::Error) -> Self {
        let mut fixed = Self::default();
        fixed.fail(error);
        fixed
    }
}

fn solved<'a>(
    before: impl IntoIterator<Item = &'a str>,
    after: impl IntoIterator<Item = &'a str>,
) -> usize {
    let mut left: HashMap<&str, usize> = HashMap::new();
    for rule in after {
        *left.entry(rule).or_default() += 1;
    }
    let mut gone = 0;
    for rule in before {
        match left.get_mut(rule) {
            Some(count) if *count > 0 => *count -= 1,
            _ => gone += 1,
        }
    }
    gone
}

pub(crate) fn is_encoded(tool: Formatter, text: &str) -> bool {
    tool == Formatter::Rubocop && rubocop::other_encoding(text.as_bytes()).is_some()
}

pub(crate) fn lints_with_a_program(root: &Path, file: &Path) -> bool {
    match linter(file) {
        Some(Linter::Java) => {
            let home =
                Tree::new(root, None).and_then(|tree| tree.home(file.parent().unwrap_or(root)));
            home.map_or(true, |home| java::needs_java(root, &home.config.lint.java))
        }
        linter => linter.is_some_and(|linter| !linter.runs_in_process()),
    }
}

pub(crate) fn needs_toolchain(name: &str) -> bool {
    ruby::is_ruby(name)
        || rust::is_rust(name)
        || dart::is_dart(name)
        || kotlin::is_kotlin(name)
        || swift::is_swift(name)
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
    #[cfg(feature = "php")]
    if php::is_php(name) {
        return Some(Formatter::Mago);
    }
    if ruby::is_ruby(name) {
        return Some(Formatter::Rubocop);
    }
    if rust::is_rust(name) {
        return Some(Formatter::Rustfmt);
    }
    if dart::is_dart(name) {
        return Some(Formatter::Dart);
    }
    if kotlin::is_kotlin(name) {
        return Some(Formatter::Ktlint);
    }
    if swift::is_swift(name) {
        return Some(Formatter::SwiftFormat);
    }
    shell::is_shell(name).then_some(Formatter::Shfmt)
}

fn not_emptied(text: &str, formatted: String) -> Result<String> {
    let text = text.trim_start_matches('\u{feff}');
    if formatted.trim().is_empty() && !text.trim().is_empty() {
        bail!("the formatter printed nothing, so the file was left as it is");
    }
    Ok(formatted)
}

fn differs_only_in_blanks(before: &str, after: &str) -> bool {
    let solid = |text| str::bytes(text).filter(|byte| !byte.is_ascii_whitespace());
    before == after || solid(before).eq(solid(after))
}

fn missing_words<'text>(before: &'text str, after: &str) -> Vec<&'text str> {
    let is_joint = |c: char| !c.is_alphanumeric() && c != '_';
    let mut kept: HashMap<&str, usize> = HashMap::new();
    for word in after.split(is_joint) {
        *kept.entry(word).or_default() += 1;
    }
    before
        .split(is_joint)
        .filter(|word| !word.is_empty())
        .filter(|word| {
            kept.get_mut(word)
                .and_then(|count| count.checked_sub(1).map(|left| *count = left))
                .is_none()
        })
        .collect()
}

const fn language_with_line_comments(formatter: Formatter, config: &FmtConfig) -> Option<Lang> {
    match formatter {
        Formatter::Ktlint => Some(Lang::Kotlin),
        Formatter::Java => Some(Lang::Java),
        _ => language_with_kept_comments(formatter, config),
    }
}

fn keeps_code_out_of_comments(lang: Lang, before: &str, after: &str) -> Result<()> {
    let (written, left) = (comment_bodies(lang, before), comment_bodies(lang, after));
    let moves_documentation = lang == Lang::Rust && before.contains("[doc");
    if moves_documentation || read_alike(&written, &left) {
        return Ok(());
    }
    if let Some(body) = swallowed_code(lang, before, after, &written, &left) {
        bail!(
            "its formatter would make code a part of the comment `{body}`, so the file was left as it was"
        );
    }
    Ok(())
}

const fn language_with_kept_comments(formatter: Formatter, config: &FmtConfig) -> Option<Lang> {
    match formatter {
        Formatter::Shfmt if !config.shell.minify => Some(Lang::Shell),
        Formatter::SwiftFormat => Some(Lang::Swift),
        Formatter::Dart => Some(Lang::Java),
        Formatter::Rustfmt => Some(Lang::Rust),
        #[cfg(feature = "php")]
        Formatter::Mago => Some(Lang::Php),
        Formatter::Rubocop => Some(Lang::Ruby),
        _ => None,
    }
}

fn comment_bodies(lang: Lang, text: &str) -> Vec<String> {
    let found = crate::comments::lex(text, lang);
    if found.is_doubtful || found.has_doubtful_comments {
        return Vec::new();
    }
    let bodies = found.every_comment().map(|comment| comment.body.trim());
    bodies.map(str::to_owned).collect()
}

fn repeated_comment(lang: Lang, before: &str, after: &str) -> Option<String> {
    let (written, left) = (comment_bodies(lang, before), comment_bodies(lang, after));
    if left.len() <= written.len() {
        return None;
    }
    let mut unused: HashMap<&str, usize> = HashMap::new();
    for body in &written {
        *unused.entry(body).or_default() += 1;
    }
    let body = left.iter().find(|body| {
        let is_known = unused.get_mut(body.as_str());
        let is_extra = is_known.map(|count| count.checked_sub(1).map(|rest| *count = rest));
        !body.starts_with("///")
            && is_extra.map_or_else(|| body.contains('\n'), |used| used.is_none())
    })?;
    let line = body.lines().next().unwrap_or_default();
    Some(line.chars().take(40).collect())
}

fn crossed_word(before: &str, after: &str, written: &[String], left: &[String]) -> Option<String> {
    let (written, left) = (written.join("\n"), left.join("\n"));
    let crossed = |from: &str, to: &str, file: &str, other: &str| {
        let moved = missing_words(from, to);
        if moved.is_empty() {
            return None;
        }
        let gone: HashSet<&str> = missing_words(file, other).into_iter().collect();
        let word = moved.into_iter().find(|word| !gone.contains(word));
        word.map(str::to_owned)
    };
    crossed(&left, &written, after, before).or_else(|| crossed(&written, &left, before, after))
}

fn lost_comment(before: &str, after: &str, written: &[String], left: &[String]) -> Option<String> {
    let (all_written, all_left) = (written.join("\n"), left.join("\n"));
    let gone: HashSet<&str> = missing_words(before, after).into_iter().collect();
    let gone_from_comments: HashSet<&str> =
        missing_words(&all_written, &all_left).into_iter().collect();
    let is_joint = |c: char| !c.is_alphanumeric() && c != '_';
    let is_sign = |body: &&String| !body.is_empty() && body.chars().all(is_joint);
    let words = written.iter().find_map(|body| {
        let mut words = body.split(is_joint).filter(|word| !word.is_empty());
        let first = words.clone().next()?.to_owned();
        words
            .all(|word| gone.contains(word) && gone_from_comments.contains(word))
            .then_some(first)
    });
    words.or_else(|| {
        let signs_of = |text: &str, is_long: bool| -> String {
            text.chars()
                .filter(|&c| !(c.is_whitespace() || (is_long && c == '*')))
                .collect()
        };
        let mut kept: Vec<&String> = left.iter().filter(is_sign).collect();
        let mut signs = written.iter().filter(is_sign);
        let lost = signs.find(|body| {
            let is_long = body.contains('\n');
            let read = |text: &str| signs_of(text, is_long);
            let inside = |body: &str| {
                let block = body
                    .strip_prefix("/*")
                    .and_then(|rest| rest.strip_suffix("*/"));
                let line = body.trim_start_matches('/').trim_start_matches('#');
                read(block.unwrap_or_else(|| line.strip_prefix('!').unwrap_or(line)))
            };
            let signs = inside(body);
            if let Some(at) = kept.iter().position(|other| inside(other) == signs) {
                _ = kept.swap_remove(at);
                return false;
            }
            let block = body
                .strip_prefix("/*")
                .and_then(|rest| rest.strip_suffix("*/"));
            let lines = block
                .filter(|_| is_long)
                .map(|block| block.lines().map(read).collect());
            let mut lines: Vec<String> = lines.unwrap_or_else(|| vec![signs]);
            lines.retain(|line| !line.is_empty());
            let is_gone = |line: &String, before: &str, after: &str| {
                before.matches(line).count() > after.matches(line).count()
            };
            let (before, after) = (read(before), read(after));
            lines.retain(|line| is_gone(line, &before, &after));
            let joined =
                |bodies: &[String]| -> String { bodies.iter().map(|body| inside(body)).collect() };
            !lines.is_empty() && {
                let (before, after) = (joined(written), joined(left));
                lines.iter().any(|line| is_gone(line, &before, &after))
            }
        });
        lost.cloned()
    })
}

fn line_text(body: &str) -> Option<String> {
    let line = body.strip_prefix("//").or_else(|| body.strip_prefix('#'))?;
    let text = line.trim_start_matches(['/', '#']);
    Some(text.split_whitespace().collect())
}

fn block_text(body: &str) -> impl Iterator<Item = char> {
    let inside = body
        .strip_prefix("/*")
        .and_then(|rest| rest.strip_suffix("*/"));
    let signs = inside.unwrap_or(body).chars();
    signs.filter(|sign| !(sign.is_whitespace() || *sign == '*'))
}

fn longest_start<'a>(sorted: &[&'a str], text: &str) -> Option<&'a str> {
    let mut wanted = text;
    loop {
        let at = sorted.partition_point(|other| *other <= wanted);
        let found = sorted.get(at.checked_sub(1)?)?;
        if wanted.starts_with(found) {
            return Some(found);
        }
        let shared = wanted.char_indices().zip(found.chars());
        let end = shared
            .take_while(|((_, a), b)| a == b)
            .map(|((at, sign), _)| at + sign.len_utf8())
            .last();
        wanted = wanted.get(..end.unwrap_or(0))?;
    }
}

fn swallowed_code(
    lang: Lang,
    before: &str,
    after: &str,
    written: &[String],
    left: &[String],
) -> Option<String> {
    let notes: Vec<String> = written.iter().filter_map(|body| line_text(body)).collect();
    let length_of = |bodies: &[String]| -> usize {
        let lines = bodies.iter().map(|body| {
            line_text(body).map_or_else(|| block_text(body).count(), |line| line.chars().count())
        });
        lines.sum()
    };
    let length = length_of(written);
    let left_length = length_of(left);
    let growth = left_length
        .checked_sub(length)
        .filter(|&growth| growth > 0)?;
    let mut sorted: Vec<&str> = notes.iter().map(String::as_str).collect();
    sorted.sort_unstable();
    let grown: Vec<(&String, String)> = left
        .iter()
        .filter_map(|body| {
            let text = line_text(body)?;
            let start = longest_start(&sorted, &text)?;
            let rest = text.get(start.len()..)?.trim_end_matches([',', ';']);
            (1..=growth)
                .contains(&rest.chars().count())
                .then(|| (body, rest.to_owned()))
        })
        .collect();
    if grown.is_empty() {
        return None;
    }
    let code = |text: &str| {
        let mut code = String::new();
        let mut from = 0;
        for comment in &crate::comments::lex(text, lang).comments {
            code.extend(text.get(from..comment.start)?.split_whitespace());
            from = comment.end;
        }
        code.extend(text.get(from..)?.split_whitespace());
        Some(code)
    };
    let (before, after) = (code(before)?, code(after)?);
    let count = |text: &str, rest: &str| memchr::memmem::find_iter(text.as_bytes(), rest).count();
    let mut grown = grown.into_iter();
    let body = grown.find(|(_, rest)| count(&before, rest) > count(&after, rest));
    body.map(|(body, _)| body.clone())
}

fn read_alike(written: &[String], left: &[String]) -> bool {
    let mut pairs = written.iter().zip(left);
    written.len() == left.len()
        && pairs.all(|(a, b)| a == b || a.split_whitespace().eq(b.split_whitespace()))
}

fn is_rustdoc(body: &str, start: &str) -> bool {
    let text = body
        .strip_prefix("///")
        .or_else(|| body.strip_prefix("//!"));
    text.is_some_and(|text| text.trim_start().starts_with(start))
}

fn without_rustdoc_code(written: &[String]) -> Vec<String> {
    let mut in_code = false;
    let mut is_note = |body: &&String| {
        let is_fence = is_rustdoc(body, "```");
        in_code = is_rustdoc(body, "") && in_code != is_fence;
        !in_code && !is_fence
    };
    written
        .iter()
        .filter(|body| is_note(body))
        .cloned()
        .collect()
}

fn comments_in_block_parameters(text: &str) -> Vec<String> {
    let found = crate::comments::lex(text, Lang::Ruby);
    if found.is_doubtful || found.has_doubtful_comments {
        return Vec::new();
    }
    let mut from = 0;
    let mut opens = false;
    let mut inside = Vec::new();
    for comment in &found.comments {
        let code = text.get(from..comment.start).unwrap_or_default();
        if let Some((before, _)) = code.rsplit_once('|') {
            let before = before.trim_end();
            opens = before.ends_with('{') || before.ends_with("do");
        }
        if opens {
            inside.push(comment.body.trim().to_owned());
        }
        from = comment.end;
    }
    inside
}

fn keeps_comments(lang: Lang, before: &str, after: &str) -> Result<()> {
    let (written, left) = (comment_bodies(lang, before), comment_bodies(lang, after));
    let has_same_comments = read_alike(&written, &left)
        || differs_only_in_blanks(before, after)
            && differs_only_in_blanks(&written.concat(), &left.concat());
    if has_same_comments {
        return Ok(());
    }
    let notes = match lang {
        Lang::Ruby => comments_in_block_parameters(before),
        Lang::Rust => without_rustdoc_code(&written),
        _ => written.clone(),
    };
    if let Some(word) = lost_comment(before, after, &notes, &left) {
        bail!("its formatter would drop the comment with `{word}`, so the file was left as it was");
    }
    if lang == Lang::Rust
        && !before.contains("[doc")
        && let Some(word) = crossed_word(before, after, &written, &left)
    {
        bail!(
            "its formatter would turn `{word}` into a comment or the other way round, so the file was left as it was"
        );
    }
    Ok(())
}

fn complete(
    formatter: Formatter,
    text: &str,
    output: String,
    config: &FmtConfig,
) -> Result<String> {
    if let Some(lang) = language_with_kept_comments(formatter, config)
        && text != output
    {
        keeps_comments(lang, text, &output)?;
        if formatter == Formatter::SwiftFormat
            && let Some(word) = repeated_comment(lang, text, &output)
        {
            bail!(
                "swift-format would print the comment with `{word}` twice, so the file was left as it was"
            );
        }
    }
    if let Some(lang) = language_with_line_comments(formatter, config)
        && text != output
    {
        keeps_code_out_of_comments(lang, text, &output)?;
    }
    #[cfg(feature = "php")]
    if formatter == Formatter::Mago
        && let Some(tag) = php::glued_open_tag(text)
    {
        let tag = tag.chars().take_while(|c| !c.is_whitespace());
        let tag: String = tag.take(16).collect();
        bail!("`{tag}` is not an opening tag of PHP, so the file was left as it was");
    }
    not_emptied(text, output)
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
    sql::settings_hash(path)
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

pub(crate) fn keeps_code(path: &Path, before: &str, formatted: &str, after: &str) -> Result<bool> {
    let name = path.to_string_lossy();
    if rust::is_rust(&name) {
        return rustfmt::keeps_code(path, before, after);
    }
    #[cfg(feature = "sql")]
    if sql::is_sql(&name) {
        return sql::keeps_code(path, before, formatted, after);
    }
    #[cfg(not(feature = "sql"))]
    {
        _ = formatted;
    }
    Ok(true)
}

#[cfg(feature = "sql")]
pub(crate) fn reads_neighbours(path: &Path) -> bool {
    sql::is_sql(&path.to_string_lossy())
}

#[cfg(not(feature = "sql"))]
pub(crate) const fn reads_neighbours(_: &Path) -> bool {
    false
}

#[cfg(feature = "sql")]
pub(crate) fn settle(path: &Path, text: &str) -> Result<Settled> {
    sql::settle(path, text)
}

#[cfg(not(feature = "sql"))]
pub(crate) fn settle(_: &Path, _: &str) -> Result<Settled> {
    Ok(Settled::Clean)
}

pub(crate) fn settle_cfamily(path: &Path, text: &str) -> Result<Settled> {
    if docker::is_image(path, text) {
        return Ok(Settled::LeftAlone(crate::skipped::DOCKERFILE.to_owned()));
    }
    let mut passes = Passes::new(text);
    loop {
        let before = passes.latest();
        let output = cfamily::format(path, before).and_then(|formatted| {
            Ok(Formatted {
                text: not_emptied(before, formatted.text)?,
                ..formatted
            })
        });
        if let Some(settled) = passes.step_with(output)? {
            return Ok(settled);
        }
    }
}

pub(crate) fn format(
    formatter: Formatter,
    path: &Path,
    text: &str,
    config: &FmtConfig,
) -> Result<String> {
    if docker::is_image(path, text) {
        return crate::fmt::LeftAlone::because(crate::skipped::DOCKERFILE);
    }
    let output = match formatter {
        Formatter::Shfmt => shell::format(path, text, &config.shell),
        Formatter::Gofmt => golang::format(path, text, &config.go),
        Formatter::SwiftFormat => swift::format(path, text, config.swift.as_ref()),
        Formatter::Ktlint => kotlin::format(path, text),
        Formatter::Dart => dart::format(path, text),
        Formatter::Terraform => terraform::format(text),
        Formatter::Rustfmt => rustfmt::format(path, text),
        Formatter::ClangFormat => cfamily::format(path, text).map(|formatted| formatted.text),
        Formatter::Java => java::format(path, text, &config.java),
        Formatter::Buf => proto::format(text),
        #[cfg(feature = "php")]
        Formatter::Mago => php_format::format(path, text),
        Formatter::Rubocop => ruby::format(path, text, config.ruby),
        #[cfg(feature = "sql")]
        Formatter::Sqruff => sql::format(path, text),
    }?;
    complete(formatter, text, output, config)
}

pub(crate) const BATCHED: [Formatter; 1] = [Formatter::Rubocop];

pub(crate) fn format_all(
    formatter: Formatter,
    files: &[(&Path, &str)],
    config: &FmtConfig,
) -> Result<Results<Formatted>> {
    let output = match formatter {
        #[cfg(feature = "php")]
        Formatter::Mago => php_format::format_all(files)?
            .into_iter()
            .map(|result| result.map(Formatted::from))
            .collect(),
        Formatter::Rubocop => ruby::format_all(files, config.ruby),
        _ => files
            .iter()
            .map(|(path, text)| format(formatter, path, text, config).map(Formatted::from))
            .collect(),
    };
    Ok(files
        .iter()
        .zip(output)
        .map(|((path, text), result)| {
            if docker::is_image(path, text) {
                return crate::fmt::LeftAlone::because(crate::skipped::DOCKERFILE);
            }
            let Formatted {
                text: output,
                settled,
                passes,
            } = result?;
            Ok(Formatted {
                text: complete(formatter, text, output, config)?,
                settled,
                passes,
            })
        })
        .collect())
}

pub(crate) fn is_built_in(path: &Path) -> bool {
    linter(path).is_some_and(Linter::is_built_in)
}

pub(crate) fn has_unusable_name(path: &Path) -> bool {
    path.file_name().is_some_and(|name| {
        name.to_str().is_none()
            && linter(Path::new(name.to_string_lossy().as_ref()))
                .is_some_and(|linter| linter != Linter::Lychee)
    })
}

pub(crate) fn has_ending_in_capitals(path: &Path) -> bool {
    let ending = path.extension().and_then(|ending| ending.to_str());
    let Some(ending) = ending.filter(|ending| ending.contains(|c: char| c.is_ascii_uppercase()))
    else {
        return false;
    };
    let usual = path.with_extension(ending.to_ascii_lowercase());
    crate::python::is_python(&usual)
        || linter(&usual).is_some_and(|linter| linter != Linter::Lychee)
}

fn linters(path: &Path) -> impl Iterator<Item = Linter> {
    let first = linter(path);
    let scripts = first == Some(Linter::Lychee) && shell::embedded::is_page_with_scripts(path);
    let format = first == Some(Linter::Swiftlint);
    let yaml = first != Some(Linter::Yaml) && yaml::is_yaml(path);
    first
        .into_iter()
        .chain(scripts.then_some(Linter::Scripts))
        .chain(format.then_some(Linter::SwiftFormat))
        .chain(yaml.then_some(Linter::Yaml))
}

pub(crate) fn programs_for(name: &str) -> &'static [&'static str] {
    if golang::is_go(name) || golang::is_go_mod(name) {
        &["go"]
    } else if dart::is_dart(name) || dart::is_dart_config(name) {
        &["dart"]
    } else if rust::is_rust(name) {
        &["cargo", "rustc"]
    } else if proto::is_proto(name) {
        &["buf"]
    } else if ruby::is_ruby(name) {
        &["bundle", "rubocop", "ruby"]
    } else if cfamily::is_c_family(name) {
        &["xcrun"]
    } else if java::is_java(name) {
        &["java"]
    } else if terraform::is_linted(name) {
        &["terraform", "tflint"]
    } else {
        &[]
    }
}

pub(crate) fn linter(path: &Path) -> Option<Linter> {
    let name = by_name::name_of(path)?;
    by_name::deciding_end(&name).map_or_else(
        || linter_with_care(path, &name),
        |end| by_name::linter(path, &name, end),
    )
}

fn linter_with_care(path: &Path, name: &str) -> Option<Linter> {
    if actions::is_workflow(path) {
        return Some(Linter::Actionlint);
    }
    if docker::may_be_image(name) && docker::holds_image(path) {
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
    if docker::is_dockerfile(name) && !crate::python::is_python(path) {
        return Some(Linter::Hadolint);
    }
    if shell::embedded::holds_scripts(path, name) {
        return Some(Linter::Scripts);
    }
    if yaml::is_yaml(path) {
        return Some(Linter::Yaml);
    }
    match crate::script::of_file(path)? {
        ScriptKind::Shell => Some(Linter::Shellcheck),
        ScriptKind::Ruby => Some(Linter::Rubocop),
        ScriptKind::Php => Some(Linter::Mago),
        ScriptKind::Python | ScriptKind::JavaScript => None,
    }
}

fn named(config: &Config, key: &str) -> bool {
    config.rules.contains_key(key) || config.overrides.iter().any(|o| o.rules.contains_key(key))
}

fn switched(config: &Config, key: &str) -> Option<bool> {
    let everywhere = config.rules.get(key);
    let somewhere = config.overrides.iter().filter_map(|o| o.rules.get(key));
    let is_on = everywhere
        .into_iter()
        .chain(somewhere)
        .any(|setting| setting.level() != Some(Severity::Off));
    is_on.then_some(true).or_else(|| everywhere.map(|_| false))
}

impl Found {
    fn is_unparsed(&self) -> bool {
        match self.rule.as_str() {
            "hadolint/DL1000"
            | "buf/COMPILE"
            | "ktlint/"
            | "mago/parse"
            | "rubocop/Lint/Syntax"
            | "shellcheck/SC1072"
            | "shellcheck/SC1073"
            | "swift-format/syntax_error"
            | "swiftlint/syntax_error"
            | "tflint/error"
            | yaml::SYNTAX
            | golang::COMPILE => true,
            "actionlint/syntax-check" => self.message.starts_with("could not parse as YAML: "),
            _ => false,
        }
    }

    fn place(&self) -> Place {
        let path = Text::clone(&self.path);
        (Text::clone(&self.rule), path, self.line, self.column)
    }
}

pub(crate) type Place = (Text, Text, usize, usize);

fn reported_rule(config: &Config, rule: &Text) -> Text {
    let Some((family, names)) = rule
        .split_once('/')
        .filter(|(_, names)| names.contains(','))
    else {
        return rule.clone();
    };
    let aliases: Vec<String> = names
        .split(',')
        .map(|name| format!("{family}/{name}"))
        .collect();
    aliases
        .iter()
        .find(|alias| named(config, alias))
        .or_else(|| aliases.first())
        .map_or_else(|| rule.clone(), Text::from)
}

#[derive(Clone, Copy, Default)]
pub(crate) struct LintOptions<'a> {
    pub(crate) fix: bool,
    pub(crate) diff: bool,
    pub(crate) online: bool,
    pub(crate) compared: Option<&'a proto_breaking::Chosen>,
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

pub(crate) fn ruby_leaves_out(path: &Path) -> bool {
    ruby::leaves_out(path)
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

#[derive(Default)]
struct Collected {
    found: Vec<Found>,
    failures: Vec<(Linter, anyhow::Error)>,
    skipped: Vec<Skipped>,
    unlinted: BTreeSet<String>,
    behind: Vec<(Linter, Behind)>,
    stopped: BTreeSet<Place>,
}

impl Collected {
    fn leave_out(&mut self, paths: &HashSet<String>) {
        if paths.is_empty() {
            return;
        }
        self.found
            .retain(|item| !paths.contains(item.path.as_str()));
        self.skipped.retain(|file| !paths.contains(&file.path));
        self.unlinted.retain(|path| !paths.contains(path));
        self.failures.retain(|(_, error)| {
            error
                .downcast_ref::<FileFailure>()
                .is_none_or(|failure| !paths.contains(&failure.path))
        });
    }

    fn skip(&mut self, root: &Path, files: &[PathBuf], reason: &str) {
        self.skipped.extend(
            files
                .iter()
                .map(|file| Skipped::new(&engine::relative(root, file), reason)),
        );
    }

    fn absent(
        &mut self,
        root: &Path,
        linter: Linter,
        config: &Config,
        lintable: &Lintable<'_>,
        absent: &missing::Absent,
    ) {
        if absent.files.is_empty() {
            return;
        }
        self.skip(root, &absent.files, &absent.skipped_as);
        let tool = if linter == Linter::Java {
            linter.main_family(config)
        } else {
            linter.tool()
        };
        self.failures.push((
            linter,
            missing::MissingProgram::new(absent, tool, &lintable.way_out(linter, &absent.files))
                .into(),
        ));
    }

    fn unchecked(
        &mut self,
        linter: Linter,
        error: anyhow::Error,
        way_out: impl FnOnce() -> String,
    ) {
        if let Some(scripts) = error.downcast_ref::<ScriptsUnchecked>() {
            if error.is::<managed::NotInstalled>() {
                let reason = missing::skipped_as(scripts.tool);
                let skipped = scripts.paths.iter();
                self.skipped
                    .extend(skipped.map(|path| Skipped::new(path, reason.as_str())));
            } else {
                self.unlinted.extend(scripts.paths.iter().cloned());
            }
        }
        let error = missing::with_way_out(error, linter, way_out);
        self.failures.push((linter, error));
    }
}

pub(crate) struct Plans<'a> {
    root: &'a Path,
    tree: &'a Tree,
    known: Mutex<HashMap<PathBuf, Arc<Plan>>>,
}

pub(crate) struct Placed {
    pub(crate) home: Arc<Home>,
    pub(crate) plan: Arc<Plan>,
    pub(crate) rel: String,
}

impl<'a> Plans<'a> {
    fn new(root: &'a Path, tree: &'a Tree) -> Self {
        Self {
            root,
            tree,
            known: Mutex::default(),
        }
    }

    fn of(&self, home: &Home) -> Result<Arc<Plan>> {
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(plan) = known.get(home.key()) {
            return Ok(Arc::clone(plan));
        }
        let plan = Arc::new(Plan::new(home, &[])?);
        drop(known.insert(home.key().to_path_buf(), Arc::clone(&plan)));
        drop(known);
        Ok(plan)
    }

    pub(crate) fn place(&self, file: &Path) -> Result<Placed> {
        let home = self.tree.home(file.parent().unwrap_or(self.root))?;
        Ok(Placed {
            plan: self.of(&home)?,
            rel: home.rel(file),
            home,
        })
    }

    fn settle(&self, rule: &Text, path: &str, own: Severity) -> Result<(Text, Severity)> {
        let placed = self.place(&self.root.join(path))?;
        let rule = reported_rule(&placed.home.config, rule);
        let is_optional = terraform::OPTIONAL.contains(&&*rule)
            || yaml::is_off_unless_named(&placed.home.config, &rule);
        let severity = if is_optional {
            placed.plan.named_level(&rule, &placed.rel)
        } else {
            placed.plan.set_level(&rule, &placed.rel).unwrap_or(own)
        };
        Ok((rule, severity))
    }

    fn uninstalled(&self, path: &str) -> dart::Uninstalled {
        let placed = self.place(&self.root.join(path)).ok();
        match placed.and_then(|placed| placed.plan.set_level(UNINSTALLED, &placed.rel)) {
            None => dart::Uninstalled::Notice,
            Some(Severity::Off) => dart::Uninstalled::Hidden,
            Some(_) => dart::Uninstalled::Finding,
        }
    }
}

type Shares = BTreeMap<(Linter, String), (Arc<Home>, Vec<PathBuf>)>;

struct Lintable<'a> {
    plans: &'a Plans<'a>,
    shares: Shares,
    turned_off: Vec<Skipped>,
    only_sourced: HashSet<String>,
    without_shellcheck: BTreeSet<PathBuf>,
}

impl<'a> Lintable<'a> {
    fn new(plans: &'a Plans<'a>, files: &[PathBuf]) -> Result<Self> {
        let mut homes: Vec<Arc<Home>> = Vec::new();
        let mut known = HashMap::new();
        let mut parts: BTreeMap<(usize, Linter), Vec<PathBuf>> = BTreeMap::new();
        let mut last: Option<(&Path, usize)> = None;
        for file in files {
            let mut linters = linters(file).peekable();
            if linters.peek().is_none() {
                continue;
            }
            let dir = file.parent().unwrap_or(plans.root);
            let place = match last {
                Some((seen, place)) if seen.as_os_str() == dir.as_os_str() => place,
                _ => {
                    let home = plans.tree.home(dir)?;
                    *known.entry(Arc::as_ptr(&home)).or_insert_with(|| {
                        homes.push(home);
                        homes.len() - 1
                    })
                }
            };
            last = Some((dir, place));
            for linter in linters {
                parts.entry((place, linter)).or_default().push(file.clone());
            }
        }
        let mut lintable = Self {
            plans,
            shares: Shares::new(),
            turned_off: Vec::new(),
            only_sourced: HashSet::new(),
            without_shellcheck: BTreeSet::new(),
        };
        for ((place, linter), files) in parts {
            if let Some(home) = homes.get(place) {
                if linter == Linter::Lychee {
                    lintable.add_markdown(home, &files)?;
                }
                lintable.add(linter, home, files)?;
            }
        }
        lintable.keep_checked_markdown();
        Ok(lintable)
    }

    fn add_markdown(&mut self, home: &Arc<Home>, files: &[PathBuf]) -> Result<()> {
        if markdown::Chosen::new(&home.config).is_empty() {
            return Ok(());
        }
        let globs = crate::config::globset(&home.config.lint.markdown.exclude)?;
        let files = files
            .iter()
            .filter(|file| markdown::is_read(file) && !globs.is_match(home.rel(file)));
        self.add(Linter::Markdown, home, files.cloned().collect())
    }

    fn keep_checked_markdown(&mut self) {
        let shares = self.shares.iter();
        let checked: HashSet<String> = shares
            .filter(|((linter, _), _)| *linter == Linter::Markdown)
            .flat_map(|(_, (_, files))| files)
            .map(|file| engine::relative(self.plans.root, file))
            .collect();
        if !checked.is_empty() {
            self.turned_off.retain(|file| !checked.contains(&file.path));
        }
    }

    fn add(&mut self, linter: Linter, home: &Arc<Home>, mut files: Vec<PathBuf>) -> Result<()> {
        let plan = self.plans.of(home)?;
        self.turn_off(linter, home, &plan, &mut files);
        if linter == Linter::SwiftFormat {
            swift_format::keep_wanted(&home.config, &plan, &mut files);
        }
        if linter == Linter::Yaml {
            self.leave_out_yaml(home, &mut files)?;
        }
        if files.is_empty() {
            return Ok(());
        }
        if linter == Linter::Actionlint {
            let shellcheck = plan.switch(&["shellcheck", actions::SHELLCHECK_RULE]);
            let is_without = |file: &&PathBuf| {
                let path = home.rel(file);
                plan.engine_level(actions::SHELLCHECK_RULE, &path) == Severity::Off
                    || shellcheck
                        .as_ref()
                        .is_some_and(|switch| switch.is_off(&path))
            };
            self.without_shellcheck
                .extend(files.iter().filter(is_without).cloned());
        }
        let (_, all) = self
            .shares
            .entry((linter, lint_settings(linter, &home.config)))
            .or_insert_with(|| (Arc::clone(home), Vec::new()));
        let joins = !all.is_empty();
        all.extend(files);
        if joins {
            all.sort();
        }
        Ok(())
    }

    fn turn_off(&mut self, linter: Linter, home: &Home, plan: &Plan, files: &mut Vec<PathBuf>) {
        let Some(switch) = plan.switch(linter.families(&home.config)) else {
            return;
        };
        let relative = |file: &PathBuf| engine::relative(self.plans.root, file);
        let mut off: Vec<PathBuf> = files
            .extract_if(.., |file| switch.is_off(&home.rel(file)))
            .collect();
        self.turned_off.extend(
            off.iter()
                .filter(|file| self::linter(file) == Some(linter))
                .map(|file| Skipped::new(&relative(file), crate::skipped::TURNED_OFF)),
        );
        if linter == Linter::Shellcheck && !files.is_empty() {
            off.retain(|file| rasp_write::once_let_go(file, || std::fs::File::open(file)).is_ok());
            self.only_sourced.extend(off.iter().map(relative));
            files.append(&mut off);
            files.sort();
        }
    }

    fn leave_out_yaml(&mut self, home: &Home, files: &mut Vec<PathBuf>) -> Result<()> {
        let is_off = yaml::Chosen::new(&home.config).is_empty();
        let globs = crate::config::globset(&home.config.lint.yaml.exclude)?;
        let left_out = files.extract_if(.., |file| is_off || globs.is_match(home.rel(file)));
        let primary = left_out.filter(|file| linter(file) == Some(Linter::Yaml));
        self.turned_off.extend(primary.map(|file| {
            let path = engine::relative(self.plans.root, &file);
            if is_off {
                Skipped::new(&path, crate::skipped::TURNED_OFF)
            } else {
                Skipped::by_design(&path, crate::skipped::EXCLUDED_BY_YAML)
            }
        }));
        Ok(())
    }

    fn settings(&self, linter: Linter, settings: &str) -> String {
        if linter == Linter::Actionlint && !self.without_shellcheck.is_empty() {
            format!("{settings}{:?}", self.without_shellcheck)
        } else {
            settings.to_owned()
        }
    }

    fn way_out(&self, linter: Linter, files: &[PathBuf]) -> String {
        let mut kept_on = engine::KeptOn::default();
        for file in files {
            if let Ok(Placed { home, plan, rel }) = self.plans.place(file) {
                let families = linter.families(&home.config);
                kept_on.join(&plan.what_keeps_on(families, std::iter::once(rel)));
            }
        }
        missing::turn_off(&kept_on)
    }
}

impl Collected {
    fn compare(
        &mut self,
        plans: &Plans<'_>,
        files: &[PathBuf],
        options: LintOptions<'_>,
    ) -> Result<()> {
        if let Some(chosen) = options.compared {
            for linted in proto_breaking::lint(plans, files, chosen)? {
                self.take(plans.root, Linter::Buf, linted);
            }
        }
        Ok(())
    }

    fn take(&mut self, root: &Path, linter: Linter, linted: lint_cache::Linted) {
        add_to(&mut self.found, linted.found);
        self.skipped.extend(linted.skipped);
        self.unlinted.extend(linted.unlinted);
        self.stopped.extend(linted.stopped);
        self.behind
            .extend(linted.behind.into_iter().map(|behind| (linter, behind)));
        self.unlinted.extend(
            linted
                .failed
                .iter()
                .map(|failure| failure.path.clone())
                .filter(|path| self::linter(&root.join(path)) == Some(linter)),
        );
        self.failures.extend(
            linted
                .failed
                .into_iter()
                .map(|failure| (linter, anyhow::Error::new(failure))),
        );
        self.failures.extend(
            linted
                .unusable
                .into_iter()
                .map(|unusable| (linter, anyhow::Error::new(unusable))),
        );
        self.failures.extend(
            linted
                .refused
                .into_iter()
                .map(|config| (linter, anyhow::Error::new(config))),
        );
    }
}

fn cache_key(
    root: &Path,
    lintable: &Lintable<'_>,
    ((linter, settings), home): (&(Linter, String), &Home),
    online: bool,
    groups: Option<&[java::Group]>,
) -> Option<tool_key::Key> {
    let reads_links = *linter == Linter::Lychee && (online || home.config.lint.links.online());
    if reads_links || crate::cache::disabled() {
        return None;
    }
    if *linter != Linter::Java {
        return Some(tool_key::Key::new(lintable.settings(*linter, settings)));
    }
    let groups = groups.filter(|_| jvm::available())?;
    let key = java_inputs::key(root, &home.config.lint.java, groups)?;
    for group in groups {
        group.note(root, home.config.lint.java.engine);
    }
    Some(key)
}

fn collect(
    root: &Path,
    lintable: &Lintable<'_>,
    options: LintOptions<'_>,
    jobs: usize,
) -> Collected {
    let mut collected = Collected::default();
    let shares = selected(root, lintable, &mut collected);
    let mut prepared = BTreeMap::new();
    let mut java_groups: BTreeMap<&(Linter, String), Vec<java::Group>> = BTreeMap::new();
    let mut left_out: BTreeMap<&(Linter, String), Vec<Skipped>> = BTreeMap::new();
    let mut work = Vec::new();
    for (share, home, files) in shares {
        let linter = &share.0;
        if *linter == Linter::Java
            && let Ok(groups) = java::plan(root, &files, &home.config.lint.java)
        {
            drop(java_groups.insert(share, groups));
        }
        let groups = java_groups.get(share).map(Vec::as_slice);
        let key = (!options.fix)
            .then(|| cache_key(root, lintable, (share, home), options.online, groups))
            .flatten();
        let mut ready = match key {
            Some(key) => lint_cache::prepare(root, *linter, files, key),
            None => lint_cache::Prepared::uncached(files),
        };
        add_to(&mut collected.found, std::mem::take(&mut ready.hits));
        for failure in ready.failed.drain(..) {
            if self::linter(&root.join(&failure.path)) == Some(*linter) {
                _ = collected.unlinted.insert(failure.path.clone());
            }
            collected.failures.push((*linter, failure.into()));
        }
        let mut misses = std::mem::take(&mut ready.misses);
        let unusable = take_unusable(root, *linter, &mut misses);
        if misses.is_empty() {
            collected.skipped.extend(unusable);
        } else {
            work.push((share, home, misses, ready.caching()));
            drop(left_out.insert(share, unusable));
        }
        drop(prepared.insert(share, ready));
    }
    managed::prefetch(work.iter().flat_map(|(share, home, files, _)| {
        let groups = java_groups.get(share).map(Vec::as_slice);
        linter_tools(share.0, (root, &home.config), files, groups)
    }));
    let engines: Vec<_> = work
        .iter()
        .map(|(share, home, files, _)| (*share, *home, files.clone()))
        .collect();
    let results = run_bounded(work, jobs, |(share, home, files, track)| {
        let linter = &share.0;
        let timer = crate::timings::Timer::start();
        let _patience = crate::child::patience(linter.tool(), files.len());
        let linted = match linter {
            Linter::Actionlint => Ok(actions::lint(
                root,
                &files,
                home.config.lint.actions.as_ref(),
                &lintable.without_shellcheck,
            )),
            Linter::SwiftFormat => swift_format::lint(root, &files, lintable.plans),
            Linter::Swiftlint => {
                swift::lint(root, &files, &swift::Layouts::of(lintable.plans.tree))
            }
            Linter::Java => {
                let groups = java_groups.get(share).map(Vec::as_slice);
                java::lint(root, &files, &home.config.lint.java, groups)
            }
            _ => run_linter(*linter, root, &home.config, &files, options, track),
        };
        timer.engine(linter.tool(), files.len());
        linted
    });
    for ((share, home, files), result) in engines.into_iter().zip(results) {
        let linter = share.0;
        let result = result.map(|linted| {
            linted.map_err(|error| {
                missing::with_way_out(error, linter, || lintable.way_out(linter, &files))
            })
        });
        if let Ok(Err(error)) = &result
            && let Some(missing) = error.downcast_ref::<managed::NotInstalled>()
        {
            collected.skip(root, &files, &missing::skipped_as(missing.tool));
        } else if !matches!(result, Ok(Ok(_))) {
            collected
                .unlinted
                .extend(files.iter().map(|file| engine::relative(root, file)));
        }
        match result {
            Ok(Ok(mut linted)) => {
                linted
                    .skipped
                    .extend(left_out.remove(share).into_iter().flatten());
                if let Some(ready) = prepared.remove(share)
                    && linted.unchecked.is_none()
                {
                    ready.finish(&linted);
                }
                for absent in std::mem::take(&mut linted.absent) {
                    collected.absent(root, linter, &home.config, lintable, &absent);
                }
                let unchecked = linted.unchecked.take();
                collected.take(root, linter, linted);
                if let Some(error) = unchecked {
                    collected.unchecked(linter, error, || lintable.way_out(linter, &files));
                }
            }
            Ok(Err(error)) => collected.failures.push((linter, error)),
            Err(panic) => collected.failures.push((
                linter,
                anyhow::anyhow!(
                    "{} panicked: {}",
                    linter.runner(),
                    panic_message(panic.as_ref())
                ),
            )),
        }
    }
    collected.skipped.extend(left_out.into_values().flatten());
    collected.skipped.retain(|file| file.reason != UNREAD);
    collected.leave_out(&lintable.only_sourced);
    collected
}

const TEXT_ONLY: &[Linter] = &[
    Linter::Swiftlint,
    Linter::SwiftFormat,
    Linter::Lychee,
    Linter::Dart,
    Linter::Yaml,
    Linter::Markdown,
    #[cfg(feature = "sql")]
    Linter::Sqruff,
];

fn unusable(root: &Path, linter: Linter, file: &Path) -> Option<Skipped> {
    let reports_bytes = linter == Linter::Dart && dart::available();
    let names_a_nul = linter == Linter::Yaml;
    let why = if TEXT_ONLY.contains(&linter) && !reports_bytes {
        rasp_write::read(file).map(|bytes| {
            engine::why_no_text(&bytes).filter(|why| !names_a_nul || *why != engine::HAS_A_NUL)
        })
    } else {
        rasp_write::once_let_go(file, || std::fs::File::open(file)).map(|_| None)
    };
    let reason = match why {
        Ok(None) => return None,
        Ok(Some(why)) => {
            let verb = if why == engine::HAS_A_NUL {
                "it"
            } else {
                "it is"
            };
            crate::skipped::unchecked(file, &format!("{verb} {why}"));
            why
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            "removed while rasp was running"
        }
        Err(error) => {
            crate::skipped::unread(file, &error);
            UNREAD
        }
    };
    Some(Skipped::new(&engine::relative(root, file), reason))
}

const UNREAD: &str = "unread";

type Share<'a> = (&'a (Linter, String), &'a Arc<Home>, Vec<PathBuf>);

fn selected<'a>(
    root: &Path,
    lintable: &'a Lintable<'_>,
    collected: &mut Collected,
) -> Vec<Share<'a>> {
    let mut shares = Vec::new();
    for (share, (home, files)) in &lintable.shares {
        let linter = share.0;
        let files = files.clone();
        let java = &home.config.lint.java;
        let is_needed = linter != Linter::Java || java::needs_java(root, java);
        let Some(program) = missing::for_linter(linter).filter(|_| is_needed) else {
            shares.push((share, home, files));
            continue;
        };
        let files = needed::to_lint(root, (linter, java), files, &mut collected.skipped);
        let absent = missing::Absent::new(program, files);
        collected.absent(root, linter, &home.config, lintable, &absent);
    }
    shares
}

fn take_unusable(root: &Path, linter: Linter, files: &mut Vec<PathBuf>) -> Vec<Skipped> {
    let left_out: Vec<Option<Skipped>> = files
        .par_iter()
        .map(|file| unusable(root, linter, file))
        .collect();
    let mut usable = left_out.iter().map(Option::is_none);
    files.retain(|_| usable.next().unwrap_or(true));
    left_out.into_iter().flatten().collect()
}

pub(crate) fn take_notes() -> impl Iterator<Item = String> {
    rustfmt::take_notes()
        .into_iter()
        .chain(dart::take_notes())
        .chain(ruby::take_notes())
        .chain(infra::take_notes())
        .chain(project_formatter::take_notes())
}

fn shown(root: &Path, dir: &Path) -> String {
    Some(engine::relative(root, dir))
        .filter(|folder| !folder.is_empty())
        .unwrap_or_else(|| "the project".to_owned())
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

fn report<T: serde::de::DeserializeOwned>(tool: &str, output: &Output) -> Result<T> {
    serde_json::from_slice(&output.stdout).map_err(|error| {
        if output.stdout.trim_ascii().is_empty() || !output.stderr.trim_ascii().is_empty() {
            anyhow::anyhow!("{tool} failed: {}", reason(output))
        } else {
            anyhow::anyhow!("{tool} failed: its report cannot be read: {error}")
        }
    })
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

pub(crate) fn note_replaced(formatters: &HashSet<Formatter>) {
    for (formatter, variable, what) in [
        (
            Formatter::ClangFormat,
            "RASP_CLANG_FORMAT",
            "C and C++ files",
        ),
        (Formatter::Java, "RASP_GOOGLE_JAVA_FORMAT", "Java files"),
        (Formatter::Java, "RASP_GOOGLE_JAVA_FORMAT_JAR", "Java files"),
        (Formatter::Ktlint, "RASP_KTLINT", "Kotlin files"),
        (Formatter::Rustfmt, "RASP_RUSTFMT", "Rust files"),
        (Formatter::Shfmt, "RASP_SHFMT", "shell scripts"),
        (Formatter::SwiftFormat, "RASP_SWIFT_FORMAT", "Swift files"),
    ] {
        if formatters.contains(&formatter) && crate::variables::given(variable).is_some() {
            note(format!(
                "{variable} has no effect: rasp formats {what} itself"
            ));
        }
    }
}

fn replaced_tools(files: &[PathBuf]) -> impl Iterator<Item = String> {
    [
        ("RASP_ACTIONLINT", Linter::Actionlint, "workflows"),
        ("RASP_HADOLINT", Linter::Hadolint, "Dockerfiles"),
        ("RASP_KTLINT", Linter::Ktlint, "Kotlin files"),
        ("RASP_SWIFTLINT", Linter::Swiftlint, "Swift files"),
    ]
    .into_iter()
    .filter(|(variable, replaced, _)| {
        crate::variables::given(variable).is_some()
            && files.iter().any(|file| linter(file) == Some(*replaced))
    })
    .map(|(variable, replaced, what)| {
        format!(
            "{variable} has no effect: rasp checks {what} itself and does not run {}",
            replaced.tool()
        )
    })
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
    let queue = Mutex::new(items.into_iter().enumerate());
    let done = Mutex::new(Vec::new());
    let run = || {
        loop {
            let next = queue.lock().unwrap_or_else(PoisonError::into_inner).next();
            let Some((index, item)) = next else {
                break;
            };
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(item)));
            done.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((index, result));
        }
    };
    let may_start = rasp_write::other_threads_have_workers();
    let has_threads = std::thread::scope(|scope| {
        let start = |_| std::thread::Builder::new().spawn_scoped(scope, run).ok();
        may_start && (0..workers).map_while(start).count() > 0
    });
    if !has_threads {
        run();
    }
    let mut done = done.into_inner().unwrap_or_else(PoisonError::into_inner);
    done.sort_unstable_by_key(|(index, _)| *index);
    done.into_iter().map(|(_, result)| result).collect()
}

const GIVES_UP_AFTER: usize = 8;

fn why_stopped(error: anyhow::Error) -> Result<String> {
    Ok(match error.downcast::<Crashed>() {
        Ok(crashed) => crashed.0,
        Err(error) => error.downcast::<crate::child::Stopped>()?.to_string(),
    })
}

fn argument(rel: &str) -> String {
    if rel.starts_with(['-', '@', '!', '~']) {
        format!("./{rel}")
    } else {
        rel.to_owned()
    }
}

fn cores() -> usize {
    std::thread::available_parallelism().map_or(1, std::num::NonZero::get)
}

#[derive(Default)]
struct Patience {
    is_any_done: AtomicBool,
    stops: AtomicUsize,
}

impl Patience {
    const fn new() -> Self {
        Self {
            is_any_done: AtomicBool::new(false),
            stops: AtomicUsize::new(0),
        }
    }

    fn note(&self, is_done: bool) {
        _ = self.is_any_done.fetch_or(is_done, Ordering::Relaxed);
    }

    fn stop(&self) {
        _ = self.stops.fetch_add(1, Ordering::Relaxed);
    }

    fn is_over(&self) -> bool {
        !self.is_any_done.load(Ordering::Relaxed)
            && self.stops.load(Ordering::Relaxed) >= GIVES_UP_AFTER
    }
}

struct Split<R> {
    tool: &'static str,
    run: R,
    patience: Patience,
    parts_after_a_timeout: usize,
}

impl<R: Fn(&[String]) -> Result<lint_cache::Linted> + Sync> Split<R> {
    const fn new(tool: &'static str, run: R) -> Self {
        Self {
            tool,
            run,
            patience: Patience::new(),
            parts_after_a_timeout: batches::PARTS,
        }
    }

    fn one_at_a_time_after_a_timeout(self) -> Self {
        Self {
            parts_after_a_timeout: usize::MAX,
            ..self
        }
    }

    fn lint(&self, rels: &[String]) -> Result<lint_cache::Linted> {
        let error = match (self.run)(rels) {
            Err(error) if ends_one_file(&error) => error,
            done => {
                self.patience.note(done.is_ok());
                return done;
            }
        };
        let mut linted = lint_cache::Linted::default();
        if let [rel] = rels {
            if error.is::<crate::child::Stopped>() {
                self.patience.stop();
            }
            linted.failed.push(FileFailure::new(self.tool, rel, &error));
            return Ok(linted);
        }
        let ran_out_of_time = error
            .downcast_ref::<crate::child::Stopped>()
            .is_some_and(crate::child::Stopped::ran_out_of_time);
        let parts = if ran_out_of_time {
            self.parts_after_a_timeout
        } else {
            batches::PARTS
        };
        let parts: Vec<&[String]> = rels.chunks(rels.len().div_ceil(parts)).collect();
        let runs = run_bounded(parts.clone(), cores().div_ceil(2), |part| {
            (!self.patience.is_over()).then(|| self.lint(part))
        });
        for (part, run) in parts.into_iter().zip(runs) {
            match unpanicked(self.tool, run.map(Option::transpose)) {
                Ok(Some(one)) => linted.append(one),
                Ok(None) => linted.failed.extend(
                    part.iter()
                        .map(|rel| FileFailure::new(self.tool, rel, &error)),
                ),
                Err(error) if error.is::<managed::NotInstalled>() => return Err(error),
                Err(error) => linted.fail(self.tool, &first_of(part), part, &error),
            }
        }
        Ok(linted)
    }
}

fn unpanicked<T>(tool: &str, run: std::thread::Result<Result<T>>) -> Result<T> {
    run.unwrap_or_else(|panic| {
        Err(anyhow::anyhow!(
            "{tool} panicked: {}",
            panic_message(panic.as_ref())
        ))
    })
}

struct Ran {
    name: String,
    rels: Vec<String>,
    linted: Result<lint_cache::Linted>,
}

impl Ran {
    fn new(rels: Vec<String>, linted: Result<lint_cache::Linted>) -> Self {
        Self {
            name: first_of(&rels),
            rels,
            linted,
        }
    }
}

fn gather(tool: &'static str, runs: impl IntoIterator<Item = Ran>) -> Result<lint_cache::Linted> {
    let mut done = Vec::new();
    let mut errors = Vec::new();
    for run in runs {
        match run.linted {
            Ok(one) => done.push(one),
            Err(error) if error.is::<managed::NotInstalled>() => return Err(error),
            Err(error) => errors.push((run.name, run.rels, error)),
        }
    }
    let is_any_done = !done.is_empty();
    let mut linted: lint_cache::Linted = done.into_iter().collect();
    let is_stopped = errors
        .iter()
        .any(|(_, _, error)| error.is::<crate::child::Stopped>());
    let reasons: BTreeSet<String> = errors
        .iter()
        .map(|(_, _, error)| format!("{error:#}"))
        .collect();
    if !is_any_done && !is_stopped && reasons.len() == 1 {
        return Err(errors.swap_remove(0).2);
    }
    let mut named = BTreeSet::new();
    for (name, rels, error) in errors {
        if named.contains(&name) {
            linted.unlinted.extend(rels);
        } else {
            linted.fail(tool, &name, &rels, &error);
            _ = named.insert(name);
        }
    }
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

fn lint_chunks(
    tool: &'static str,
    jobs: usize,
    chunks: Vec<Vec<String>>,
    check: impl Fn(&[String]) -> Result<Vec<Found>> + Sync,
) -> Result<lint_cache::Linted> {
    let runs = run_bounded(chunks.iter().collect(), jobs, |rels: &Vec<String>| {
        Split::new(tool, |rels: &[String]| {
            check(rels).map(lint_cache::Linted::from)
        })
        .lint(rels)
    });
    let runs = runs.into_iter().map(|run| unpanicked(tool, run));
    let runs: Vec<_> = runs.collect();
    gather(
        tool,
        chunks
            .into_iter()
            .zip(runs)
            .map(|(rels, linted)| Ran::new(rels, linted)),
    )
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
        Linter::Shellcheck => format!("{:?}", crate::child::Limits::per_file(1)),
        Linter::ClangTidy => format!("{:?}", config.lint.cpp),
        Linter::Java => format!("{:?}", config.lint.java),
        Linter::Actionlint => config
            .lint
            .actions
            .as_ref()
            .map_or_else(String::new, |own| format!("{own:?}")),
        Linter::Tflint => format!(
            "{:?} {:?}",
            config.lint.terraform,
            terraform::wanted(config)
        ),
        Linter::Buf => format!("{:?}", config.lint.protobuf),
        Linter::Rubocop => format!("{:?}", config.ruby),
        Linter::Yaml => yaml::Chosen::new(config).identity(),
        Linter::Markdown => markdown::Chosen::new(config).identity(),
        _ => String::new(),
    }
}

fn unread_setups(root: &Path, tree: &Tree, files: &[PathBuf]) -> Result<Vec<String>> {
    let mut parts: BTreeMap<String, (Arc<Home>, Vec<PathBuf>)> = BTreeMap::new();
    for Group { home, files } in tree.partition(files.to_vec())? {
        let settings = format!(
            "{:?} {}",
            home.config.lint.java,
            home.config.lint.actions.is_some()
        );
        let (_, all) = parts.entry(settings).or_insert_with(|| (home, Vec::new()));
        all.extend(files);
    }
    let mut warnings: Vec<String> = Vec::new();
    for (home, files) in parts.into_values() {
        let actions = home
            .config
            .lint
            .actions
            .as_ref()
            .and_then(|_| actions::no_longer_read(root, &files));
        let java = other_setups::unread_by_lint(root, &files, &home.config.lint.java);
        for warning in java.into_iter().chain(actions) {
            if !warnings.contains(&warning) {
                warnings.push(warning);
            }
        }
    }
    Ok(warnings)
}

fn run_linter(
    linter: Linter,
    root: &Path,
    config: &Config,
    files: &[PathBuf],
    options: LintOptions<'_>,
    track: bool,
) -> Result<lint_cache::Linted> {
    if linter == Linter::Lychee {
        return links::lint(root, files, &config.lint.links, options.online, track);
    }
    match linter {
        Linter::Shellcheck => shell::lint(root, files),
        Linter::Scripts => Ok(shell::embedded::lint(root, files)),
        Linter::Hadolint => docker::lint(root, files),
        Linter::Govet => Ok(golang::lint(root, files, options.online)),
        Linter::Tflint => {
            let wanted = terraform::wanted(config);
            terraform::lint(root, files, &config.lint.terraform, &wanted)
        }
        Linter::Ktlint => Ok(kotlin::lint(root, files)),
        Linter::Dart => dart::lint(root, files),
        Linter::Clippy => rust::lint(root, files, options.online),
        Linter::Buf => proto::lint(root, files, &config.lint.protobuf),
        Linter::Mago => php::lint(root, files),
        Linter::Rubocop => ruby::lint(root, files, config.ruby),
        Linter::Lychee
        | Linter::Actionlint
        | Linter::Java
        | Linter::SwiftFormat
        | Linter::Swiftlint => Ok(lint_cache::Linted::default()),
        Linter::ClangTidy => cfamily::lint(root, files, &config.lint.cpp, !options.fix),
        Linter::Yaml => Ok(yaml::lint(root, files, config)),
        Linter::Markdown => Ok(markdown::lint(root, files, config)),
        #[cfg(feature = "sql")]
        Linter::Sqruff => Ok(sql::lint(root, files)),
    }
}

fn linter_tools(
    linter: Linter,
    (root, config): (&Path, &Config),
    files: &[PathBuf],
    java_groups: Option<&[java::Group]>,
) -> Vec<&'static managed::Tool> {
    match linter {
        Linter::Shellcheck
            if !shell::SHELLCHECK.is_installed() && !shell::scripts(files).is_empty() =>
        {
            vec![&shell::SHELLCHECK]
        }
        Linter::Scripts
            if !shell::SHELLCHECK.is_installed() && shell::embedded::needs_shellcheck(files) =>
        {
            vec![&shell::SHELLCHECK]
        }
        Linter::Mago => vec![&php::MAGO],
        Linter::Lychee => vec![&links::LYCHEE],
        Linter::ClangTidy => vec![&cfamily::CLANG_TIDY],
        Linter::Java if jvm::available() => java_groups
            .unwrap_or_default()
            .iter()
            .filter_map(|group| group.tool(root, config.lint.java.engine))
            .collect(),
        _ => Vec::new(),
    }
}

#[derive(Default)]
struct FixerSettings<'a> {
    lenient_ruby: BTreeSet<PathBuf>,
    swift: swift::Layouts<'a>,
}

type Fixer<'a> = &'a dyn Fn(&Path, &[PathBuf]) -> Fixed;

fn without_kept(mut shares: Shares) -> Shares {
    for (_, files) in shares.values_mut() {
        let is_open: Vec<bool> = files
            .par_iter()
            .map(|file| {
                engine::read_bytes(file).is_none_or(|bytes| {
                    let text = String::from_utf8_lossy(&bytes);
                    crate::keep::of(file, &text, crate::keep::Change::Content).is_none()
                })
            })
            .collect();
        let mut is_open = is_open.into_iter();
        files.retain(|_| is_open.next().unwrap_or(true));
    }
    shares
}

fn fixes_on_its_own(path: &Path) -> bool {
    #[cfg(feature = "sql")]
    if linter(path) == Some(Linter::Sqruff) {
        return true;
    }
    matches!(
        linter(path),
        Some(
            Linter::Clippy
                | Linter::Swiftlint
                | Linter::Ktlint
                | Linter::Dart
                | Linter::Mago
                | Linter::Rubocop
        )
    )
}

fn is_kept(path: &Path) -> bool {
    let text = engine::read_bytes(path).and_then(engine::decode);
    text.is_some_and(|text| crate::keep::of(path, &text, crate::keep::Change::Content).is_some())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Asked {
    EveryFile,
    KeptFiles,
}

fn ask_fixer(
    root: &Path,
    found: &mut [Found],
    prefix: &str,
    of: Asked,
    ask: impl Fn(&Path, &[PathBuf]) -> Result<BTreeSet<(String, String)>>,
) {
    let paths: HashSet<&str> = found
        .iter()
        .filter(|item| item.has_fix && item.rule.starts_with(prefix))
        .map(|item| &*item.path)
        .collect();
    let asked: Vec<PathBuf> = paths
        .into_iter()
        .map(|rel| root.join(rel))
        .filter(|path| of == Asked::EveryFile || is_kept(path))
        .collect();
    if asked.is_empty() {
        return;
    }
    let Ok(made) = ask(root, &asked) else {
        return;
    };
    let asked: HashSet<String> = asked
        .iter()
        .map(|path| engine::relative(root, path))
        .collect();
    for item in found {
        if asked.contains(item.path.as_str()) && item.rule.starts_with(prefix) {
            item.has_fix &= made.contains(&(item.path.to_string(), item.rule.to_string()));
        }
    }
}

fn by_ruby_settings(
    files: &[PathBuf],
    lenient: &BTreeSet<PathBuf>,
) -> impl Iterator<Item = (Vec<PathBuf>, RubySettings)> {
    let (lenient, strict): (Vec<_>, Vec<_>) = files
        .iter()
        .cloned()
        .partition(|file| lenient.contains(file));
    [(strict, false), (lenient, true)]
        .into_iter()
        .filter(|(files, _)| !files.is_empty())
        .map(|(files, allow_unfollowed_settings)| {
            let settings = RubySettings {
                allow_unfollowed_settings,
            };
            (files, settings)
        })
}

fn ask_fixers(root: &Path, found: &mut [Found], of: Asked, of_fixers: &FixerSettings<'_>) {
    ask_fixer(root, found, "rubocop/", of, |root, files| {
        let mut made = BTreeSet::new();
        for (files, settings) in by_ruby_settings(files, &of_fixers.lenient_ruby) {
            made.extend(ruby::would_correct(root, &files, settings)?);
        }
        Ok(made)
    });
    ask_fixer(root, found, "swiftlint/", of, |root, files| {
        swift::would_correct(root, files, &of_fixers.swift)
    });
    ask_fixer(root, found, "dart/", of, dart::would_correct);
}

fn without_diff(
    root: &Path,
    found: &mut [Found],
    of_fixers: &FixerSettings<'_>,
) -> Vec<EngineFailure> {
    ask_fixers(root, found, Asked::EveryFile, of_fixers);
    let mut left: BTreeMap<Linter, BTreeSet<String>> = BTreeMap::new();
    for item in found {
        let path = root.join(&item.path);
        let is_fixed_by_its_tool = || item.has_fix && fixes_on_its_own(&path);
        if (!item.fixes.is_empty() || is_fixed_by_its_tool())
            && let Some(linter) = linter(&path)
        {
            _ = left
                .entry(linter)
                .or_default()
                .insert(item.path.to_string());
        }
    }
    for files in left.values_mut() {
        files.retain(|rel| !is_kept(&root.join(rel)));
    }
    left.into_iter()
        .filter(|(_, files)| !files.is_empty())
        .map(|(linter, files)| (linter, WithoutDiff(files).into()))
        .collect()
}

fn leave_out_excluded(root: &Path, files: &[PathBuf], found: &mut Vec<Found>) {
    let names: FxHashSet<&OsStr> = files.iter().map(|file| file.as_os_str()).collect();
    let mut known = HashMap::new();
    found.retain(|item| {
        item.rule == golang::COMPILE
            || item.rule == cfamily::COMPILE_ERROR
            || *known.entry(item.path.clone()).or_insert_with(|| {
                let path = root.join(&item.path);
                names.contains(path.as_os_str())
                    || !crate::skipped::is_excluded(&path)
                    || files.contains(&path)
            })
    });
}

fn keep_found(root: &Path, found: &mut [Found], fix: bool, of_fixers: &FixerSettings<'_>) {
    use crate::keep::{Change, of};

    if fix {
        ask_fixers(root, found, Asked::KeptFiles, of_fixers);
    }
    let could_change = |item: &Found| {
        !item.fixes.is_empty() || fix && item.has_fix && fixes_on_its_own(&root.join(&item.path))
    };
    let paths: HashSet<&str> = found
        .iter()
        .filter(|item| could_change(item))
        .map(|item| item.path.as_str())
        .collect();
    let known: HashMap<String, crate::keep::Keep> = paths
        .into_par_iter()
        .filter_map(|rel| {
            let path = root.join(rel);
            let bytes = engine::read_bytes(&path)?;
            let listed = of(&path, &String::from_utf8_lossy(&bytes), Change::Content);
            let keep = listed.or_else(|| {
                let is_foreign = !fixes_on_its_own(&path) && engine::decode(bytes).is_none();
                is_foreign.then_some(crate::keep::Keep::Foreign)
            })?;
            if fix {
                crate::keep::note_left(&path, keep);
            }
            Some((rel.to_owned(), keep))
        })
        .collect();
    for item in found {
        let keep = known.get(item.path.as_str()).copied();
        if let Some(keep) = keep
            && could_change(item)
        {
            item.fixes.clear();
            item.message = format!("{} ({})", item.message, keep.note()).into();
        }
    }
}

fn digests<'a>(files: impl ParallelIterator<Item = &'a PathBuf>) -> HashMap<PathBuf, u128> {
    files
        .filter_map(|file| {
            let bytes = rasp_write::read(file).ok()?;
            Some((file.clone(), XxHash3_128::oneshot(&bytes)))
        })
        .collect()
}

const WRITTEN_FIXES: &str = "lint fixes";

fn fixes_so_far(file: &Path, more: usize) -> usize {
    static COUNTS: Mutex<BTreeMap<PathBuf, usize>> = Mutex::new(BTreeMap::new());
    let mut counts = COUNTS.lock().unwrap_or_else(PoisonError::into_inner);
    let count = counts.get(file).copied().unwrap_or(0) + more;
    _ = counts.insert(file.to_path_buf(), count);
    drop(counts);
    count
}

fn is_counted_already(file: &Path) -> bool {
    written_fixes(file).is_some()
}

fn written_fixes(file: &Path) -> Option<usize> {
    rasp_crash::kept(WRITTEN_FIXES, file)?.parse().ok()
}

fn write_fixes(
    root: &Path,
    found: &mut [Found],
    before: &HashMap<PathBuf, u128>,
    unfixed: &mut Vec<EngineFailure>,
) -> HashMap<PathBuf, usize> {
    let mut edits: BTreeMap<Text, (usize, Vec<Fix>)> = BTreeMap::new();
    for item in found.iter_mut().filter(|item| !item.fixes.is_empty()) {
        let (problems, fixes) = edits.entry(item.path.clone()).or_default();
        *problems += 1;
        fixes.append(&mut item.fixes);
    }
    let mut unsaved = Vec::new();
    let mut updates = Vec::new();
    let mut counts: HashMap<PathBuf, usize> = HashMap::new();
    for (path, (problems, fixes)) in edits {
        let absolute = root.join(&path);
        let text = match rasp_write::read_to_string(&absolute) {
            Err(error) => {
                if error.kind() != std::io::ErrorKind::InvalidData {
                    unsaved.push((absolute, error));
                }
                continue;
            }
            Ok(text) => text,
        };
        let now = XxHash3_128::oneshot(text.as_bytes());
        let Some(known) = before.get(&absolute) else {
            continue;
        };
        if *known != now {
            unsaved.push((absolute, crate::write::changed()));
            continue;
        }
        if let Some(updated) = engine::apply_fixes(&text, fixes)
            && updated != text
        {
            let content = crate::keep::Change::Content;
            if let Some(keep) = crate::keep::refused(&absolute, &text, &updated, content) {
                crate::keep::note_left(&absolute, keep);
                continue;
            }
            updates.push((absolute.clone(), text, updated, problems));
            _ = counts.insert(absolute, problems);
        }
    }
    let writers = crate::write::writers();
    for (path, text, updated, count) in updates {
        let fixes = written_fixes(&path).unwrap_or(0) + fixes_so_far(&path, count);
        let saved = path.clone();
        writers.update_and(&path, text, updated, move || {
            rasp_crash::keep(WRITTEN_FIXES, &saved, fixes.to_string());
        });
    }
    let failed = writers.finish().into_iter();
    unsaved.extend(failed.map(|failed| (failed.path, failed.error)));
    for (path, error) in unsaved {
        _ = counts.remove(&path);
        let unsaved = engine::Unsaved::new(&path, error);
        unfixed.extend(linter(&path).map(|tool| (tool, unsaved.into())));
    }
    counts
}

fn add_new(outcome: &mut Outcome, mut written: HashMap<PathBuf, usize>, problems: usize) {
    written.retain(|path, _| !is_counted_already(path));
    let files = rasp_write::tally(&written).files;
    outcome.add_fixed(files, rasp_write::Tally { files, problems });
}

fn run_fixers(
    root: &Path,
    shares: &Shares,
    online: bool,
    of_fixers: &FixerSettings<'_>,
    unfixed: &mut Vec<EngineFailure>,
) -> (usize, usize, Vec<String>) {
    let fixers: &[(Linter, Fixer<'_>)] = &[
        #[cfg(feature = "sql")]
        (Linter::Sqruff, &sql::fix),
        (Linter::Clippy, &|root, files| {
            rust::fix(root, files, online)
        }),
        (Linter::Swiftlint, &|root, files| {
            swift::fix(root, files, &of_fixers.swift)
        }),
        (Linter::Ktlint, &kotlin::fix),
        (Linter::Dart, &|root, files| {
            let is_code = |file: &&PathBuf| file.extension().is_some_and(|ext| ext == "dart");
            let code: Vec<PathBuf> = files.iter().filter(is_code).cloned().collect();
            dart_fix::fix(root, &code)
        }),
        (Linter::Mago, &php::fix),
        (Linter::Rubocop, &|root, files| {
            let mut fixed = Fixed::default();
            for (files, settings) in by_ruby_settings(files, &of_fixers.lenient_ruby) {
                fixed.absorb(ruby::fix(root, &files, settings));
            }
            fixed
        }),
    ];
    let (mut fixed, mut problems) = (0, 0);
    let mut notes = Vec::new();
    for &(fixer, run) in fixers {
        let mut sources: Vec<PathBuf> = shares
            .iter()
            .filter(|((linter, _), _)| *linter == fixer)
            .flat_map(|(_, (_, files))| files.iter().cloned())
            .collect();
        if sources.is_empty() || missing::for_linter(fixer).is_some() {
            continue;
        }
        sources.sort();
        let section = format!("fixes of {fixer:?}");
        let (files, solved, said) = crate::crash::done(&section).unwrap_or_else(|| {
            let result = run(root, &sources);
            let before = sources
                .iter()
                .filter_map(|file| Some((file.clone(), problems_before(file)?)))
                .collect::<HashMap<_, _>>();
            let told = result.tally(before);
            let fixed = (told.files, told.problems, result.notes);
            if result.failures.is_empty() {
                crate::crash::finish(&section, &fixed);
            }
            unfixed.extend(result.failures.into_iter().map(|error| (fixer, error)));
            fixed
        });
        fixed += files;
        problems += solved;
        notes.extend::<Vec<String>>(said);
    }
    (fixed, problems, notes)
}

fn with_readable_names(root: &Path, mut files: Vec<PathBuf>) -> Vec<PathBuf> {
    files.retain(|file| {
        file.to_str().is_some()
            || takes_a_name(file)
                .filter(|linter| {
                    !linter.is_built_in()
                        && !matches!(
                            linter,
                            Linter::Java
                                | Linter::Ktlint
                                | Linter::Tflint
                                | Linter::Buf
                                | Linter::Swiftlint
                                | Linter::Rubocop
                                | Linter::Scripts
                                | Linter::Yaml
                        )
                })
                .is_none_or(|linter| readable(root, file, linter.tool()))
    });
    files
}

pub(crate) fn takes_a_name(file: &Path) -> Option<Linter> {
    linter(file).filter(|linter| linter.tool() != "sqruff")
}

pub(crate) fn readable(root: &Path, file: &Path, tool: impl std::fmt::Display) -> bool {
    let readable = file.strip_prefix(root).unwrap_or(file).to_str().is_some();
    if !readable {
        let reason = format!("{tool} cannot be given {}", crate::skipped::NAME_NOT_UTF8);
        crate::skipped::unread(file, &std::io::Error::other(reason));
    }
    readable
}

fn add_unfixed(unfixed: Vec<EngineFailure>, failures: &mut Vec<EngineFailure>) {
    let broken: Vec<(Linter, String)> = failures
        .iter()
        .map(|(linter, error)| (*linter, error.to_string()))
        .collect();
    for (linter, error) in unfixed {
        if error.is::<engine::Unsaved>() || error.is::<FileFailure>() || is_refused_fix(&error) {
            failures.push((linter, error));
            continue;
        }
        let is_told = broken.iter().any(|(broken, reason)| {
            *broken == linter && (linter != Linter::Rubocop || rubocop::tells(reason, &error))
        });
        if is_told && !error.is::<crate::child::Stopped>() {
            continue;
        }
        let error = if error.is::<managed::NotInstalled>() {
            error
        } else {
            anyhow::Error::new(FixFailure {
                tool: linter.runner(),
                reason: format!("{error:#}"),
            })
        };
        failures.push((linter, error));
    }
}

fn behind_hidden(plans: &Plans<'_>, behind: Vec<(Linter, Behind)>) -> Result<Vec<EngineFailure>> {
    let mut failures: Vec<EngineFailure> = Vec::new();
    for (linter, Behind { failure, rules }) in behind {
        let mut is_shown = false;
        for (rule, path) in rules {
            let (_, severity) = plans.settle(&rule.into(), &path, Severity::Error)?;
            is_shown |= severity != Severity::Off;
        }
        if !is_shown {
            failures.push((linter, failure.into()));
        }
    }
    Ok(failures)
}

const TEXTS_KEPT: usize = 256;

#[derive(Default)]
struct ShownLines {
    texts: BTreeMap<String, (String, LineIndex, BTreeMap<usize, Text>)>,
}

impl ShownLines {
    fn line(&mut self, root: &Path, path: &str, line: usize) -> Text {
        if self.texts.len() >= TEXTS_KEPT && !self.texts.contains_key(path) {
            self.texts.clear();
        }
        let (text, index, lines) = self.texts.entry(path.to_owned()).or_insert_with(|| {
            let text = rasp_write::own_utf8(&root.join(path)).unwrap_or_default();
            let index = LineIndex::new(&text);
            (text, index, BTreeMap::new())
        });
        lines
            .entry(line)
            .or_insert_with(|| crate::rules::shown_line(index.line_text(text, line)).into())
            .clone()
    }
}

pub(crate) fn add_to<T>(all: &mut Vec<T>, mut more: Vec<T>) {
    if all.capacity() == 0 {
        *all = more;
    } else {
        all.append(&mut more);
    }
}

fn to_diagnostics(
    plans: &Plans<'_>,
    root: &Path,
    found: Vec<Found>,
    stopped: &BTreeSet<Place>,
) -> Result<Vec<Diagnostic>> {
    let mut shown = ShownLines::default();
    let mut shown_as = |item: Found| {
        let is_unparsed = item.is_unparsed() || stopped.contains(&item.place());
        let (rule, severity) = plans.settle(&item.rule, &item.path, item.severity)?;
        let severity = if is_unparsed { item.severity } else { severity };
        if severity == Severity::Off {
            return Ok(None);
        }
        let diagnostic = Diagnostic {
            source: Some(shown.line(root, &item.path, item.line)),
            rule,
            severity,
            path: item.path,
            line: item.line,
            column: item.column,
            end_line: item.end_line,
            end_column: item.end_column,
            message: item.message,
            fixable: !item.fixes.is_empty(),
            unsafe_fix: false,
        };
        crate::lsp::details::record(&diagnostic, || Detail::default().with_fix(item.fixes, true));
        Ok(Some(diagnostic))
    };
    let mut diagnostics = found
        .into_iter()
        .filter_map(|item| shown_as(item).transpose())
        .collect::<Result<Vec<Diagnostic>>>()?;
    diagnostics.shrink_to_fit();
    diagnostics.sort();
    Ok(diagnostics)
}

fn lenient_ruby(root: &Path, tree: &Tree, files: &[PathBuf]) -> Result<BTreeSet<PathBuf>> {
    let mut lenient = BTreeSet::new();
    for path in files {
        if linter(path) == Some(Linter::Rubocop) {
            let home = tree.home(path.parent().unwrap_or(root))?;
            if home.config.ruby.allow_unfollowed_settings {
                _ = lenient.insert(path.clone());
            }
        }
    }
    Ok(lenient)
}

fn add_written_fixes(files: &[PathBuf], outcome: &mut Outcome) {
    let written: HashMap<PathBuf, usize> = files
        .iter()
        .filter_map(|file| Some((file.clone(), written_fixes(file)?)))
        .collect();
    if !written.is_empty() {
        let told = rasp_write::tally(&written);
        outcome.add_fixed(told.files, told);
    }
}

fn told_once(failures: &mut Vec<EngineFailure>) -> Vec<ToolFailure> {
    let mut reported = BTreeSet::new();
    failures.retain(|(_, error)| {
        error.downcast_ref::<managed::NotInstalled>().is_none()
            || reported.insert(format!("{error:#}"))
    });
    failures
        .iter()
        .map(|(linter, error)| ToolFailure::new(linter.runner(), error))
        .collect()
}

fn keep_locals_of_a_rule_that_is_off(found: &mut [Found], is_on: impl Fn(&Found) -> bool) {
    for item in found {
        if !item.fixes.is_empty() && item.rule.starts_with("tflint/") && !is_on(item) {
            item.fixes.clear();
        }
    }
}

fn remove_unused_locals(
    root: &Path,
    wanted: &Shares,
    is_on: impl Fn(&Found) -> bool + Copy,
    outcome: &mut Outcome,
    unfixed: &mut Vec<EngineFailure>,
) {
    for (_, (home, files)) in wanted.iter().filter(|((of, _), _)| *of == Linter::Tflint) {
        let options = &home.config.lint.terraform;
        let (files, problems) = terraform::fix(root, files, options, is_on, unfixed);
        add_new(outcome, files, problems);
    }
}

impl Outcome {
    fn count_files(
        &mut self,
        root: &Path,
        files: &[PathBuf],
        mut skipped: Vec<Skipped>,
        mut unlinted: BTreeSet<String>,
    ) {
        skipped.sort();
        skipped.dedup_by(|left, right| left.path == right.path);
        for file in &skipped {
            _ = unlinted.remove(&file.path);
        }
        let selected: BTreeSet<String> = files
            .iter()
            .filter(|file| linter(file).is_some())
            .map(|file| engine::relative(root, file))
            .collect();
        self.files_failed = unlinted.intersection(&selected).count();
        self.files_checked = selected.len().saturating_sub(
            skipped.len() + self.files_failed + crate::skipped::unread_files(root, &skipped),
        );
        skipped.extend(crate::skipped::reported(root));
        skipped.sort();
        skipped.dedup_by(|left, right| left.path == right.path);
        self.skipped = skipped;
    }
}

pub(crate) fn lint(
    root: &Path,
    tree: &Tree,
    files: &[PathBuf],
    options: LintOptions<'_>,
) -> Result<(Outcome, Vec<EngineFailure>, Vec<String>)> {
    let (fix, started) = (options.fix, Instant::now());
    rasp_write::expect(rasp_write::Work::Lint);
    rasp_write::start_workers(None)?;
    let plans = Plans::new(root, tree);
    #[cfg(feature = "sql")]
    let (off, files) = sql::turned_off(&plans, files)?;
    #[cfg(not(feature = "sql"))]
    let (off, files) = (Vec::new(), files.to_vec());
    let mut files = with_readable_names(root, in_scope(root, files, false, None)?);
    files.extend(off);
    let files = &files;
    let lintable = Lintable::new(&plans, files)?;
    let wanted = if fix {
        without_kept(lintable.shares.clone())
    } else {
        Shares::new()
    };
    let mut outcome = Outcome::default();
    let mut unfixed = Vec::new();
    let mut warnings = Vec::new();
    let is_on = |item: &Found| {
        let level = plans.settle(&item.rule, &item.path, item.severity);
        level.is_ok_and(|(_, level)| level != Severity::Off)
    };
    let (mut files_of_fixers, mut problems_of_fixers) = (0, 0);
    let of_fixers = FixerSettings {
        lenient_ruby: if fix || options.diff {
            lenient_ruby(root, tree, files)?
        } else {
            BTreeSet::new()
        },
        swift: swift::Layouts::of(tree),
    };
    if fix {
        (files_of_fixers, problems_of_fixers, warnings) =
            run_fixers(root, &wanted, options.online, &of_fixers, &mut unfixed);
        add_written_fixes(files, &mut outcome);
        remove_unused_locals(root, &wanted, is_on, &mut outcome, &mut unfixed);
    }
    let (jobs, jobs_warning) = lint_jobs(
        std::env::var("RASP_LINT_JOBS").ok().as_deref(),
        std::thread::available_parallelism().map_or(1, std::num::NonZero::get),
    );
    let before = digests(wanted.par_iter().flat_map(|(_, (_, files))| files));
    let mut collected = collect(root, &lintable, options, jobs);
    leave_out_excluded(root, files, &mut collected.found);
    keep_found(root, &mut collected.found, fix, &of_fixers);
    if fix {
        keep_locals_of_a_rule_that_is_off(&mut collected.found, is_on);
        let written = write_fixes(root, &mut collected.found, &before, &mut unfixed);
        let problems = rasp_write::tally(&written).problems;
        add_new(&mut outcome, written, problems);
        if files_of_fixers > 0 {
            outcome.files_fixed += files_of_fixers;
            outcome.fixes_applied += problems_of_fixers;
        }
        if outcome.files_fixed > 0 {
            take_notes().for_each(drop);
            collected = collect(root, &lintable, options, jobs);
            leave_out_excluded(root, files, &mut collected.found);
            keep_found(root, &mut collected.found, fix, &of_fixers);
        }
    }
    if options.diff {
        let undiffed = without_diff(root, &mut collected.found, &of_fixers);
        collected.failures.extend(undiffed);
    }
    collected.compare(&plans, files, options)?;
    let Collected {
        mut found,
        mut failures,
        mut skipped,
        unlinted,
        behind,
        stopped,
    } = collected;
    failures.extend(behind_hidden(&plans, behind)?);
    add_unfixed(unfixed, &mut failures);
    warnings.extend(dart::uninstalled_rules(root, &mut found, |path| {
        plans.uninstalled(path)
    }));
    let unchecked = unchecked::take(&mut found, |rule, path| {
        let placed = plans.place(&root.join(path)).ok()?;
        placed.plan.set_level(rule, &placed.rel)
    });
    crate::lsp::details::notes(&unchecked);
    outcome.diagnostics = to_diagnostics(&plans, root, found, &stopped)?;
    yaml::leave_to_actionlint(&mut outcome.diagnostics);
    skipped.extend(lintable.turned_off);
    outcome.count_files(root, files, skipped, unlinted);
    outcome.duration = started.elapsed();
    outcome.failed = told_once(&mut failures);
    if outcome.skipped.iter().any(Skipped::waits) {
        crate::skipped::tell_that_it_waits();
    }
    warnings.extend(unchecked);
    warnings.extend(ruby::take_notes());
    warnings.extend(cfamily::missing_headers(
        root,
        |path| Some(plans.place(&root.join(path)).ok()?.home),
        files,
        &outcome.diagnostics,
    ));
    warnings.extend(unread_setups(root, tree, files)?);
    warnings.extend(java_rules::take_notes());
    warnings.extend(jobs_warning);
    warnings.extend(replaced_tools(files));
    warnings.extend(take_notes());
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
        tools: &[&shell::SHELLCHECK],
    },
    Ecosystem {
        name: "dockerfile",
        tools: &[&shell::SHELLCHECK],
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
        tools: &[&shell::SHELLCHECK],
    },
];

fn ecosystem(path: &Path) -> Option<&'static str> {
    let linter = linter(path).filter(|linter| !matches!(linter, Linter::Scripts | Linter::Yaml));
    linter.map(|linter| match linter {
        Linter::Shellcheck | Linter::Scripts => "shell",
        Linter::Hadolint => "dockerfile",
        Linter::Actionlint => "github-actions",
        Linter::Govet => "go",
        Linter::Swiftlint | Linter::SwiftFormat => "swift",
        Linter::Ktlint => "kotlin",
        Linter::Dart => "dart",
        Linter::Clippy => "rust",
        Linter::Buf => "protobuf",
        Linter::Mago => "php",
        Linter::Rubocop => "ruby",
        Linter::Lychee | Linter::Markdown => "markdown",
        Linter::ClangTidy => "c-family",
        Linter::Java => "java",
        Linter::Tflint => "terraform",
        Linter::Yaml => "yaml",
        #[cfg(feature = "sql")]
        Linter::Sqruff => "sql",
    })
}

const TOOLCHAINS: &[(&str, &str)] = &[
    (
        "go",
        "gofmt built into rasp, go vet and go mod tidy from your Go toolchain",
    ),
    ("swift", "swift-format and SwiftLint, rewritten in rasp"),
    ("kotlin", "the ktlint rules, compiled into rasp"),
    ("dart", "dart analyze from your Dart SDK"),
    ("rust", "cargo clippy from your Rust toolchain"),
    ("ruby", "RuboCop's cops, compiled into rasp"),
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

pub(crate) fn every_file(folders: &[PathBuf]) -> Vec<PathBuf> {
    const MOST_WALKERS: usize = 12;
    let one_by_one = || {
        let mut files: Vec<PathBuf> = walk(folders).collect();
        files.sort_unstable();
        files
    };
    if rasp_write::can_start(MOST_WALKERS).is_err() {
        return one_by_one();
    }
    let Some(mut builder) = walk_builder(folders) else {
        return Vec::new();
    };
    _ = builder
        .hidden(false)
        .filter_entry(|entry| entry.file_name() != ".git");
    let (sender, entries) = std::sync::mpsc::channel();
    builder.build_parallel().run(|| {
        let sender = sender.clone();
        Box::new(move |entry| {
            drop(sender.send(entry.map(rasp_grep::ignore::DirEntry::into_path)));
            rasp_grep::ignore::WalkState::Continue
        })
    });
    drop(sender);
    let mut files = Vec::new();
    let mut errors = Vec::new();
    for entry in entries {
        match entry {
            Ok(file) => files.push(file),
            Err(error) => errors.push(error),
        }
    }
    if errors.iter().any(|error| error.refusal().is_some()) {
        return one_by_one();
    }
    errors.sort_by_cached_key(ToString::to_string);
    for error in errors {
        crate::skipped::walk_error(&crate::skipped::of_our_walk(error));
    }
    files.sort_unstable();
    files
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

fn walk_builder(dirs: &[PathBuf]) -> Option<rasp_grep::ignore::WalkBuilder> {
    let (first, rest) = dirs.split_first()?;
    let mut builder = rasp_grep::ignore::WalkBuilder::new(first);
    for dir in rest {
        _ = builder.add(dir);
    }
    Some(builder)
}

pub(crate) fn workflows(roots: &[PathBuf]) -> impl Iterator<Item = PathBuf> {
    paths(roots, |builder| {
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
    .filter(|path| actions::is_workflow(path))
}

pub(crate) fn paths(
    roots: &[PathBuf],
    configure: impl FnOnce(&mut rasp_grep::ignore::WalkBuilder),
) -> impl Iterator<Item = PathBuf> {
    let (files, dirs): (Vec<PathBuf>, Vec<PathBuf>) = roots
        .iter()
        .cloned()
        .partition(|root| crate::look::is_file(root));
    let walked = walk_builder(&dirs).map_or_default(|mut builder| {
        configure(&mut builder);
        crate::skipped::walked(&builder)
    });
    files.into_iter().chain(
        walked
            .into_iter()
            .map(rasp_grep::ignore::DirEntry::into_path),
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

fn suggest(root: &Path, out: &mut impl std::io::Write) -> Result<()> {
    if let Ok(web) = crate::config::load(root, None).map(|loaded| loaded.config.audit.web)
        && web.dir.is_none()
        && web.urls.is_empty()
        && web.urls_from.is_empty()
        && let Some(text) = crate::audit::suggest::suggestion(root)
    {
        write!(out, "{text}")?;
    }
    if let Some(text) = crate::deploy::suggest::advice(root) {
        write!(out, "{text}")?;
    }
    Ok(())
}

fn is_off(
    config: &Config,
    plan: &Plan,
    formatter: Option<Formatter>,
    linter: Option<Linter>,
) -> bool {
    (formatter.is_some() || linter.is_some())
        && formatter.is_none_or(|formatter| config.fmt.off.contains(&formatter))
        && linter.is_none_or(|linter| plan.is_off_everywhere(linter.families(config)))
}

fn uses(ecosystem: &str) -> (Option<Formatter>, Option<Linter>) {
    match ecosystem {
        "swift" => (Some(Formatter::SwiftFormat), Some(Linter::Swiftlint)),
        "kotlin" => (Some(Formatter::Ktlint), Some(Linter::Ktlint)),
        "dart" => (Some(Formatter::Dart), Some(Linter::Dart)),
        "rust" => (None, Some(Linter::Clippy)),
        "ruby" => (Some(Formatter::Rubocop), Some(Linter::Rubocop)),
        "go" => (Some(Formatter::Gofmt), Some(Linter::Govet)),
        "java" => (Some(Formatter::Java), Some(Linter::Java)),
        _ => (None, None),
    }
}

fn is_tool_off(config: &Config, plan: &Plan, ecosystem: &str, tool: &'static str) -> bool {
    if ecosystem == "github-actions" && tool == shell::SHELLCHECK.name {
        return !plan.may_report(actions::SHELLCHECK_RULE)
            || (plan.is_off_everywhere(&[tool]) && !plan.sets(actions::SHELLCHECK_RULE));
    }
    if ecosystem == "dockerfile" && tool == shell::SHELLCHECK.name {
        return is_off(config, plan, None, Some(Linter::Hadolint));
    }
    let formatter = serde_json::from_value(tool.into()).ok();
    let linter = Linter::ALL
        .iter()
        .find(|linter| linter.tool() == tool || linter.families(config).contains(&tool));
    is_off(config, plan, formatter, linter.copied())
}

pub(crate) fn init(root: &Path, home: &Home) -> Result<ExitCode> {
    let found = detect(root);
    let config = &home.config;
    let plan = Plan::new(home, &[])?;
    let mut out = std::io::stdout().lock();
    if found.is_empty() {
        writeln!(
            out,
            "no ecosystem here needs an external tool; run `rasp init --agents` to wire coding agents or `rasp init --ci github` to add a CI workflow"
        )?;
        crate::first_look::print(root, false, &mut out)?;
        suggest(root, &mut out)?;
        crate::footer::say("Looked for ecosystems");
        return Ok(ExitCode::SUCCESS);
    }
    crate::footer::say(format!(
        "Set up {}",
        crate::style::plural(found.len(), "ecosystem")
    ));
    for (name, uses) in TOOLCHAINS.iter().filter(|(name, _)| found.contains(name)) {
        let (formatter, linter) = self::uses(name);
        if is_off(config, &plan, formatter, linter) {
            writeln!(out, "{name}: turned off in your config")?;
            continue;
        }
        let needs_program = match *name {
            "go" | "dart" => !is_off(config, &plan, None, linter),
            "java" => java::needs_java(root, &config.lint.java),
            _ => true,
        };
        match missing::for_ecosystem(name).filter(|_| needs_program) {
            Some(needed) => writeln!(
                out,
                "{name}: needs {}; {} is not installed: {}",
                if *name == "java" {
                    "your Java to run Checkstyle or PMD"
                } else {
                    uses
                },
                needed.name,
                needed.install
            )?,
            None => writeln!(out, "{name}: uses {uses}")?,
        }
    }
    let tools = ECOSYSTEMS.iter().filter(|eco| found.contains(&eco.name));
    let wanted = |eco: &'static Ecosystem| {
        let (config, plan) = (config, &plan);
        eco.tools
            .iter()
            .copied()
            .filter(move |tool| tool.native() && !is_tool_off(config, plan, eco.name, tool.name))
    };
    let is_java = found.contains(&"java") && !is_off(config, &plan, None, Some(Linter::Java));
    let official = is_java
        .then(|| java::linter_tool(root, &config.lint.java))
        .flatten();
    let wanted: Vec<(&str, &'static managed::Tool)> = tools
        .flat_map(|eco| wanted(eco).map(move |tool| (eco.name, tool)))
        .chain(official.map(|tool| ("java", tool)))
        .collect();
    managed::prefetch(wanted.iter().map(|(_, tool)| *tool));
    let mut missing = BTreeSet::new();
    for (ecosystem, tool) in wanted {
        match tool.binary() {
            Ok(path) => writeln!(
                out,
                "{ecosystem}: {} {} at {}",
                tool.name,
                tool.version,
                path.display()
            )?,
            Err(error) => {
                _ = missing.insert(tool.env);
                writeln!(out, "{ecosystem}: {}", tool.why_missing(&error))?;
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
    suggest(root, &mut out)?;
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

    #[test]
    fn a_tool_that_stops_on_every_file_is_not_run_for_each_of_them() {
        let alone = AtomicUsize::new(0);
        let linted = super::Split::new("tool", |rels: &[String]| {
            _ = alone.fetch_add(usize::from(rels.len() == 1), Ordering::Relaxed);
            Err(stopped())
        })
        .lint(&names(100))
        .unwrap();
        let levels = 3;
        let at_once = super::cores().div_ceil(2).pow(levels);
        assert!(alone.load(Ordering::Relaxed) < super::GIVES_UP_AFTER + at_once);
        let named: Vec<&str> = linted
            .failed
            .iter()
            .map(|file| file.path.as_str())
            .collect();
        assert_eq!(named, names(100));
    }

    #[test]
    fn every_file_is_tried_when_the_tool_works_on_one() {
        let alone = AtomicUsize::new(0);
        let split = super::Split::new("tool", |rels: &[String]| {
            _ = alone.fetch_add(usize::from(rels.len() == 1), Ordering::Relaxed);
            match rels {
                [rel] if rel == "000" => Ok(super::lint_cache::Linted::default()),
                _ => Err(stopped()),
            }
        });
        assert_eq!(split.lint(&names(1)).unwrap().failed.len(), 0);
        let linted = split.lint(&names(40).split_off(1)).unwrap();
        assert_eq!(alone.load(Ordering::Relaxed), 40);
        assert_eq!(linted.failed.len(), 39);
    }

    #[test]
    fn a_fix_counts_once_for_every_file_and_text() {
        let dir = tempfile::tempdir().unwrap();
        let place = |name: &str| dir.path().join(name);
        std::fs::write(place("a"), "one").unwrap();
        std::fs::hard_link(place("a"), place("b")).unwrap();
        std::fs::write(place("c"), "one").unwrap();
        let count = |saves: &[(&str, &str, &str)], earlier: &[&str]| {
            let mut all = super::Fixed::default();
            for (name, before, after) in saves {
                let mut fixed = super::Fixed::default();
                fixed.save([super::Corrected {
                    path: place(name),
                    before: before.as_bytes().to_vec(),
                    after: after.as_bytes().to_vec(),
                    problems: 2,
                }]);
                assert!(fixed.failures.is_empty(), "{name}: {before}");
                all.absorb(fixed);
            }
            let told = all.tally(earlier.iter().map(|name| (place(name), 5)).collect());
            (told.files, told.problems)
        };
        assert_eq!(
            count(&[("a", "one", "two"), ("b", "one", "two")], &[]),
            (1, 2)
        );
        assert_eq!(
            count(&[("a", "two", "one"), ("c", "one", "two")], &[]),
            (2, 4)
        );
        assert_eq!(
            count(&[("a", "one", "two"), ("b", "two", "ten")], &[]),
            (1, 4)
        );
        assert_eq!(count(&[("b", "ten", "one")], &["a"]), (1, 7));
        assert_eq!(count(&[("b", "one", "two")], &["c"]), (2, 7));
        assert_eq!(count(&[], &[]), (0, 0));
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
        assert!(last.is::<crate::child::Stopped>(), "{last:#}");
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
            let error = anyhow::anyhow!("no network").context(missing);
            super::Ran::new(vec![name], Err(error))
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
            super::Ran::new(names(1), Ok(super::lint_cache::Linted::default())),
            super::Ran::new(
                vec!["b".to_owned()],
                Err(anyhow::anyhow!("no network").context(missing)),
            ),
        ];
        let error = super::gather("mago", runs).map(|_| ()).unwrap_err();
        assert!(error.is::<super::managed::NotInstalled>(), "{error:#}");
    }

    #[test]
    fn many_findings_take_no_more_room_than_they_need() {
        use super::{BTreeSet, Found, Plans, Severity, ShownLines, TEXTS_KEPT, to_diagnostics};

        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let files = TEXTS_KEPT + 9;
        for number in 0..files {
            std::fs::write(root.join(format!("{number}.md")), format!("# {number}\n")).unwrap();
        }
        let tree = crate::config::Tree::new(&root, None).unwrap();
        let found: Vec<Found> = (0..files)
            .map(|number| Found {
                rule: "a/b".into(),
                severity: Severity::Warn,
                path: format!("{number}.md").into(),
                line: 1,
                column: 1,
                end_line: 1,
                end_column: 1,
                message: "a".into(),
                has_fix: false,
                fixes: Vec::new(),
            })
            .collect();
        let diagnostics =
            to_diagnostics(&Plans::new(&root, &tree), &root, found, &BTreeSet::new()).unwrap();
        assert_eq!((diagnostics.len(), diagnostics.capacity()), (files, files));
        for told in &diagnostics {
            let number = told.path.trim_end_matches(".md");
            assert_eq!(told.source, Some(format!("# {number}").into()));
        }

        let mut shown = ShownLines::default();
        for number in (0..files).chain(0..files) {
            let line = shown.line(&root, &format!("{number}.md"), 1);
            assert_eq!(line, format!("# {number}"));
            assert!(shown.texts.len() <= TEXTS_KEPT);
        }
    }

    #[test]
    fn only_a_finding_with_a_fix_names_the_kind_of_file() {
        use super::{Fix, Found, Severity, keep_found};

        let dir = tempfile::tempdir().unwrap();
        let header = "This file was generated by gen.py. Do not edit.";
        let write = |name: &str, bytes: &[u8]| std::fs::write(dir.path().join(name), bytes);
        write("a.php", format!("<?php\n// {header}\n").as_bytes()).unwrap();
        write("a.sh", b"#!/bin/sh\necho '\xe9'\n").unwrap();
        let finding = |path: &str, has_fix: bool, has_edit: bool| Found {
            rule: "a/b".into(),
            severity: Severity::Warn,
            path: path.into(),
            line: 1,
            column: 1,
            end_line: 1,
            end_column: 1,
            message: "a".into(),
            has_fix,
            fixes: if has_edit {
                vec![Fix {
                    start: 0,
                    end: 1,
                    replacement: String::new(),
                }]
            } else {
                Vec::new()
            },
        };
        let mut found = [
            finding("a.php", true, false),
            finding("a.php", false, false),
            finding("a.sh", false, true),
            finding("a.sh", false, false),
        ];
        keep_found(
            dir.path(),
            &mut found,
            true,
            &super::FixerSettings::default(),
        );
        let said = found.each_ref().map(|item| item.message.as_str());
        let [generated, plain, foreign, unfixable] = said;
        assert_eq!(generated, "a (not fixed: a generated file)");
        assert_eq!(
            foreign,
            "a (not fixed: a file in another encoding than UTF-8)"
        );
        assert_eq!((plain, unfixable), ("a", "a"));
        assert!(found.iter().all(|item| item.fixes.is_empty()));
    }

    #[test]
    fn a_wrapped_line_of_signs_is_not_lost() {
        use crate::lang::Lang;

        let source = "// a  b\n//   ---------   ------   ---\nfn a( ) {}\n";
        let keeps = |after: &str| super::keeps_comments(Lang::Rust, source, after).is_ok();
        assert!(keeps("// a b\n// ---------\n// ------ ---\nfn a() {}\n"));
        assert!(!keeps("// a b\n// ---------\nfn a() {}\n"));
        assert!(!keeps("// a b\nfn a() {}\n"));
    }

    #[test]
    fn code_that_becomes_a_part_of_a_comment_is_found() {
        use crate::lang::Lang;
        let found = |lang, before, after| super::keeps_code_out_of_comments(lang, before, after);
        for (before, after) in [
            ("fun a(): B // c\n= d(e)\n", "fun a(): B // c = d(e)\n"),
            ("a(): B //\n= 1\n", "a(): B // = 1\n"),
            ("a: B<C// d\n<E>>\n", "a: B<\n  C, // d<E>,\n>\n"),
            (
                "a // \u{e9}\n(b)\n// \u{e9}\u{e9}\n",
                "a // \u{e9} (b)\n// \u{e9}\u{e9}\n",
            ),
        ] {
            assert!(found(Lang::Kotlin, before, after).is_err(), "{before}");
        }
        for (lang, before, after) in [
            (Lang::Kotlin, "a //b c\nd\n", "a // b c\nd\n"),
            (Lang::Kotlin, "//\na() // b\n", "a() // b\n//\n"),
            (
                Lang::Java,
                "//\n// a b c\nb c();\n",
                "//\n// a\n// b c\nb c();\n",
            ),
            (
                Lang::Java,
                "// a\n// b\nb();\nb();\n",
                "// a b\nb();\nb();\n",
            ),
            (Lang::Php, "# a\n#\nb();\n", "// a\n//\nb();\n"),
        ] {
            assert!(found(lang, before, after).is_ok(), "{before}");
        }
        let long = format!("//\n{}", "// a b\nc();\n".repeat(100_000));
        let wrapped = long.replace("a b", "a\n// b");
        found(Lang::Java, &long, &wrapped).unwrap();
        let many = (0..100_000).fold(String::new(), |text, n| text + "//" + &n.to_string() + "\n");
        let apart = many.replace("//", "// x");
        found(Lang::Java, &many, &apart).unwrap();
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
            let started = std::time::Instant::now();
            while peak.load(Ordering::SeqCst) < 2 && started.elapsed().as_secs() < 60 {
                std::thread::yield_now();
            }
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
