mod entered;
mod path_order;
pub(crate) mod tracked;
mod walk;

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::OsStr;
#[cfg(unix)]
use std::ffi::OsString;
use std::ops::Range;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anyhow::Result;
use globset::GlobSet;
use rasp_grep::ignore::gitignore::Gitignore;
use rayon::prelude::*;
use regex::Regex;
use rustc_hash::FxHashMap;

use crate::cache::{self, FileState, ResultCache};
use crate::config::{self, Config, Group, Home, RuleSetting, Tree};
use crate::diagnostic::{Diagnostic, Finding, Fix, LineIndex, Severity};
pub(crate) use crate::jvm_package::is_jvm_package;
use crate::keep::Change;
use crate::lang::Lang;
use crate::lsp::details::Detail;
use crate::rules::by_language::{CSS_SYNTAX, HTML_SYNTAX, JSON_SYNTAX, Outcome as Seen};
use crate::rules::{self, CATALOG, CUSTOM, FileCtx, Options};
use crate::skipped::Skipped;
use crate::tools::FixFailure;
use crate::write::Linked;
pub(crate) use tracked::behind_ignores as tracked_behind_ignores;
#[cfg(unix)]
pub(crate) use tracked::{forget as forget_index, index_file, indexes_of};
pub(crate) use walk::Unseen;
use walk::{Ignored, PassesBy, Walk};

pub(crate) const DEFAULT_EXCLUDES: &[&str] = &[
    "node_modules",
    "target",
    "dist",
    "build",
    "out",
    ".next",
    ".nuxt",
    ".svelte-kit",
    ".turbo",
    ".vercel",
    ".output",
    "coverage",
    "__pycache__",
    ".venv",
    "venv",
    "site-packages",
    ".mypy_cache",
    ".ruff_cache",
    ".pytest_cache",
    ".tox",
    ".git",
    ".terraform",
    ".gradle",
    "Pods",
    ".expo",
    ".astro",
    ".cache",
    ".parcel-cache",
    "storybook-static",
    "bower_components",
];

pub(crate) const VENDORED: &[&str] = &[
    "vendor",
    "Vendor",
    "external",
    "thirdparty",
    "third_party",
    "third-party",
    "thirdParty",
    "third_Party",
    "third-Party",
    "Thirdparty",
    "Third_party",
    "Third-party",
    "ThirdParty",
    "Third_Party",
    "Third-Party",
    "3rdparty",
    "3rd_party",
    "3rd-party",
    "3rdParty",
    "3rd_Party",
    "3rd-Party",
];

pub(crate) const SKIPPED_NAMES: &[&str] = &[
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lock",
    "bun.lockb",
    "Cargo.lock",
    "poetry.lock",
    "uv.lock",
    "Pipfile.lock",
    "go.sum",
    "composer.lock",
    "Gemfile.lock",
    "flake.lock",
    ".terraform.lock.hcl",
    "npm-shrinkwrap.json",
];

const BINARY_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "avif", "ico", "bmp", "tiff", "psd", "pdf", "zip", "gz",
    "tgz", "bz2", "xz", "7z", "rar", "jar", "war", "woff", "woff2", "ttf", "otf", "eot", "mp3",
    "mp4", "mov", "webm", "wav", "ogg", "flac", "exe", "dll", "so", "dylib", "a", "o", "class",
    "pyc", "wasm", "bin", "dat", "db", "sqlite", "sqlite3", "parquet", "avro", "npy", "pkl", "pt",
    "onnx", "glb", "gltf", "fbx", "blend", "heic", "mkv", "lockb", "snap", "keystore",
];

const ENCRYPTED_EXTENSIONS: &[&str] = &["enc", "encrypted", "gpg", "pgp", "age"];

#[derive(Debug)]
pub(crate) struct Request<'a> {
    pub(crate) root: &'a Path,
    pub(crate) tree: &'a Tree,
    pub(crate) paths: Vec<PathBuf>,
    pub(crate) only: Option<HashSet<PathBuf>>,
    pub(crate) fix: bool,
    pub(crate) rule_filter: Vec<String>,
    pub(crate) walked: Option<&'a Walked>,
}

impl Request<'_> {
    pub(crate) fn within(&self) -> Option<Vec<PathBuf>> {
        let within: Vec<PathBuf> = self.only.iter().flatten().cloned().collect();
        (self.only.is_none() || !within.is_empty()).then_some(within)
    }
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct Outcome {
    pub(crate) diagnostics: Vec<Diagnostic>,
    pub(crate) files_checked: usize,
    #[serde(default)]
    pub(crate) files_failed: usize,
    pub(crate) files_fixed: usize,
    pub(crate) fixes_applied: usize,
    pub(crate) duration: Duration,
    #[serde(default)]
    pub(crate) notes: Vec<String>,
    #[serde(default)]
    pub(crate) failed: Vec<ToolFailure>,
    #[serde(default)]
    pub(crate) skipped: Vec<Skipped>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Problem {
    NotInstalled,
    Missing,
    Failed,
    FileFailed,
    Unread,
    RulesLeftOut,
    SetupUnused,
    ScriptsUnread,
    Unformatted,
    FixFailed,
    Unsaved,
    WithoutDiff,
}

#[derive(Debug)]
pub(crate) struct Unsaved {
    path: PathBuf,
    reason: std::io::Error,
}

impl Unsaved {
    pub(crate) fn new(path: &Path, reason: std::io::Error) -> Self {
        Self {
            path: path.to_path_buf(),
            reason,
        }
    }
}

impl std::fmt::Display for Unsaved {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "cannot write {}: {}", self.path.display(), self.reason)
    }
}

impl std::error::Error for Unsaved {}

pub(crate) type Found = (Vec<Diagnostic>, Vec<ToolFailure>);

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct ToolFailure {
    pub(crate) tool: String,
    pub(crate) problem: Problem,
    pub(crate) message: String,
}

impl ToolFailure {
    pub(crate) fn new(tool: &str, error: &anyhow::Error) -> Self {
        let missing = error
            .downcast_ref::<crate::tools::managed::NotInstalled>()
            .map(|missing| (Problem::NotInstalled, missing.tool))
            .or_else(|| {
                let missing = error.downcast_ref::<crate::tools::missing::MissingProgram>()?;
                Some((Problem::Missing, missing.program))
            });
        let helper = error
            .downcast_ref::<crate::tools::ScriptsUnchecked>()
            .map(|helper| helper.tool);
        Self {
            tool: missing
                .map(|(_, missing)| missing)
                .or(helper)
                .unwrap_or(tool)
                .to_owned(),
            problem: if let Some((problem, _)) = missing {
                problem
            } else if let Some(unusable) = error.downcast_ref::<crate::tools::Unusable>() {
                if unusable.fatal {
                    Problem::FileFailed
                } else if unusable.tool == crate::tools::shell::SHELLCHECK.name {
                    Problem::ScriptsUnread
                } else {
                    Problem::SetupUnused
                }
            } else if error.is::<crate::tools::FileFailure>() {
                Problem::FileFailed
            } else if error.is::<FixFailure>() || crate::tools::is_refused_fix(error) {
                Problem::FixFailed
            } else if error.downcast_ref::<Unsaved>().is_some() {
                Problem::Unsaved
            } else if error.is::<crate::tools::WithoutDiff>() {
                Problem::WithoutDiff
            } else {
                Problem::Failed
            },
            message: format!("{error:#}"),
        }
    }
}

impl Problem {
    const ALL: [Self; 12] = [
        Self::Missing,
        Self::NotInstalled,
        Self::Failed,
        Self::FileFailed,
        Self::Unread,
        Self::RulesLeftOut,
        Self::SetupUnused,
        Self::ScriptsUnread,
        Self::Unformatted,
        Self::FixFailed,
        Self::Unsaved,
        Self::WithoutDiff,
    ];

    pub(crate) const fn is_only_a_warning(self) -> bool {
        matches!(self, Self::ScriptsUnread)
    }

    const fn phrase(self, tools: usize) -> &'static str {
        match self {
            Self::Missing if tools == 1 => "is not installed",
            Self::Missing => "are not installed",
            Self::NotInstalled => "could not be installed",
            Self::Failed => "could not run",
            Self::FileFailed => "could not lint every file",
            Self::Unread => "could not read every file",
            Self::RulesLeftOut => "left out some rules",
            Self::SetupUnused => "could not use its setup",
            Self::ScriptsUnread => "could not check every script inside of other files",
            Self::Unformatted => "could not format every file",
            Self::FixFailed => "could not fix every file",
            Self::Unsaved => "could not save every fix",
            Self::WithoutDiff if tools == 1 => "shows no diff",
            Self::WithoutDiff => "show no diff",
        }
    }
}

pub(crate) fn describe(failures: &[ToolFailure]) -> String {
    say_problems(
        failures
            .iter()
            .map(|failure| (failure.problem, failure.tool.as_str())),
    )
}

pub(crate) fn say_problems<'a>(problems: impl Iterator<Item = (Problem, &'a str)>) -> String {
    let problems: Vec<(Problem, &str)> = problems.collect();
    let mut parts = Vec::new();
    for problem in Problem::ALL {
        let tools: BTreeSet<&str> = problems
            .iter()
            .filter(|(found, _)| *found == problem)
            .map(|(_, tool)| *tool)
            .collect();
        let tools: Vec<&str> = tools.into_iter().collect();
        if let Some((last, rest)) = tools.split_last() {
            let names = if rest.is_empty() {
                (*last).to_owned()
            } else {
                format!("{} and {last}", rest.join(", "))
            };
            parts.push(format!("{names} {}", problem.phrase(tools.len())));
        }
    }
    parts.join("; ")
}

impl Outcome {
    pub(crate) fn count(&self, severity: Severity) -> usize {
        self.diagnostics
            .iter()
            .filter(|d| d.severity == severity)
            .count()
    }

    pub(crate) fn files_with_problems(&self) -> usize {
        self.diagnostics
            .iter()
            .map(|d| d.path.as_str())
            .collect::<BTreeSet<_>>()
            .len()
    }

    pub(crate) const fn add_fixed(&mut self, files: usize, told: rasp_write::Tally) {
        let is_counted = told.files >= files && (self.fixes_applied > 0 || self.files_fixed == 0);
        self.files_fixed += files;
        self.fixes_applied = if is_counted {
            self.fixes_applied + told.problems
        } else {
            0
        };
    }
}

#[derive(Debug)]
struct CustomCompiled {
    id: String,
    reported: String,
    regex: Regex,
    message: String,
    files: Option<GlobSet>,
    level: Severity,
    replace: Option<String>,
}

fn option_tables(rules: &BTreeMap<String, RuleSetting>) -> BTreeMap<String, toml::Table> {
    rules
        .iter()
        .filter_map(|(rule, setting)| {
            setting
                .options()
                .filter(|options| !options.is_empty())
                .map(|options| (rule.clone(), options.clone()))
        })
        .collect()
}

#[derive(Debug)]
struct OverrideCompiled {
    files: GlobSet,
    rules: BTreeMap<String, Severity>,
    options: BTreeMap<String, toml::Table>,
}

#[derive(Debug)]
pub(crate) struct Plan {
    levels: FxHashMap<&'static str, Severity>,
    engine_levels: BTreeMap<String, Severity>,
    uses_rules_by_language: bool,
    syntax_off: Vec<&'static str>,
    rule_filter: Vec<String>,
    overrides: Vec<OverrideCompiled>,
    custom: Vec<CustomCompiled>,
    options: Arc<Options>,
    base_options: BTreeMap<String, toml::Table>,
    file_options: Mutex<HashMap<Vec<usize>, Arc<Options>>>,
    pub(crate) keeps: crate::keep::Scope,
}

impl Plan {
    pub(crate) fn new(home: &Home, rule_filter: &[String]) -> Result<Self> {
        let config = &home.config;
        let mut levels = FxHashMap::default();
        for meta in CATALOG {
            let level = if rule_filter.is_empty() {
                rules::base_level(config, meta)
            } else if rule_filter.iter().any(|r| r == meta.id) {
                match rules::base_level(config, meta) {
                    Severity::Off if meta.strict == Severity::Off => Severity::Error,
                    Severity::Off => meta.strict,
                    level => level,
                }
            } else {
                Severity::Off
            };
            if level != Severity::Off {
                _ = levels.insert(meta.id, level);
            }
        }
        let overrides = config
            .overrides
            .iter()
            .map(|o| {
                Ok(OverrideCompiled {
                    files: config::globset(&o.files)?,
                    rules: o
                        .rules
                        .iter()
                        .filter_map(|(k, v)| v.level().map(|l| (k.clone(), l)))
                        .collect(),
                    options: option_tables(&o.rules),
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let custom = config
            .custom
            .iter()
            .filter(|c| {
                rule_filter.is_empty()
                    || rule_filter
                        .iter()
                        .any(|rule| rules::names_custom(rule, &c.id))
            })
            .map(|c| {
                Ok(CustomCompiled {
                    id: c.id.clone(),
                    reported: format!("{CUSTOM}{}", c.id),
                    regex: Regex::new(&c.pattern)?,
                    message: c.message.clone(),
                    files: if c.files.is_empty() {
                        None
                    } else {
                        Some(config::globset(&c.files)?)
                    },
                    level: config
                        .custom_setting(&c.id)
                        .and_then(RuleSetting::level)
                        .unwrap_or(c.level),
                    replace: c.replace.clone(),
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let engine_levels = config
            .rules
            .iter()
            .filter(|(id, _)| rules::meta(id).is_none())
            .filter_map(|(id, setting)| setting.level().map(|level| (id.clone(), level)))
            .collect();
        let ids = rules::by_language::rules().map(|(id, _)| *id);
        let uses_rules_by_language = ids.chain([CSS_SYNTAX, HTML_SYNTAX]).any(|id| {
            levels.contains_key(id) || overrides.iter().any(|o| o.rules.contains_key(id))
        });
        let is_off = |id: &&str| {
            let level = config.setting(id).and_then(RuleSetting::level);
            level == Some(Severity::Off)
        };
        let syntax_off = [CSS_SYNTAX, HTML_SYNTAX, JSON_SYNTAX];
        let syntax_off = syntax_off.into_iter().filter(is_off).collect();
        Ok(Self {
            levels,
            engine_levels,
            uses_rules_by_language,
            syntax_off,
            rule_filter: rule_filter.to_vec(),
            overrides,
            custom,
            options: Arc::new(Options {
                base: home.base.clone(),
                ..Options::from_config(config)
            }),
            base_options: option_tables(&config.rules),
            file_options: Mutex::new(HashMap::new()),
            keeps: crate::keep::Scope::new(&home.base, &config.fix),
        })
    }

    fn options_for(&self, overrides: &[(usize, &OverrideCompiled)]) -> Cow<'_, Arc<Options>> {
        let matched: Vec<usize> = overrides
            .iter()
            .filter(|(_, o)| !o.options.is_empty())
            .map(|(index, _)| *index)
            .collect();
        if matched.is_empty() {
            return Cow::Borrowed(&self.options);
        }
        let mut cache = self
            .file_options
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        Cow::Owned(Arc::clone(cache.entry(matched).or_insert_with_key(
            |matched| {
                let mut tables = self.base_options.clone();
                for o in matched
                    .iter()
                    .filter_map(|index| self.overrides.get(*index))
                {
                    for (rule, options) in &o.options {
                        tables
                            .entry(rule.clone())
                            .or_default()
                            .extend(options.iter().map(|(k, v)| (k.clone(), v.clone())));
                    }
                }
                Arc::new(Options {
                    base: self.options.base.clone(),
                    ..Options::from_tables(|rule| tables.get(rule))
                })
            },
        )))
    }

    fn level(&self, rule: &str, path: &str) -> Severity {
        self.for_file(path).level(rule)
    }

    fn keep_only(&mut self, rule: &str) {
        self.levels.retain(|id, _| *id == rule);
        for item in &mut self.overrides {
            item.rules.retain(|id, _| id == rule);
        }
        self.custom.clear();
        self.uses_rules_by_language = false;
        self.rule_filter = vec![rule.to_owned()];
    }

    fn is_silent(&self) -> bool {
        self.levels.is_empty()
            && self
                .overrides
                .iter()
                .flat_map(|item| item.rules.values())
                .all(|level| *level == Severity::Off)
    }

    fn reads_all_of_a_shipped_file(&self) -> bool {
        self.measures_every_file() || self.rule_filter == [SECRETS]
    }

    fn measures_every_file(&self) -> bool {
        self.rule_filter.iter().any(|rule| rule == "max-file-size")
    }

    fn only_measures(&self) -> bool {
        self.measures_every_file() && self.rule_filter.len() == 1
    }

    fn for_file(&self, path: &str) -> FilePlan<'_> {
        let overrides: Vec<_> = self
            .overrides
            .iter()
            .enumerate()
            .filter(|(_, o)| o.files.is_match(path))
            .collect();
        FilePlan {
            plan: self,
            options: self.options_for(&overrides),
            overrides,
        }
    }

    pub(crate) fn engine_level(&self, rule: &str, path: &str) -> Severity {
        self.set_level(rule, path).unwrap_or(Severity::Error)
    }

    pub(crate) fn set_level(&self, rule: &str, path: &str) -> Option<Severity> {
        let family = rule.split_once('/').map_or(rule, |(family, _)| family);
        let keys = [rule, family];
        if !self.rule_filter.is_empty()
            && !self.rule_filter.iter().any(|r| keys.contains(&r.as_str()))
        {
            return Some(Severity::Off);
        }
        let mut level = keys
            .iter()
            .find_map(|key| self.engine_levels.get(*key).copied());
        for o in &self.overrides {
            if let Some(l) = keys.iter().find_map(|key| o.rules.get(*key))
                && o.files.is_match(path)
            {
                level = Some(*l);
            }
        }
        level
    }
}

impl Plan {
    pub(crate) fn named_level(&self, rule: &str, path: &str) -> Severity {
        let family = rule.split_once('/').map_or(rule, |(family, _)| family);
        let level = |rules: &BTreeMap<String, Severity>| {
            let is_off = || rules.get(family).filter(|level| **level == Severity::Off);
            rules.get(rule).or_else(is_off).copied()
        };
        let overrides = self.overrides.iter().rev();
        overrides
            .filter(|o| o.files.is_match(path))
            .find_map(|o| level(&o.rules))
            .or_else(|| level(&self.engine_levels))
            .unwrap_or(Severity::Off)
    }
}

pub(crate) struct Switch<'a> {
    plan: &'a Plan,
    families: &'a [&'a str],
}

impl Switch<'_> {
    pub(crate) fn is_off(&self, path: &str) -> bool {
        let path = std::iter::once(path.to_owned());
        self.plan.what_keeps_on(self.families, path).by.is_empty()
    }
}

#[derive(Debug, Default)]
pub(crate) struct KeptOn {
    pub(crate) by: Vec<String>,
    pub(crate) in_overrides: bool,
}

impl KeptOn {
    pub(crate) fn join(&mut self, other: &Self) {
        for key in &other.by {
            self.add(key, other.in_overrides);
        }
    }

    fn add(&mut self, key: &str, in_overrides: bool) {
        self.in_overrides |= in_overrides;
        if !self.by.iter().any(|known| known == key) {
            self.by.push(key.to_owned());
        }
    }
}

impl Plan {
    pub(crate) fn switch<'a>(&'a self, families: &'a [&'a str]) -> Option<Switch<'a>> {
        let main = families.first()?;
        self.engine_layers()
            .any(|rules| rules.get(*main) == Some(&Severity::Off))
            .then_some(Switch {
                plan: self,
                families,
            })
    }

    pub(crate) fn is_off_everywhere(&self, families: &[&str]) -> bool {
        let is_quiet = |rules: &BTreeMap<String, Severity>| {
            !rules.iter().any(|(rule, level)| {
                let family = rule.split('/').next().unwrap_or(rule);
                *level != Severity::Off && families.contains(&family)
            })
        };
        families
            .first()
            .is_some_and(|main| self.engine_levels.get(*main) == Some(&Severity::Off))
            && self.engine_layers().all(is_quiet)
    }

    pub(crate) fn sets(&self, rule: &str) -> bool {
        self.engine_layers()
            .any(|rules| rules.get(rule).is_some_and(|level| *level != Severity::Off))
    }

    pub(crate) fn names(&self, family: &str) -> bool {
        self.engine_layers()
            .flat_map(BTreeMap::keys)
            .any(|rule| rule.split('/').next() == Some(family))
    }

    pub(crate) fn may_report(&self, rule: &str) -> bool {
        let family = rule.split('/').next().unwrap_or(rule);
        let level = |rules: &BTreeMap<String, Severity>| {
            rules.get(rule).or_else(|| rules.get(family)).copied()
        };
        level(&self.engine_levels) != Some(Severity::Off)
            || self
                .overrides
                .iter()
                .filter_map(|o| level(&o.rules))
                .any(|level| level != Severity::Off)
    }

    fn engine_layers(&self) -> impl Iterator<Item = &BTreeMap<String, Severity>> {
        std::iter::once(&self.engine_levels).chain(self.overrides.iter().map(|o| &o.rules))
    }

    pub(crate) fn what_keeps_on(
        &self,
        families: &[&str],
        paths: impl Iterator<Item = String>,
    ) -> KeptOn {
        let mut kept_on = KeptOn::default();
        for path in paths {
            for (at, family) in families.iter().enumerate() {
                self.keeps_on(family, at == 0, &path, &mut kept_on);
            }
        }
        kept_on
    }

    fn keeps_on(&self, family: &str, is_main: bool, path: &str, kept_on: &mut KeptOn) {
        let mut whole = is_main.then_some(false);
        let mut single: Vec<(&str, bool)> = Vec::new();
        let layers = std::iter::once((&self.engine_levels, false)).chain(
            self.overrides
                .iter()
                .filter(|o| o.files.is_match(path))
                .map(|o| (&o.rules, true)),
        );
        for (rules, in_overrides) in layers {
            if let Some(level) = rules.get(family) {
                whole = (*level != Severity::Off).then_some(in_overrides);
                single.clear();
            }
            for (rule, level) in rules {
                if rule
                    .strip_prefix(family)
                    .is_none_or(|rest| !rest.starts_with('/'))
                {
                    continue;
                }
                single.retain(|(known, _)| known != rule);
                if *level != Severity::Off {
                    single.push((rule, in_overrides));
                }
            }
        }
        if let Some(in_overrides) = whole {
            kept_on.add(family, in_overrides);
        }
        for (rule, in_overrides) in single {
            kept_on.add(rule, in_overrides);
        }
    }
}

struct FilePlan<'a> {
    plan: &'a Plan,
    overrides: Vec<(usize, &'a OverrideCompiled)>,
    options: Cow<'a, Arc<Options>>,
}

impl FilePlan<'_> {
    fn overridden(&self, rule: &str, base: Severity) -> Severity {
        self.overrides
            .iter()
            .rev()
            .find_map(|(_, o)| o.rules.get(rule).copied())
            .unwrap_or(base)
    }

    fn custom_level(&self, custom: &CustomCompiled) -> Severity {
        self.overrides
            .iter()
            .rev()
            .find_map(|(_, o)| {
                o.rules
                    .get(&custom.reported)
                    .or_else(|| o.rules.get(&custom.id))
            })
            .copied()
            .unwrap_or(custom.level)
    }

    fn level(&self, rule: &str) -> Severity {
        let base = self.plan.levels.get(rule).copied();
        self.overridden(rule, base.unwrap_or(Severity::Off))
    }

    fn level_of_syntax(&self, rule: &str, unset: Severity) -> Severity {
        let base = self.plan.levels.get(rule).copied();
        let off = self.plan.syntax_off.contains(&rule);
        let off = off.then_some(Severity::Off);
        self.overridden(rule, base.or(off).unwrap_or(unset))
    }
}

pub(crate) fn collect_files(
    root: &Path,
    paths: &[PathBuf],
    config: &Config,
) -> Result<Vec<PathBuf>> {
    let excludes = config::globset(&config.files.exclude)?;
    let entries = walk_from(root, paths, &[], config.files.vendored);
    let mut files = file_paths(root, entries);
    files.retain(|path| !excludes.is_match(relative(root, path)));
    Ok(files)
}

pub(crate) fn listed(root: &Path, entries: Vec<WalkEntry>, tree: &Tree) -> Vec<PathBuf> {
    let mut files = file_paths(root, entries);
    files.retain(|path| {
        !tree
            .home(path.parent().unwrap_or(root))
            .is_ok_and(|home| home.excludes(path))
    });
    files
}

fn walk_from(root: &Path, paths: &[PathBuf], within: &[PathBuf], vendored: bool) -> Vec<WalkEntry> {
    let starts: Vec<PathBuf> = if paths.is_empty() {
        vec![root.to_path_buf()]
    } else {
        paths.to_vec()
    };
    walk_noting(
        &starts,
        within,
        ALL_FILES,
        true,
        vendored,
        Some(&Layout::of(root)),
    )
}

fn name_excluded(tree: &Tree, root: &Path, paths: &[PathBuf]) -> Result<()> {
    for path in paths {
        if crate::look::is_dir(path) {
            if tree.home(path)?.excludes_folder(path) {
                crate::skipped::asked(path, crate::skipped::EXCLUDED_FOLDER);
            }
        } else if tree.home(path.parent().unwrap_or(root))?.excludes(path) {
            crate::skipped::asked(path, crate::skipped::EXCLUDED_FILE);
        }
    }
    Ok(())
}

pub(crate) struct Layout<'a> {
    root: &'a Path,
    passes_by: PassesBy<'a>,
    nested: AtomicBool,
    unseen: Mutex<Vec<Unseen>>,
}

impl<'a> Layout<'a> {
    pub(crate) const fn of(root: &'a Path) -> Self {
        Self {
            root,
            passes_by: &|_| false,
            nested: AtomicBool::new(false),
            unseen: Mutex::new(Vec::new()),
        }
    }

    fn start(&self, start: &Path) {
        if start != self.root {
            self.nested.store(true, Ordering::Relaxed);
        }
    }

    fn configured(&self, dir: &Path) {
        if dir != self.root {
            self.nested.store(true, Ordering::Relaxed);
        }
    }

    fn enters(&self, start: &Path, dir: &Path, vendored: bool) -> bool {
        let enters = !is_pruned_name(start, dir, vendored);
        if !enters && is_output(dir) {
            self.unseen
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(Unseen {
                    path: dir.to_path_buf(),
                    is_dir: true,
                });
        }
        enters
    }

    pub(crate) fn unseen(&self) -> Vec<Unseen> {
        self.unseen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub(crate) fn is_nested(&self) -> bool {
        self.nested.load(Ordering::Relaxed)
    }
}

fn file_paths(root: &Path, entries: Vec<WalkEntry>) -> Vec<PathBuf> {
    let cache = cache::dir_inside(root);
    let kept = |path: &PathBuf| {
        cache.as_deref().is_none_or(|dir| {
            relative(root, path)
                .strip_prefix(dir)
                .is_none_or(|rest| !rest.is_empty() && !rest.starts_with('/'))
        })
    };
    let files = entries.into_iter().filter(|entry| !entry.is_dir);
    let mut files: Vec<PathBuf> = if rayon::current_thread_index().is_some() {
        let files: Vec<PathBuf> = files.map(|entry| entry.path).collect();
        files.into_par_iter().filter(kept).collect()
    } else {
        files.map(|entry| entry.path).filter(kept).collect()
    };
    path_order::sort(&mut files);
    files.dedup();
    files
}

#[derive(Debug, Clone)]
pub(crate) struct WalkEntry {
    pub(crate) path: PathBuf,
    pub(crate) is_dir: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Walked {
    pub(crate) entries: Vec<WalkEntry>,
    pub(crate) nested: bool,
    pub(crate) unseen: Vec<Unseen>,
}

const FOREIGN_DIRS: &[&str] = &[
    "node_modules",
    "bower_components",
    "site-packages",
    ".venv",
    "venv",
    ".tox",
    "Pods",
    ".terraform",
    ".gradle",
    ".git",
];

fn is_output(dir: &Path) -> bool {
    dir.file_name().is_some_and(|name| {
        let name = name.to_string_lossy();
        DEFAULT_EXCLUDES.contains(&name.as_ref()) && !FOREIGN_DIRS.contains(&name.as_ref())
    })
}

fn is_foreign(dir: &Path, vendored: bool) -> bool {
    dir.file_name()
        .is_some_and(|name| FOREIGN_DIRS.contains(&name.to_string_lossy().as_ref()))
        || !vendored && is_vendored(dir)
        || is_virtualenv(dir)
}

const OUTPUT_DIRS: &[&str] = &["build", "dist", "out", "target", "coverage"];

pub(crate) fn is_excluded_dir(start: &Path, dir: &Path) -> bool {
    is_pruned_dir(start, dir, false)
}

pub(crate) use entered::{entered, note_entered};
pub(crate) use path_order::{is_plain, sort as sort_by_path};
pub(crate) use rasp_write::is_stream;
pub(crate) use tracked::index_asked_for;
pub(crate) use walk::{RASPIGNORE, VIRTUALENV, is_virtualenv, spread};

pub(crate) fn asks_git(folder: &Path) -> bool {
    folder
        .file_name()
        .is_some_and(|name| OUTPUT_DIRS.iter().any(|output| name == *output))
}

pub(crate) fn is_pruned_dir(start: &Path, dir: &Path, vendored: bool) -> bool {
    is_pruned_name(start, dir, vendored) || is_virtualenv(dir)
}

pub(crate) fn is_pruned_name(start: &Path, dir: &Path, vendored: bool) -> bool {
    dir.file_name().is_some_and(|name| {
        let name = name.to_string_lossy();
        (DEFAULT_EXCLUDES.contains(&name.as_ref())
            && !(OUTPUT_DIRS.contains(&name.as_ref())
                && (in_source_tree(start, dir) || is_jvm_package(dir) || holds_source(dir)))
            && !(matches!(name.as_ref(), "out" | "target" | "coverage")
                && holds_tracked_sources(dir))
            && !(name == "build" && !is_package_output(dir) && tracked::is_tracked(dir)))
            || !vendored && VENDORED.contains(&name.as_ref()) && !is_jvm_package(dir)
    })
}

#[cfg(unix)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Pruning {
    by_name: bool,
    by_name_or_vendored: bool,
    virtualenv: bool,
}

#[cfg(unix)]
impl Pruning {
    pub(crate) fn of(top: &Path, dir: &Path) -> Self {
        let by_name = is_pruned_name(top, dir, true);
        Self {
            by_name,
            by_name_or_vendored: by_name || is_vendored(dir),
            virtualenv: is_virtualenv(dir),
        }
    }

    pub(crate) fn depends_on_content(dir: &Path, names: &[OsString]) -> bool {
        dir.file_name().is_some_and(|name| {
            let name = name.to_string_lossy();
            OUTPUT_DIRS.contains(&name.as_ref()) || VENDORED.contains(&name.as_ref())
        }) || names
            .iter()
            .any(|name| name.eq_ignore_ascii_case(VIRTUALENV))
    }

    pub(crate) fn may_depend_on(file: &Path) -> bool {
        file.file_name().is_some_and(|name| name == "package.json")
            || file
                .extension()
                .is_some_and(|ext| ext == "java" || ext == "kt")
    }
}

pub(crate) fn may_be_ignored(top: &Path, file: &Path, vendored: bool) -> bool {
    is_in_pruned_dir(top, file, vendored) || is_ignored_below(top, file)
}

pub(crate) fn is_in_pruned_dir(top: &Path, file: &Path, vendored: bool) -> bool {
    file.ancestors()
        .skip(1)
        .take_while(|dir| *dir != top)
        .any(|dir| is_pruned_dir(top, dir, vendored))
}

fn is_ignored_below(top: &Path, file: &Path) -> bool {
    is_ignored_by_own_rules(file)
        || file
            .ancestors()
            .skip(1)
            .filter(|dir| *dir != top && top.starts_with(dir))
            .any(|dir| ignores(&dir.join(".gitignore"), file))
}

fn is_ignored_by_own_rules(file: &Path) -> bool {
    file.ancestors()
        .skip(1)
        .any(|dir| own_rules(dir).iter().any(|rules| matches(rules, file)))
}

fn own_rules(dir: &Path) -> Vec<Gitignore> {
    [".ignore", ".raspignore"]
        .iter()
        .filter_map(|name| ignore_rules(&dir.join(name)))
        .collect()
}

fn ignores(rules: &Path, file: &Path) -> bool {
    ignore_rules(rules).is_some_and(|rules| matches(&rules, file))
}

fn ignore_rules(path: &Path) -> Option<Gitignore> {
    path.is_file().then(|| Gitignore::new(path).0)
}

fn matches(rules: &Gitignore, file: &Path) -> bool {
    rules.matched_path_or_any_parents(file, false).is_ignore()
}

pub(crate) fn is_left_out(
    start: &Path,
    file: &Path,
    configure: impl FnOnce(&mut rasp_grep::ignore::WalkBuilder),
) -> bool {
    let mut builder = rasp_grep::ignore::WalkBuilder::new(start);
    configure(&mut builder);
    file.strip_prefix(start)
        .is_ok_and(|inside| builder.leaves_out(start, inside, false))
}

pub(crate) fn is_excluded(root: &Path, file: &Path, home: &Home) -> bool {
    let entry = WalkEntry {
        path: file.to_path_buf(),
        is_dir: false,
    };
    home.excludes(file) || file_paths(root, vec![entry]).is_empty()
}

pub(crate) fn is_vendored(dir: &Path) -> bool {
    has_vendored_name(dir) && !is_jvm_package(dir)
}

pub(crate) fn has_vendored_name(dir: &Path) -> bool {
    dir.file_name()
        .is_some_and(|name| VENDORED.contains(&name.to_string_lossy().as_ref()))
}

pub(crate) fn is_installed(dir: &Path) -> bool {
    dir.file_name().is_some_and(|name| name == "site-packages")
}

pub(crate) fn is_not_linted(dir: &Path) -> bool {
    is_installed(dir) || is_vendored(dir)
}

fn in_source_tree(start: &Path, dir: &Path) -> bool {
    let (Ok(start), Ok(dir)) = (std::path::absolute(start), std::path::absolute(dir)) else {
        return false;
    };
    let top = dir
        .ancestors()
        .skip(1)
        .find(|ancestor| ancestor.join(".git").exists())
        .unwrap_or(&start);
    dir.strip_prefix(top)
        .ok()
        .and_then(Path::parent)
        .is_some_and(|inside| inside.components().any(|part| part.as_os_str() == "src"))
}

fn holds_source(dir: &Path) -> bool {
    if dir.join("CACHEDIR.TAG").is_file() {
        return false;
    }
    if dir.join("Cargo.toml").is_file() || dir.join("__init__.py").is_file() {
        return true;
    }
    let mut loose = Vec::new();
    for entry in rasp_write::folder_if_allowed(dir) {
        let name = entry.file_name().into_encoded_bytes();
        if entry.file_type().is_ok_and(|kind| kind.is_dir())
            && entry.path().join("Cargo.toml").is_file()
        {
            return true;
        }
        if tracked::is_source(&name) && entry.metadata().is_ok_and(|file| file.is_file()) {
            loose.push(name);
        }
    }
    tracked::holds_one_of(dir, &loose)
}

fn holds_tracked_sources(dir: &Path) -> bool {
    !dir.with_file_name("package.json").is_file() && tracked::is_tracked(dir)
}

fn is_package_output(dir: &Path) -> bool {
    fn names_build(value: &serde_json::Value) -> bool {
        match value {
            serde_json::Value::String(text) => {
                let text = text
                    .strip_prefix("./")
                    .or_else(|| text.strip_prefix('/'))
                    .unwrap_or(text);
                text == "build" || text.starts_with("build/")
            }
            serde_json::Value::Array(items) => items.iter().any(names_build),
            serde_json::Value::Object(map) => map.values().any(names_build),
            _ => false,
        }
    }
    read_text(dir.with_file_name("package.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .is_some_and(|manifest: serde_json::Value| {
            [
                "main", "module", "browser", "types", "typings", "exports", "files", "bin",
            ]
            .iter()
            .filter_map(|key| manifest.get(key))
            .any(names_build)
        })
}

pub(crate) fn walk(starts: &[PathBuf], include_hidden: bool) -> Vec<WalkEntry> {
    walk_with(starts, &[], include_hidden, true, false)
}

#[derive(Debug, Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "typos has one independent key for each rule"
)]
pub(crate) struct IgnoreRules {
    pub(crate) hidden: bool,
    pub(crate) dot_ignore: bool,
    pub(crate) git: bool,
    pub(crate) parents: bool,
}

const ALL_FILES: IgnoreRules = IgnoreRules {
    hidden: false,
    dot_ignore: true,
    git: true,
    parents: true,
};

pub(crate) fn walk_with(
    starts: &[PathBuf],
    within: &[PathBuf],
    include_hidden: bool,
    raspignore: bool,
    vendored: bool,
) -> Vec<WalkEntry> {
    let rules = IgnoreRules {
        hidden: !include_hidden,
        ..ALL_FILES
    };
    walk_by(starts, within, rules, raspignore, vendored)
}

pub(crate) fn walk_all(
    starts: &[PathBuf],
    within: &[PathBuf],
    vendored: bool,
    layout: &Layout<'_>,
) -> Vec<WalkEntry> {
    walk_noting(starts, within, ALL_FILES, true, vendored, Some(layout))
}

pub(crate) fn walk_by(
    starts: &[PathBuf],
    within: &[PathBuf],
    rules: IgnoreRules,
    raspignore: bool,
    vendored: bool,
) -> Vec<WalkEntry> {
    walk_noting(starts, within, rules, raspignore, vendored, None)
}

pub(crate) fn walk_noting(
    starts: &[PathBuf],
    within: &[PathBuf],
    rules: IgnoreRules,
    raspignore: bool,
    vendored: bool,
    layout: Option<&Layout<'_>>,
) -> Vec<WalkEntry> {
    let scope = Scope::new(within);
    let mut found = Vec::new();
    for start in starts {
        if let Some(layout) = layout {
            layout.start(start);
        }
        if crate::look::is_real_file(start) {
            found.push(WalkEntry {
                path: start.clone(),
                is_dir: false,
            });
            continue;
        }
        match std::fs::metadata(start) {
            Ok(meta) if meta.is_dir() => {}
            Ok(meta) => {
                if is_regular_file(meta.file_type()) {
                    found.push(WalkEntry {
                        path: start.clone(),
                        is_dir: false,
                    });
                } else {
                    crate::skipped::unread(
                        start,
                        &std::io::Error::other("it is not a regular file"),
                    );
                }
                continue;
            }
            Err(error) => {
                crate::skipped::read_error(start, &error);
                continue;
            }
        }
        let walk = Walk {
            start,
            rules,
            is_whole: scope.holds_all_below(start) && !rules.hidden,
            looks_at: if layout.is_some() {
                walk::Entries::ChosenFiles
            } else {
                walk::Entries::Files
            },
            raspignore,
            wants: &|path| scope.holds(path),
            enters: &|dir| {
                layout.map_or_else(
                    || !is_pruned_name(start, dir, vendored),
                    |layout| layout.enters(start, dir, vendored),
                )
            },
            passes_by: &|dir| layout.is_some_and(|layout| (layout.passes_by)(dir)),
            configured: &|dir| {
                if let Some(layout) = layout {
                    layout.configured(dir);
                }
            },
            ignored: None,
            unseen: layout.map(|layout| &layout.unseen),
        };
        let mut inside = walk.run();
        entered::enter(start, &inside);
        found.append(&mut inside);
    }
    if layout.is_some() {
        crate::left_out::were_named(starts);
    }
    found
}

pub(crate) fn walk_again(
    starts: &[PathBuf],
    within: &[PathBuf],
    vendored: bool,
    passes_by: PassesBy<'_>,
    ignored: Ignored<'_>,
) -> Vec<PathBuf> {
    let scope = Scope::new(within);
    let mut kept = Vec::new();
    for start in starts {
        if !start.is_dir() {
            kept.push(start.clone());
            continue;
        }
        let walk = Walk {
            start,
            rules: ALL_FILES,
            is_whole: false,
            looks_at: walk::Entries::Files,
            raspignore: true,
            wants: &|path| scope.holds(path),
            enters: &|dir| !is_pruned_name(start, dir, vendored),
            passes_by,
            configured: &|_| {},
            ignored: Some(ignored),
            unseen: None,
        };
        let files = walk.run().into_iter().filter(|entry| !entry.is_dir);
        kept.extend(files.map(|entry| entry.path));
    }
    kept
}

pub(crate) fn walk_quietly(start: &Path) {
    let walk = Walk {
        start,
        rules: IgnoreRules {
            hidden: false,
            dot_ignore: true,
            git: true,
            parents: true,
        },
        is_whole: true,
        looks_at: walk::Entries::Folders,
        raspignore: true,
        wants: &|_| true,
        enters: &|dir| !is_pruned_name(start, dir, false),
        passes_by: &|_| false,
        configured: &|_| {},
        ignored: None,
        unseen: None,
    };
    drop(walk.run());
}

struct Scope<'a> {
    targets: HashSet<&'a Path>,
    leading_there: HashSet<&'a Path>,
}

impl<'a> Scope<'a> {
    fn new(within: &'a [PathBuf]) -> Self {
        Self {
            targets: within.iter().map(PathBuf::as_path).collect(),
            leading_there: within
                .iter()
                .flat_map(|target| target.ancestors())
                .collect(),
        }
    }

    fn holds_all_below(&self, path: &Path) -> bool {
        self.targets.is_empty() || path.ancestors().any(|above| self.targets.contains(above))
    }

    fn holds(&self, path: &Path) -> bool {
        self.targets.is_empty()
            || self.leading_there.contains(path)
            || path.ancestors().any(|above| self.targets.contains(above))
    }
}

pub(crate) fn is_special(entry: &rasp_grep::ignore::DirEntry) -> bool {
    let is_special = |kind: std::fs::FileType| !kind.is_dir() && !is_regular_file(kind);
    entry.file_type().is_some_and(is_special)
        && std::fs::metadata(entry.path()).is_ok_and(|about| is_special(about.file_type()))
}

#[expect(
    clippy::filetype_is_file,
    reason = "only regular files are read so FIFOs and sockets never block the walk"
)]
pub(crate) fn is_regular_file(file_type: std::fs::FileType) -> bool {
    file_type.is_file()
}

fn folder_of(path: &Path) -> &[u8] {
    let path = path.as_os_str().as_encoded_bytes();
    let end = if cfg!(windows) {
        memchr::memrchr2(b'/', b'\\', path)
    } else {
        memchr::memrchr(b'/', path)
    };
    path.get(..end.unwrap_or(0)).unwrap_or(&[])
}

pub(crate) fn split(path: &Path) -> Option<(&Path, &OsStr)> {
    let plain = || {
        let path = path.to_str().filter(|_| cfg!(unix))?;
        let (dir, name) = path.split_at_checked(memchr::memrchr(b'/', path.as_bytes())?)?;
        let name = name.get(1..)?;
        let is_plain = !matches!(name, "" | "." | "..")
            && !matches!(dir, "" | ".")
            && !dir.ends_with('/')
            && !dir.ends_with("/.");
        is_plain.then(|| (Path::new(dir), OsStr::new(name)))
    };
    plain().or_else(|| Some((path.parent()?, path.file_name()?)))
}

pub(crate) fn plain_below<'a>(root: &Path, path: &'a Path) -> Option<&'a str> {
    let root = root.as_os_str().as_encoded_bytes();
    let path = path.as_os_str().as_encoded_bytes();
    let rest = path.strip_prefix(root)?.strip_prefix(b"/")?;
    let is_plain = !root.is_empty()
        && !root.ends_with(b"/")
        && !matches!(rest, [] | [b'.'] | [b'/', ..] | [b'.', b'/', ..])
        && !matches!(rest, [.., b'/'] | [.., b'/', b'.']);
    str::from_utf8(rest).ok().filter(|_| is_plain)
}

pub(crate) fn folder_and_name(path: &Path) -> Option<(&OsStr, &OsStr)> {
    path.to_str()
        .filter(|_| cfg!(unix))
        .and_then(|text| text.rsplit_once('/'))
        .filter(|(folder, name)| {
            !matches!(*name, "" | "." | "..")
                && !matches!(folder.as_bytes(), [] | [.., b'/'] | [.., b'/', b'.'])
        })
        .map(|(folder, name)| (OsStr::new(folder), OsStr::new(name)))
        .or_else(|| Some((path.parent()?.as_os_str(), path.file_name()?)))
}

pub(crate) fn absolute(path: &Path) -> std::io::Result<Cow<'_, Path>> {
    let bytes = path.as_os_str().as_encoded_bytes();
    let is_plain = cfg!(unix)
        && bytes.strip_prefix(b"/").is_some_and(|rest| {
            rest.split(|byte| *byte == b'/')
                .all(|part| !matches!(part, b"" | b"."))
        });
    if is_plain {
        return Ok(Cow::Borrowed(path));
    }
    std::path::absolute(path).map(Cow::Owned)
}

pub(crate) fn below<'a>(dir: &Path, path: &'a Path) -> Option<&'a Path> {
    path.strip_prefix(dir)
        .or_else(|_| dunce::simplified(path).strip_prefix(dunce::simplified(dir)))
        .ok()
}

pub(crate) fn below_shown<'a>(root: &Path, path: &'a Path) -> Option<Cow<'a, str>> {
    let Cow::Owned(shown) = root.to_string_lossy() else {
        return None;
    };
    Some(path.strip_prefix(shown).ok()?.to_string_lossy())
}

pub(crate) fn relative(root: &Path, path: &Path) -> String {
    if std::path::MAIN_SEPARATOR == '/'
        && let Some(rel) = plain_below(root, path)
    {
        return rel.to_owned();
    }
    let Some(rel) = below(root, path) else {
        return below_shown(root, path)
            .unwrap_or_else(|| dunce::simplified(path).to_string_lossy())
            .replace(std::path::MAIN_SEPARATOR, "/");
    };
    let text = rel.to_string_lossy();
    if std::path::MAIN_SEPARATOR == '/' {
        text.into_owned()
    } else {
        text.replace(std::path::MAIN_SEPARATOR, "/")
    }
}

pub(crate) fn without_parents(path: &Path) -> PathBuf {
    let parts: Vec<Component<'_>> = path.components().collect();
    let Some(last) = parts.iter().rposition(|part| *part == Component::ParentDir) else {
        return path.to_path_buf();
    };
    let (goes_up, below) = parts.split_at(last + 1);
    let mut plain = PathBuf::new();
    for part in goes_up {
        if *part == Component::ParentDir {
            _ = plain.pop();
        } else {
            plain.push(part);
        }
    }
    let folder: PathBuf = goes_up.iter().collect();
    let real = dunce::canonicalize(&folder).unwrap_or_else(|_| plain.clone());
    let is_same = dunce::canonicalize(&plain).is_ok_and(|plain| plain == real);
    let mut found = if is_same { plain } else { real };
    found.extend(below);
    found
}

pub(crate) fn skip_by_name(rel: &str) -> bool {
    name_skip(rel).is_some()
}

pub(crate) fn name_skip(rel: &str) -> Option<&'static str> {
    let name = crate::lang::name_of(rel);
    if is_read_by_its_name(name.as_bytes()) {
        return None;
    }
    name_skip_with_care(name)
}

fn is_read_by_its_name(name: &[u8]) -> bool {
    let mut parts = name.split(|byte| *byte == b'.');
    let (_, ext, more) = (parts.next(), parts.next(), parts.next());
    let is_plain = matches!(
        ext,
        Some(
            b"ts"
                | b"tsx"
                | b"js"
                | b"jsx"
                | b"mjs"
                | b"cjs"
                | b"py"
                | b"rs"
                | b"go"
                | b"java"
                | b"kt"
                | b"rb"
                | b"php"
                | b"c"
                | b"h"
                | b"cc"
                | b"cpp"
                | b"hpp"
                | b"cs"
                | b"swift"
                | b"css"
                | b"scss"
                | b"html"
                | b"vue"
                | b"md"
                | b"mdx"
                | b"toml"
                | b"yaml"
                | b"yml"
                | b"sh"
                | b"sql"
                | b"txt"
        )
    );
    is_plain && more.is_none() && name != b"pnpm-lock.yaml"
}

pub(crate) fn is_shipped(rel: &str) -> bool {
    let name = crate::lang::name_of(rel);
    name_skip(name).is_some_and(|reason| {
        reason == "minified"
            || name
                .rsplit_once('.')
                .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("map"))
    })
}

fn name_skip_with_care(name: &str) -> Option<&'static str> {
    if SKIPPED_NAMES.contains(&name) {
        return Some("lock file");
    }
    let lower = name.to_ascii_lowercase();
    let (stem, ext) = lower.rsplit_once('.')?;
    if stem.contains('.') && lower.contains(".min.") {
        Some("minified")
    } else if !stem.is_empty() && matches!(ext, "map" | "snap") {
        Some("generated")
    } else if is_encrypted(&lower) {
        Some("encrypted")
    } else {
        BINARY_EXTENSIONS.contains(&ext).then_some("binary")
    }
}

pub(crate) fn is_encrypted(rel: &str) -> bool {
    rel.rsplit_once('.').is_some_and(|(_, ext)| {
        ENCRYPTED_EXTENSIONS
            .iter()
            .any(|known| ext.eq_ignore_ascii_case(known))
    })
}

pub(crate) fn select_groups(request: &Request<'_>) -> Result<Vec<Group>> {
    select_groups_past(request, &|_| false)
}

fn files_past(walked: &Walked, passes_by: PassesBy<'_>) -> Vec<WalkEntry> {
    let passed: HashSet<&Path> = walked
        .entries
        .iter()
        .filter(|entry| entry.is_dir && passes_by(&entry.path))
        .map(|entry| entry.path.as_path())
        .collect();
    let is_below = |file: &Path| file.ancestors().skip(1).any(|dir| passed.contains(dir));
    walked
        .entries
        .iter()
        .filter(|entry| !entry.is_dir && (passed.is_empty() || !is_below(&entry.path)))
        .cloned()
        .collect()
}

pub(crate) fn select_groups_past(
    request: &Request<'_>,
    passes_by: PassesBy<'_>,
) -> Result<Vec<Group>> {
    Ok(select(request, passes_by)?.0)
}

fn select(request: &Request<'_>, passes_by: PassesBy<'_>) -> Result<(Vec<Group>, Vec<Unseen>)> {
    let Some(within) = request.within() else {
        return Ok((Vec::new(), Vec::new()));
    };
    let whole_tree = request.paths.iter().all(|path| path == request.root);
    if request.only.is_none()
        && whole_tree
        && let Some(walked) = request.walked
    {
        let groups = grouped(request, files_past(walked, passes_by), walked.nested)?;
        return Ok((groups, walked.unseen.clone()));
    }
    let vendored = request.tree.home(request.root)?.config.files.vendored;
    let root = [request.root.to_path_buf()];
    let starts = if request.paths.is_empty() {
        &root[..]
    } else {
        &request.paths
    };
    let layout = Layout {
        passes_by,
        ..Layout::of(request.root)
    };
    let entries = walk_all(starts, &within, vendored, &layout);
    let groups = grouped(request, entries, layout.is_nested())?;
    Ok((groups, layout.unseen()))
}

fn is_left_out_by_a_folder(
    known: &mut HashMap<PathBuf, (bool, Vec<Gitignore>)>,
    top: &Path,
    file: &Path,
    vendored: bool,
) -> bool {
    let mut is_inside = true;
    file.ancestors().skip(1).any(|dir| {
        is_inside &= dir != top;
        if !known.contains_key(dir) {
            let found = (is_foreign(dir, vendored), own_rules(dir));
            drop(known.insert(dir.to_path_buf(), found));
        }
        known.get(dir).is_some_and(|(is_out, rules)| {
            is_inside && *is_out || rules.iter().any(|rules| matches(rules, file))
        })
    })
}

pub(crate) fn behind_ignores(request: &Request<'_>, mut files: Vec<PathBuf>) -> Result<Vec<Group>> {
    if files.is_empty() {
        return Ok(Vec::new());
    }
    let vendored = request.tree.home(request.root)?.config.files.vendored;
    let mut folders: HashMap<PathBuf, (bool, Vec<Gitignore>)> = HashMap::new();
    files.sort_unstable();
    files.dedup();
    files.retain(|file| {
        request.only.as_ref().is_none_or(|only| only.contains(file))
            && !file.file_name().is_some_and(|name| {
                let name = name.to_string_lossy();
                skip_by_name(&name) && !is_shipped(&name)
            })
            && file.symlink_metadata().is_ok_and(|found| found.is_file())
            && !is_left_out_by_a_folder(&mut folders, request.root, file, vendored)
    });
    request.tree.groups(files)
}

#[cfg(unix)]
pub(crate) fn project_entries(root: &Path, vendored: bool) -> (Vec<WalkEntry>, Layout<'_>) {
    let layout = Layout::of(root);
    let entries = walk_noting(
        &[root.to_path_buf()],
        &[],
        ALL_FILES,
        true,
        vendored,
        Some(&layout),
    );
    (entries, layout)
}

pub(crate) fn grouped(
    request: &Request<'_>,
    entries: Vec<WalkEntry>,
    nested: bool,
) -> Result<Vec<Group>> {
    if request.only.is_none() {
        name_excluded(request.tree, request.root, &request.paths)?;
    }
    let mut files = file_paths(request.root, entries);
    if let Some(only) = &request.only {
        files.retain(|path| only.contains(path));
    }
    if nested {
        request.tree.groups(files)
    } else {
        request.tree.one_group(files)
    }
}

pub(crate) fn flattened(mut groups: Vec<Group>) -> Vec<PathBuf> {
    if let [only] = groups.as_mut_slice() {
        return std::mem::take(&mut only.files);
    }
    let mut files: Vec<PathBuf> = groups.into_iter().flat_map(|group| group.files).collect();
    path_order::sort(&mut files);
    files
}

pub(crate) fn rebased(root: &Path, home: &Home, mut diagnostic: Diagnostic) -> Diagnostic {
    if home.base != root {
        diagnostic.path = home.shown(root, &diagnostic.path).into();
    }
    diagnostic
}

pub(crate) fn read_text(path: impl AsRef<Path>) -> std::io::Result<String> {
    let path = path.as_ref();
    rasp_write::has_space_to_read(path)?;
    let mut text = rasp_write::once_let_go(path, || std::fs::read_to_string(path))?;
    if text.starts_with('\u{feff}') {
        text.replace_range(..'\u{feff}'.len_utf8(), "");
    }
    Ok(text)
}

const MARK: &str = "\u{feff}";

pub(crate) fn text_of(bytes: &[u8]) -> Result<&str, std::str::Utf8Error> {
    std::str::from_utf8(bytes).map(|text| text.strip_prefix(MARK).unwrap_or(text))
}

pub(crate) fn like(read: &str, updated: &str) -> String {
    let mark = if read.starts_with(MARK) { MARK } else { "" };
    let feeds = memchr::memchr_iter(b'\n', read.as_bytes()).count();
    let returns = memchr::memmem::find_iter(read.as_bytes(), "\r\n").count();
    if returns > 0 && returns < feeds {
        return format!("{mark}{}", with_mixed_ends(read, updated));
    }
    let first = read.split_inclusive('\n').next().unwrap_or("");
    let newline = if first.ends_with("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let unix = updated.replace("\r\n", "\n");
    let body = unix
        .strip_suffix('\n')
        .unwrap_or(&unix)
        .replace('\n', newline);
    let end = if read.ends_with('\n') { newline } else { "" };
    format!("{mark}{body}{end}")
}

fn with_mixed_ends(read: &str, updated: &str) -> String {
    let bare = |line: &str| line.trim_end_matches(['\r', '\n']).to_owned();
    let read = read.strip_prefix(MARK).unwrap_or(read);
    let old: Vec<&str> = read.split_inclusive('\n').collect();
    let before: Vec<String> = old.iter().map(|line| bare(line)).collect();
    let after: Vec<String> = updated.split_inclusive('\n').map(bare).collect();
    let end_of = |at: usize| {
        let line = old.get(at).copied().unwrap_or("\n");
        if line.ends_with("\r\n") { "\r\n" } else { "\n" }
    };
    let mut result = String::with_capacity(read.len());
    for op in rasp_diff::myers(&before, &after, None) {
        let is_same = matches!(op.tag(), rasp_diff::DiffTag::Equal);
        for (nth, line) in op.new_range().enumerate() {
            let at = if is_same || nth < op.old_range().len() {
                op.old_range().start + nth
            } else {
                op.old_range().end.saturating_sub(1)
            };
            result.push_str(after.get(line).map_or("", String::as_str));
            result.push_str(end_of(at));
        }
    }
    if !read.ends_with('\n') {
        result.truncate(result.trim_end_matches(['\r', '\n']).len());
    }
    result
}

pub(crate) fn rewritten(
    path: &Path,
    read: &[u8],
    updated: &str,
) -> std::io::Result<crate::write::Fix> {
    let before = std::str::from_utf8(read).map_err(std::io::Error::other)?;
    Ok(crate::write::Fix::new(path, read, like(before, updated)))
}

pub(crate) fn rewrite(path: &Path, read: &[u8], updated: &str) -> std::io::Result<()> {
    let fix = rewritten(path, read, updated)?;
    overwrite(path, fix.read, fix.contents, Change::Content)
}

pub(crate) fn overwrite(
    path: &Path,
    read: impl AsRef<[u8]>,
    updated: impl AsRef<[u8]>,
    change: Change,
) -> std::io::Result<()> {
    let (read, updated) = (read.as_ref(), updated.as_ref());
    if let Some(refusal) = refusal(path, read, updated, change) {
        return Err(refusal);
    }
    crate::write::update(path, read, updated)
}

pub(crate) fn overwrite_unless_linked(
    path: &Path,
    read: &str,
    updated: &str,
    change: Change,
    written: impl FnOnce(),
) -> std::io::Result<bool> {
    if let Some(refusal) = refusal(path, read.as_bytes(), updated.as_bytes(), change) {
        return Err(refusal);
    }
    crate::write::update_unless_linked(path, read, updated, written)
}

pub(crate) fn overwrite_all<'a>(
    fixes: Vec<crate::write::Fix>,
    checked: impl IntoIterator<Item = &'a Path>,
    change: Change,
) -> Vec<(PathBuf, std::io::Result<()>)> {
    let mut refusals = Vec::with_capacity(fixes.len());
    let mut wanted = Vec::with_capacity(fixes.len());
    for fix in fixes {
        let refusal = refusal(&fix.path, &fix.read, &fix.contents, change);
        let is_refused = refusal.is_some();
        refusals.push((fix.path.clone(), refusal));
        if !is_refused {
            wanted.push(fix);
        }
    }
    let mut written = crate::write::update_all(&wanted, checked).into_iter();
    let mut outcome =
        |refusal: Option<_>| refusal.map_or_else(|| written.next().unwrap_or(Ok(())), Err);
    refusals
        .into_iter()
        .map(|(path, refusal)| (path, outcome(refusal)))
        .collect()
}

pub(crate) fn refusal(
    path: &Path,
    read: &[u8],
    updated: &[u8],
    change: Change,
) -> Option<std::io::Error> {
    if let Some(keep) = crate::keep::of(path, &String::from_utf8_lossy(read), change) {
        return Some(std::io::Error::other(format!(
            "it is {}, so it was left alone",
            keep.one()
        )));
    }
    if let (Ok(before), Ok(after)) = (std::str::from_utf8(read), std::str::from_utf8(updated))
        && crate::keep::damaged(before, after).is_some()
    {
        return Some(std::io::Error::other(
            "the fix would change encrypted or signed text in it, so it was left alone",
        ));
    }
    None
}

pub(crate) fn looked_at<'a>(engine: &str, groups: impl IntoIterator<Item = &'a Group>) -> usize {
    groups
        .into_iter()
        .map(|group| rasp_crash::looked_at(engine, &group.files))
        .sum()
}

pub(crate) fn read_source(path: &Path, rel: &str) -> Option<String> {
    if skip_by_name(rel) {
        return None;
    }
    decode(read_bytes(path)?)
}

pub(crate) fn read_bytes(path: &Path) -> Option<Vec<u8>> {
    rasp_write::read(path)
        .map_err(|error| crate::skipped::read_error(path, &error))
        .ok()
}

pub(crate) fn read_known(path: &Path, len: u64) -> Option<Vec<u8>> {
    if let Some(held) = rasp_write::held(path) {
        return Some(held);
    }
    rasp_write::once_let_go(path, || read_whole(&std::fs::File::open(path)?, len))
        .map_err(|error| crate::skipped::read_error(path, &error))
        .ok()
}

pub(crate) fn read_whole(file: &std::fs::File, len: u64) -> std::io::Result<Vec<u8>> {
    rasp_write::has_space_for_a_file(len)?;
    let len = usize::try_from(len).unwrap_or(usize::MAX);
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(len.saturating_add(1))?;
    loop {
        match read_more(file, &mut bytes) {
            Ok(0) => break,
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
        if bytes.len() == len {
            break;
        }
        if bytes.len() == bytes.capacity() {
            bytes.try_reserve(bytes.len())?;
        }
    }
    Ok(bytes)
}

#[cfg(unix)]
fn read_more(file: &std::fs::File, bytes: &mut Vec<u8>) -> std::io::Result<usize> {
    Ok(rustix::io::read(
        file,
        rustix::buffer::spare_capacity(bytes),
    )?)
}

#[cfg(not(unix))]
fn read_more(mut file: &std::fs::File, bytes: &mut Vec<u8>) -> std::io::Result<usize> {
    use std::io::Read as _;
    let held = bytes.len();
    bytes.resize(bytes.capacity(), 0);
    let read = file.read(bytes.get_mut(held..).unwrap_or(&mut []));
    bytes.truncate(held + read.as_ref().map_or(0, |count| *count));
    read
}

pub(crate) fn is_binary(bytes: &[u8]) -> bool {
    let probe = bytes.get(..bytes.len().min(8192)).unwrap_or(bytes);
    memchr::memchr(0, probe).is_some()
}

pub(crate) const HAS_A_NUL: &str = "contains a NUL byte";

pub(crate) fn why_no_text(bytes: &[u8]) -> Option<&'static str> {
    if std::str::from_utf8(bytes).is_err() || is_utf16_without_a_mark(bytes) {
        return Some("not UTF-8 text");
    }
    is_binary(bytes).then_some(HAS_A_NUL)
}

fn is_utf16_without_a_mark(bytes: &[u8]) -> bool {
    let (pairs, []) = bytes.as_chunks::<2>() else {
        return false;
    };
    let high = pairs.iter().filter(|[first, _]| *first == 0).count();
    let low = pairs.iter().filter(|[_, second]| *second == 0).count();
    high.min(low) == 0 && high.max(low) * 4 > pairs.len() * 3
}

pub(crate) fn decode(bytes: Vec<u8>) -> Option<String> {
    if is_binary(&bytes) {
        return None;
    }
    String::from_utf8(bytes).ok()
}

enum Contents {
    Text(String),
    Damaged(String, Option<usize>),
    Binary,
}

fn contents(rel: &str, bytes: Vec<u8>) -> Contents {
    let probe = bytes.get(..bytes.len().min(8192)).unwrap_or(&[]);
    if memchr::memchr(0, probe).is_some() {
        let wide = utf16(&bytes).filter(|text| !text.contains('\0'));
        return wide.map_or(Contents::Binary, |text| Contents::Damaged(text, None));
    }
    if is_pdf(&bytes) && Lang::detect(rel) == Lang::Text {
        return Contents::Binary;
    }
    match String::from_utf8(bytes) {
        Ok(text) => Contents::Text(text),
        Err(error) => {
            let valid = error.utf8_error().valid_up_to();
            let bytes = error.into_bytes();
            let is_binary = if Lang::detect(rel) == Lang::Text {
                looks_like_data(&bytes) && !is_named_as_text(rel)
            } else {
                is_video(&bytes)
            };
            if is_binary {
                return Contents::Binary;
            }
            let mut text = String::with_capacity(bytes.len());
            for chunk in bytes.utf8_chunks() {
                text.push_str(chunk.valid());
                text.extend(std::iter::repeat_n('?', chunk.invalid().len()));
            }
            Contents::Damaged(text, Some(valid))
        }
    }
}

pub(crate) fn utf16(bytes: &[u8]) -> Option<String> {
    let (order, body): (fn([u8; 2]) -> u16, _) = match bytes {
        [0xff, 0xfe, body @ ..] => (u16::from_le_bytes, body),
        [0xfe, 0xff, body @ ..] => (u16::from_be_bytes, body),
        _ => return None,
    };
    let (pairs, []) = body.as_chunks::<2>() else {
        return None;
    };
    char::decode_utf16(pairs.iter().copied().map(order))
        .collect::<Result<_, _>>()
        .ok()
}

fn is_pdf(bytes: &[u8]) -> bool {
    bytes
        .strip_prefix(b"%PDF-")
        .is_some_and(|rest| rest.first().is_some_and(u8::is_ascii_digit))
}

fn is_named_as_text(rel: &str) -> bool {
    const TEXT: &[&str] = &[
        "txt",
        "text",
        "csv",
        "tsv",
        "ini",
        "cfg",
        "conf",
        "rst",
        "adoc",
        "po",
        "srt",
        "log",
        "properties",
    ];
    rel.rsplit_once('.')
        .is_some_and(|(_, ext)| TEXT.iter().any(|known| ext.eq_ignore_ascii_case(known)))
}

fn looks_like_data(bytes: &[u8]) -> bool {
    let probe = bytes.get(..bytes.len().min(8192)).unwrap_or(&[]);
    let high = probe.iter().filter(|byte| !byte.is_ascii()).count();
    if high * 3 > probe.len() * 2 {
        return true;
    }
    probe
        .iter()
        .any(|byte| *byte < b' ' && !matches!(byte, b'\t' | b'\n' | b'\r' | 0x0c | 0x1b))
}

pub(crate) fn is_video(bytes: &[u8]) -> bool {
    const PACKET: usize = 188;
    const SYNC: u8 = b'G';
    bytes.len() >= 2 * PACKET
        && (0..5).all(|at| bytes.get(at * PACKET).is_none_or(|byte| *byte == SYNC))
}

fn result_cache(
    request: &Request<'_>,
    home: &Home,
    tool: &str,
    plan: &Plan,
    shared: &ResultCache,
) -> ResultCache {
    shared.fork(cache::namespace(
        tool,
        &[
            &home.base.to_string_lossy(),
            &format!("{:?}", home.config),
            &request.rule_filter.join("\n"),
            &format!("{:?}", plan.keeps),
        ],
    ))
}

pub(crate) struct Planned<'a> {
    pub(crate) group: &'a Group,
    pub(crate) at_root: bool,
    pub(crate) plan: Plan,
    pub(crate) results: ResultCache,
}

fn refuse_rules_of_others(rule_filter: &[String], custom: &[&str]) -> Result<()> {
    let runs = |rule: &String| {
        rules::meta(rule).is_some() || custom.iter().any(|id| rules::names_custom(rule, id))
    };
    if let Some(rule) = rule_filter.first()
        && !rule_filter.iter().any(runs)
    {
        anyhow::bail!(run_elsewhere(rule));
    }
    Ok(())
}

fn run_elsewhere(rule: &str) -> String {
    let owner = if rule == "typos" { "spell" } else { "lint" };
    format!("`rasp check` does not run rule `{rule}`; `rasp {owner}` reports it")
}

fn notes_on_rules(rule_filter: &[String], scopes: &[Planned<'_>]) -> Vec<String> {
    let is_custom = |rule: &str| {
        let homes = scopes.iter().map(|scope| &scope.group.home.config.custom);
        homes
            .flatten()
            .any(|custom| rules::names_custom(rule, &custom.id))
    };
    rule_filter
        .iter()
        .filter(|rule| rules::is_of_another_tool(rule) && !is_custom(rule))
        .map(|rule| run_elsewhere(rule))
        .collect()
}

pub(crate) fn scopes<'a>(
    request: &Request<'_>,
    groups: &'a [Group],
    tool: &str,
    shared: &ResultCache,
) -> Result<Vec<Planned<'a>>> {
    let home = request.tree.home(request.root)?;
    drop(Plan::new(&home, &request.rule_filter)?);
    let custom_ids: Vec<&str> = std::iter::once(&home)
        .chain(groups.iter().map(|group| &group.home))
        .flat_map(|home| home.config.custom.iter().map(|custom| custom.id.as_str()))
        .collect();
    rules::check_ids(&request.rule_filter, "", &custom_ids)?;
    if tool == "check" {
        refuse_rules_of_others(&request.rule_filter, &custom_ids)?;
    }
    groups
        .iter()
        .map(|group| {
            let plan = Plan::new(&group.home, &request.rule_filter)?;
            Ok(Planned {
                group,
                at_root: group.home.base == request.root,
                results: result_cache(request, &group.home, tool, &plan, shared),
                plan,
            })
        })
        .collect()
}

pub(crate) fn scopes_for_secrets<'a>(
    request: &Request<'_>,
    groups: &'a [Group],
    shared: &ResultCache,
) -> Result<Vec<Planned<'a>>> {
    if groups.is_empty() {
        return Ok(Vec::new());
    }
    let mut planned = scopes(request, groups, SECRETS, shared)?;
    for scope in &mut planned {
        scope.plan.keep_only(SECRETS);
    }
    planned.retain(|scope| !scope.plan.is_silent());
    Ok(planned)
}

pub(crate) fn show_from(root: &Path, scope: &Planned<'_>, found: &mut [Diagnostic]) {
    if !scope.at_root {
        for diagnostic in found {
            diagnostic.path = scope.group.home.shown(root, &diagnostic.path).into();
        }
    }
}

type Selected = (Arc<Home>, Arc<Plan>, PathBuf);

pub(crate) fn select_planned(request: &Request<'_>) -> Result<Vec<Selected>> {
    let mut files = Vec::new();
    for Group { home, files: paths } in select_groups(request)? {
        let plan = Arc::new(Plan::new(&home, &request.rule_filter)?);
        files.extend(
            paths
                .into_iter()
                .map(|path| (Arc::clone(&home), Arc::clone(&plan), path)),
        );
    }
    Ok(files)
}

pub(crate) fn scoped_files<'a>(scopes: &'a [Planned<'a>]) -> Vec<(&'a Planned<'a>, &'a PathBuf)> {
    scopes
        .iter()
        .flat_map(|scope| scope.group.files.iter().map(move |file| (scope, file)))
        .collect()
}

const STATES_AT_ONCE: usize = 256;
const SECRETS: &str = "secrets";

pub(crate) fn run(request: &Request<'_>, progress: &(dyn Fn(usize) + Sync)) -> Result<Outcome> {
    let started = Instant::now();
    rasp_write::start_workers(None)?;
    let shared = ResultCache::open(request.root, "check", 0);
    let whole_project = request.paths.is_empty() && request.only.is_none();
    let ((), groups) = rayon::join(
        || {
            if whole_project {
                shared.preload();
            }
        },
        || select(request, &|_| false),
    );
    let (groups, unseen) = groups?;
    let looks_for_secrets =
        request.rule_filter.is_empty() || request.rule_filter.iter().any(|rule| rule == SECRETS);
    let behind = if looks_for_secrets {
        behind_ignores(request, tracked_behind_ignores(&unseen))?
    } else {
        Vec::new()
    };
    let mut scopes = scopes(request, &groups, "check", &shared)?;
    scopes.extend(scopes_for_secrets(request, &behind, &shared)?);
    let mut outcome = check_scopes(request, &scopes, progress);
    outcome.duration = started.elapsed();
    Ok(outcome)
}

pub(crate) fn check_scopes(
    request: &Request<'_>,
    scopes: &[Planned<'_>],
    progress: &(dyn Fn(usize) + Sync),
) -> Outcome {
    let files: usize = scopes.iter().map(|scope| scope.group.files.len()).sum();
    let checked = AtomicUsize::new(0);
    let fixed_files = AtomicUsize::new(0);
    let fixes_applied = AtomicUsize::new(0);
    let unread = AtomicUsize::new(0);
    let failures = Mutex::new(Vec::new());
    let silenced = Mutex::new(Vec::new());
    let settle = |scope: &Planned<'_>, file: FileResult| {
        if file.fixes > 0 {
            _ = fixed_files.fetch_add(1, Ordering::Relaxed);
            _ = fixes_applied.fetch_add(file.fixes, Ordering::Relaxed);
        }
        if let Some(failure) = file.failure {
            failures
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(failure);
        }
        let mut found = file.diagnostics;
        show_from(request.root, scope, &mut found);
        let passed_over = found.extract_if(.., |found| found.severity == Severity::Off);
        let passed_over = passed_over.map(|found| not_checked_in_full(&found)).next();
        silenced
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(passed_over);
        found
    };
    let linked = Mutex::new(Vec::new());
    let skipped = Mutex::new(Vec::new());
    let skip = |slot: &str, reason| {
        skipped
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Skipped::new(slot, reason));
    };
    let mut diagnostics: Vec<Diagnostic> = scopes
        .par_iter()
        .flat_map(|scope| {
            scope
                .group
                .files
                .par_chunk_by(|a, b| folder_of(a) == folder_of(b))
                .flat_map(|files| files.par_chunks(STATES_AT_ONCE))
                .flat_map(|files| files.par_iter().zip(cache::states(files)))
                .map(move |(path, state)| (scope, path, state))
        })
        .flat_map_iter(|(scope, path, state)| {
            let home = &scope.group.home;
            let slot = relative(request.root, path);
            let own = (!scope.at_root).then(|| home.rel(path));
            let rel = own.as_deref().unwrap_or(&slot);
            let by_name = name_skip(rel);
            let result = cached_check(
                &scope.results,
                (path, state),
                (&slot, rel, by_name),
                &scope.plan,
                request.fix,
            );
            let done = checked.fetch_add(1, Ordering::Relaxed) + 1;
            if done.is_multiple_of(64) {
                progress(done);
            }
            match result {
                Checked::File(file) => {
                    if let Some(reason) = by_name
                        && !scope.plan.reads_all_of_a_shipped_file()
                    {
                        skip(&slot, reason);
                    }
                    settle(scope, file)
                }
                Checked::Linked(Linked { fix, held }) => {
                    let held = (scope, held);
                    linked
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push(Linked { fix, held });
                    Vec::new()
                }
                Checked::Skipped(reason) => {
                    skip(&slot, reason);
                    Vec::new()
                }
                Checked::Unread => {
                    _ = unread.fetch_add(1, Ordering::Relaxed);
                    Vec::new()
                }
            }
        })
        .collect();
    let linked = linked.into_inner().unwrap_or_else(PoisonError::into_inner);
    let examined = examined(scopes);
    for ((scope, held), path, written) in crate::write::update_linked(linked, examined) {
        diagnostics.extend(settle(scope, held.settled(&path, written)));
    }
    for scope in scopes {
        let home = &scope.group.home;
        diagnostics.extend(
            lockfile_conflicts(&home.base, &scope.group.files, &scope.plan)
                .into_iter()
                .map(|diagnostic| rebased(request.root, home, diagnostic)),
        );
    }
    diagnostics.sort();
    progress(files);
    let mut skipped = skipped.into_inner().unwrap_or_else(PoisonError::into_inner);
    let files_checked = looked_at(ENGINE, scopes.iter().map(|scope| scope.group))
        .saturating_sub(skipped.len() + unread.into_inner());
    skipped.extend(
        silenced
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner),
    );
    skipped.extend(crate::skipped::reported(request.root));
    skipped.sort();
    let mut failed = failures
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner);
    failed.extend(crate::skipped::failures("check"));
    Outcome {
        notes: notes_on_rules(&request.rule_filter, scopes),
        failed,
        skipped,
        diagnostics,
        files_checked,
        files_failed: 0,
        files_fixed: fixed_files.into_inner(),
        fixes_applied: fixes_applied.into_inner(),
        duration: Duration::ZERO,
    }
}

fn not_checked_in_full(found: &Diagnostic) -> Skipped {
    let reason = format!(
        "is not checked in full, because `{}` is off or silenced (line {}: {})",
        found.rule, found.line, found.message
    );
    Skipped::new(&found.path, reason)
}

fn examined<'a>(scopes: &'a [Planned<'_>]) -> impl Iterator<Item = &'a Path> {
    scopes.iter().flat_map(|scope| {
        let home = &scope.group.home;
        let files = scope.group.files.iter().map(PathBuf::as_path);
        files.filter(|path| !skip_by_name(&home.rel(path)))
    })
}

type Hit = (String, Severity, Finding);

struct Held {
    fixed: FileResult,
    left: Vec<Diagnostic>,
}

impl Held {
    fn settled(self, path: &Path, written: std::io::Result<()>) -> FileResult {
        match written {
            Ok(()) => {
                rasp_crash::keep(ENGINE, path, self.fixed.fixes.to_string());
                self.fixed
            }
            Err(error) => FileResult {
                diagnostics: self.left,
                fixes: fixed_before(path),
                failure: Some(ToolFailure::new("check", &Unsaved::new(path, error).into())),
            },
        }
    }
}

#[derive(Debug)]
struct FileResult {
    diagnostics: Vec<Diagnostic>,
    fixes: usize,
    failure: Option<ToolFailure>,
}

const ENGINE: &str = "check";

enum Checked {
    File(FileResult),
    Linked(Linked<Held>),
    Skipped(&'static str),
    Unread,
}

fn cached_check(
    results: &ResultCache,
    (path, state): (&Path, std::io::Result<FileState>),
    (slot, rel, skipped): (&str, &str, Option<&'static str>),
    plan: &Plan,
    fix: bool,
) -> Checked {
    let is_shipped =
        skipped.is_some() && is_shipped(rel) && plan.for_file(rel).level(SECRETS) != Severity::Off;
    if let Some(reason) = skipped.filter(|_| !plan.measures_every_file() && !is_shipped) {
        return Checked::Skipped(reason);
    }
    let Some(_working) = rasp_crash::working(ENGINE, path) else {
        return Checked::File(FileResult {
            diagnostics: Vec::new(),
            fixes: fixed_before(path),
            failure: None,
        });
    };
    let state = match state {
        Ok(state) => state,
        Err(error) => return unreadable(path, &error),
    };
    let file = plan.for_file(rel);
    let uncached = file.reads_other_files(rel).then(|| {
        crate::skipped::tell_that_it_waits();
        ResultCache::off()
    });
    let results = uncached.as_ref().unwrap_or(results);
    let mut analyzed = None;
    let len = rasp_write::held(path).map_or(state.len, |held| held.len() as u64);
    let oversized = file.oversized(rel, len).filter(|_| {
        if plan.measures_every_file() {
            !crate::hooks::git::is_in_lfs(path)
        } else {
            !is_shipped
        }
    });
    let is_unread = skipped.is_some() && (!is_shipped || len > crate::skipped::MAX_BYTES);
    if plan.only_measures() || (is_unread && oversized.is_some()) {
        return Checked::File(FileResult {
            diagnostics: oversized.into_iter().collect(),
            fixes: 0,
            failure: None,
        });
    }
    if let Some(reason) = skipped.filter(|_| is_unread) {
        return Checked::Skipped(reason);
    }
    if len > crate::skipped::MAX_BYTES.max(file.options.max_bytes) {
        return oversized.map_or(Checked::Skipped("over the size limit"), |found| {
            Checked::File(FileResult {
                diagnostics: vec![found],
                fixes: 0,
                failure: None,
            })
        });
    }
    let read = results.get_or_compute_known(path, slot, &state, |bytes| {
        let text = match contents(rel, bytes?) {
            Contents::Text(text) | Contents::Damaged(text, _) if is_shipped => {
                let found = file.secrets(rel, &text);
                return Some(Ok(to_diagnostics(rel, &text, found)));
            }
            Contents::Text(text) => text,
            Contents::Damaged(text, at) => return Some(Ok(file.report(rel, &text, at))),
            Contents::Binary => return Some(Err(())),
        };
        let found = file.analyze(rel, &text);
        if !fix || found.iter().all(|(_, _, finding)| finding.fix.is_none()) {
            return Some(Ok(to_diagnostics(rel, &text, found)));
        }
        let diagnostics = to_diagnostics(rel, &text, found.clone());
        analyzed = Some((text, found));
        Some(Ok(diagnostics))
    });
    let mut found = match read {
        Some(Ok(found)) => found,
        Some(Err(())) if oversized.is_some() => Vec::new(),
        Some(Err(())) => return Checked::Skipped(not_text(rel)),
        None => {
            return match rasp_write::read_disk(path) {
                Err(error) => unreadable(path, &error),
                Ok(_) => Checked::Skipped("changed while rasp was running"),
            };
        }
    };
    if found.iter().any(|d| d.fixable) {
        if let Some(keep) = crate::keep::by_any_name(path) {
            keep_all(&mut found, keep);
        } else if fix && let Some(fixed) = file.fix(path, (slot, rel), analyzed) {
            return fixed;
        }
    }
    found.extend(oversized);
    Checked::File(FileResult {
        diagnostics: found,
        fixes: fixed_before(path),
        failure: None,
    })
}

pub(crate) fn keep_all(diagnostics: &mut [Diagnostic], keep: crate::keep::Keep) {
    for diagnostic in diagnostics.iter_mut().filter(|d| d.fixable) {
        let found = crate::lsp::details::Key::of(diagnostic);
        diagnostic.fixable = false;
        diagnostic.message = format!("{} ({})", diagnostic.message, keep.note()).into();
        crate::lsp::details::lose_repairs(&found, diagnostic);
    }
}

fn fixed_before(path: &Path) -> usize {
    rasp_crash::kept(ENGINE, path)
        .and_then(|fixes| fixes.parse().ok())
        .unwrap_or(0)
}

fn unreadable(path: &Path, error: &std::io::Error) -> Checked {
    if error.kind() == std::io::ErrorKind::NotFound {
        return Checked::Skipped("removed while rasp was running");
    }
    crate::skipped::read_error(path, error);
    Checked::Unread
}

impl FilePlan<'_> {
    fn oversized(&self, rel: &str, len: u64) -> Option<Diagnostic> {
        let severity = self.level("max-file-size");
        (len > self.options.max_bytes && severity != Severity::Off).then(|| Diagnostic {
            rule: "max-file-size".into(),
            severity: self.level("max-file-size"),
            path: rel.into(),
            line: 1,
            column: 1,
            end_line: 1,
            end_column: 1,
            message: format!(
                "{len} bytes, budget is {}{}",
                self.options.max_bytes,
                if len > crate::skipped::MAX_BYTES {
                    "; it is too large for the other rules, so they did not check it"
                } else {
                    ""
                }
            )
            .into(),
            source: None,
            fixable: false,
            unsafe_fix: false,
        })
    }

    fn report(&self, rel: &str, text: &str, first_other_byte: Option<usize>) -> Vec<Diagnostic> {
        let mut found = self.analyze(rel, text);
        if let Some(at) = first_other_byte
            && let Some((rule, format)) = rules::syntax_rule(rel)
            && self.level(rule) != Severity::Off
            && found.iter().all(|(known, _, _)| known != rule)
        {
            let message = format!("invalid {format}: a byte that is not UTF-8");
            let finding = Finding::new(at, at, message);
            found.push((rule.to_owned(), self.level(rule), finding));
        }
        for (rule, _, finding) in &mut found {
            finding.lose_fix(crate::keep::Keep::Foreign.note());
            if matches!(rule.as_str(), "json-syntax" | "toml-syntax") {
                finding
                    .message
                    .push_str(" (the file is in another encoding than UTF-8)");
            }
        }
        to_diagnostics(rel, text, found)
    }

    fn fix(
        &self,
        path: &Path,
        (shown, rel): (&str, &str),
        analyzed: Option<(String, Vec<Hit>)>,
    ) -> Option<Checked> {
        let (text, found) = if let Some(analyzed) = analyzed {
            analyzed
        } else {
            let text = decode(read_bytes(path)?)?;
            let found = self.analyze(rel, &text);
            (text, found)
        };
        let mut failure = None;
        let fixed = self
            .fixed((shown, rel), &text, &found)
            .unwrap_or_else(|error| {
                failure = Some(ToolFailure::new("check", &error));
                None
            });
        if let Some(Fixed {
            text: updated,
            left: remaining,
            fixes: made,
        }) = fixed
        {
            let made = made + fixed_before(path);
            let written = || rasp_crash::keep(ENGINE, path, made.to_string());
            match overwrite_unless_linked(path, &text, &updated, Change::Content, written) {
                Ok(is_written) => {
                    let mut diagnostics = to_diagnostics(rel, &updated, remaining);
                    diagnostics.extend(self.oversized(rel, updated.len() as u64));
                    let fixed = FileResult {
                        diagnostics,
                        fixes: made,
                        failure,
                    };
                    if is_written {
                        return Some(Checked::File(fixed));
                    }
                    let mut left = to_diagnostics(rel, &text, found);
                    left.extend(self.oversized(rel, text.len() as u64));
                    return Some(Checked::Linked(Linked {
                        fix: crate::write::Fix::new(path, text, updated),
                        held: Held { fixed, left },
                    }));
                }
                Err(error) => {
                    let error = Unsaved::new(path, error).into();
                    failure = Some(ToolFailure::new("check", &error));
                }
            }
        }
        let mut diagnostics = to_diagnostics(rel, &text, found);
        diagnostics.extend(self.oversized(rel, text.len() as u64));
        Some(Checked::File(FileResult {
            diagnostics,
            fixes: fixed_before(path),
            failure,
        }))
    }

    fn fixed(
        &self,
        (shown, rel): (&str, &str),
        text: &str,
        found: &[Hit],
    ) -> Result<Option<Fixed>> {
        if wanted_fixes(text, found).is_empty() {
            return Ok(None);
        }
        let lang = Lang::of(rel, text);
        let check = |text: &str| self.built_in(rel, text, lang);
        let built_in = found.iter().filter(|(rule, ..)| !rule.starts_with(CUSTOM));
        let mut fixed = settled(shown, text.to_owned(), built_in.cloned().collect(), check)?;
        let mut is_changed = false;
        for custom in self.custom_rules(rel) {
            let found = self.custom_findings(custom, rel, &fixed.text);
            let wanted = wanted_fixes(&fixed.text, &found);
            if let Some((updated, applied)) = apply_counted(&fixed.text, wanted) {
                fixed.text = updated;
                fixed.fixes += applied;
                is_changed = true;
            }
        }
        if is_changed {
            let found = check(&fixed.text);
            let again = settled(shown, fixed.text, found, check)?;
            fixed = Fixed {
                fixes: fixed.fixes + again.fixes,
                ..again
            };
        }
        for custom in self.custom_rules(rel) {
            let left = self.custom_findings(custom, rel, &fixed.text);
            fixed.left.extend(left);
        }
        Ok((fixed.text != text).then_some(fixed))
    }
}

const MOST_PASSES: usize = 16;

#[derive(Debug)]
struct Fixed {
    text: String,
    left: Vec<Hit>,
    fixes: usize,
}

fn settled(
    shown: &str,
    mut text: String,
    mut found: Vec<Hit>,
    check: impl Fn(&str) -> Vec<Hit>,
) -> Result<Fixed> {
    let mut fixes = 0;
    for _ in 0..MOST_PASSES {
        let (wanted, covered) = wanted_and_covered(&text, &found);
        let Some((updated, applied)) = apply_counted(&text, wanted) else {
            return Ok(Fixed {
                text,
                left: found,
                fixes,
            });
        };
        found = check(&updated);
        text = updated;
        fixes += applied + covered;
    }
    Err(FixFailure::new(
        "check",
        format!("{shown} still changes after {MOST_PASSES} passes and was left as it was"),
    )
    .into())
}

pub(crate) fn wanted_fixes(text: &str, found: &[Hit]) -> Vec<Fix> {
    wanted_and_covered(text, found).0
}

fn wanted_and_covered(text: &str, found: &[Hit]) -> (Vec<Fix>, usize) {
    if found.iter().all(|(_, _, finding)| finding.fix.is_none()) {
        return (Vec::new(), 0);
    }
    let index = LineIndex::new(text);
    let suppressed = suppressions(text, &index);
    let end = found
        .iter()
        .find(|(rule, _, _)| rule == "final-newline")
        .and_then(|(_, _, finding)| finding.fix.as_ref())
        .map_or(usize::MAX, |fix| fix.start);
    let (wanted, covered): (Vec<_>, Vec<_>) = found
        .iter()
        .filter_map(|(rule, _, finding)| Some((rule, finding, finding.fix.as_ref()?)))
        .filter(|(rule, finding, fix)| {
            !is_suppressed(&suppressed, index.line_of(finding.start) + 1, rule)
                && !changes_a_name(&suppressed.names, fix)
        })
        .partition(|(rule, finding, _)| finding.start < end || *rule == "final-newline");
    let wanted = wanted.into_iter().map(|(_, _, fix)| fix.clone()).collect();
    (wanted, covered.len())
}

pub(crate) fn to_diagnostics(rel: &str, text: &str, found: Vec<Hit>) -> Vec<Diagnostic> {
    if found.is_empty() {
        return Vec::new();
    }
    let index = LineIndex::new(text);
    let suppressed = suppressions(text, &index);
    let mut diagnostics = Vec::with_capacity(found.len());
    let mut shown = (0, String::new());
    for (rule, severity, finding) in found {
        let (line, column) = index.position(text, finding.start);
        let (end_line, end_column) = index.position(text, finding.end);
        if severity != Severity::Off && is_suppressed(&suppressed, line, &rule) {
            continue;
        }
        if shown.0 != line {
            shown = (line, rules::shown_line(index.line_text(text, line)));
        }
        let fix = finding
            .fix
            .filter(|fix| !changes_a_name(&suppressed.names, fix));
        let diagnostic = Diagnostic {
            fixable: fix.is_some(),
            unsafe_fix: false,
            rule: rule.into(),
            severity,
            path: rel.into(),
            line,
            column,
            end_line,
            end_column,
            message: finding.message.into(),
            source: Some(shown.1.as_str().into()),
        };
        crate::lsp::details::record(&diagnostic, || {
            Detail::at(finding.start..finding.end).with_fix(fix.into_iter().collect(), true)
        });
        diagnostics.push(diagnostic);
    }
    diagnostics
}

fn end_like_the_rest(found: &mut [(String, Severity, Finding)]) {
    let fixes_carriage_returns = found
        .iter()
        .any(|(rule, _, finding)| rule == "no-crlf" && finding.fix.is_some());
    if fixes_carriage_returns {
        let ends = found
            .iter_mut()
            .filter(|(rule, _, _)| rule == "final-newline");
        for fix in ends.filter_map(|(_, _, finding)| finding.fix.as_mut()) {
            "\n".clone_into(&mut fix.replacement);
        }
    }
}

impl FilePlan<'_> {
    fn reads_other_files(&self, rel: &str) -> bool {
        crate::lang::name_of(rel) == "package.json"
            && self.level("json-untrusted-licenses") != Severity::Off
    }

    fn analyze(&self, rel: &str, text: &str) -> Vec<Hit> {
        let mut out = self.built_in(rel, text, Lang::of(rel, text));
        for custom in self.custom_rules(rel) {
            out.extend(self.custom_findings(custom, rel, text));
        }
        out
    }

    fn secrets(&self, rel: &str, text: &str) -> Vec<Hit> {
        let level = self.level(SECRETS);
        let mut found = Vec::new();
        rules::secrets(&FileCtx::new(rel, text, Lang::of(rel, text)), &mut found);
        let found = found.into_iter();
        found
            .map(|finding| (SECRETS.to_owned(), level, finding))
            .collect()
    }

    fn guarded(&self, rel: &str, text: &str, mut found: Vec<Hit>) -> Vec<Hit> {
        let mut findings: Vec<&mut Finding> = found.iter_mut().map(|(_, _, f)| f).collect();
        crate::keep::guard(&self.plan.keeps, rel, text, &mut findings);
        found
    }

    fn built_in(&self, rel: &str, text: &str, lang: Lang) -> Vec<Hit> {
        let ctx = FileCtx::new(rel, text, lang);
        let mut out: Vec<Hit> = Vec::new();
        let mut run = |id: &'static str, check: &dyn Fn(&mut Vec<Finding>)| {
            let level = self.level(id);
            if level == Severity::Off {
                return;
            }
            let mut findings = Vec::new();
            check(&mut findings);
            out.extend(findings.into_iter().map(|f| (id.to_owned(), level, f)));
        };
        let options = &*self.options;
        let unsearched = std::cell::Cell::new(None);
        run("no-em-dash", &|o| rules::no_em_dash(&ctx, o));
        run("no-comments", &|o| rules::no_comments(&ctx, options, o));
        run("secrets", &|o| rules::secrets(&ctx, o));
        run("conflict-markers", &|o| rules::conflict_markers(&ctx, o));
        run("invisible-unicode", &|o| rules::invisible_unicode(&ctx, o));
        run("no-smart-quotes", &|o| rules::no_smart_quotes(&ctx, o));
        run("debug-leftovers", &|o| {
            rules::debug_leftovers(&ctx, options, o);
        });
        run("trailing-whitespace", &|o| {
            rules::trailing_whitespace(&ctx, o);
        });
        run("final-newline", &|o| rules::final_newline(&ctx, o));
        run("no-crlf", &|o| rules::no_crlf(&ctx, o));
        run("todo-comments", &|o| rules::todo_comments(&ctx, o));
        if matches!(lang, Lang::Json | Lang::Jsonc) {
            let is_read_for_keys = self.level("json-duplicate-keys") != Severity::Off;
            run(JSON_SYNTAX, &|o| {
                rules::json_syntax(&ctx, is_read_for_keys, o);
            });
            run("json-duplicate-keys", &|o| {
                unsearched.set(rules::json_duplicate_keys(&ctx, o));
            });
        }
        if lang == Lang::Toml {
            run("toml-syntax", &|o| rules::toml_syntax(&ctx, o));
        }
        run("max-lines", &|o| {
            rules::max_lines(
                &ctx,
                options,
                memchr::memchr_iter(b'\n', text.as_bytes()).count() + 1,
                o,
            );
        });
        let is_unread = out.iter().any(|(rule, ..)| rule == JSON_SYNTAX);
        if let Some(finding) = unsearched.take().filter(|_| !is_unread) {
            out.push(("json-duplicate-keys".to_owned(), Severity::Warn, finding));
        }
        if self.plan.uses_rules_by_language {
            for language in rules::by_language::of(lang, rel) {
                self.by_language(language, &ctx, &mut out);
            }
        }
        end_like_the_rest(&mut out);
        self.guarded(rel, text, out)
    }

    fn by_language(
        &self,
        language: &rules::by_language::Language,
        ctx: &FileCtx<'_>,
        out: &mut Vec<Hit>,
    ) {
        let syntax = language.syntax;
        let mut wanted: Vec<_> = language
            .rules
            .iter()
            .filter(|(id, _)| self.level(id) != Severity::Off)
            .copied()
            .collect();
        wanted.sort_by_key(|(id, _)| std::cmp::Reverse(self.level(id)));
        if wanted.is_empty() && (syntax == JSON_SYNTAX || self.level(syntax) == Severity::Off) {
            return;
        }
        let strictest = wanted.first().map(|(id, _)| self.level(id));
        for (outcome, finding) in (language.check)(ctx, &wanted, &self.options) {
            let (rule, level) = match outcome {
                Seen::Problem(id) => {
                    out.push((id.to_owned(), self.level(id), finding));
                    continue;
                }
                Seen::Unread(HTML_SYNTAX) => (
                    HTML_SYNTAX,
                    self.level_of_syntax(HTML_SYNTAX, Severity::Warn),
                ),
                Seen::Unread(rule) => {
                    let unset = strictest.unwrap_or(Severity::Error);
                    (rule, self.level_of_syntax(rule, unset))
                }
                Seen::Unchecked(rule) => {
                    let level = self.level_of_syntax(rule, Severity::Warn);
                    (rule, level.min(Severity::Warn))
                }
            };
            let named = out
                .iter()
                .find(|(id, ..)| id == rule && rule == JSON_SYNTAX);
            let start = named.map_or(finding.start, |(_, _, named)| named.start);
            if level == Severity::Off || is_silenced_by_name(ctx.text, start, rule) {
                out.push((rule.to_owned(), Severity::Off, finding));
            } else if named.is_none() {
                out.push((rule.to_owned(), level, finding));
            }
        }
    }

    fn custom_rules(&self, rel: &str) -> impl Iterator<Item = &CustomCompiled> {
        self.plan.custom.iter().filter(move |custom| {
            let is_skipped = custom.files.as_ref().map_or_else(
                || {
                    let name = crate::lang::name_of(rel);
                    config::is_config_name(name, cfg!(any(target_os = "macos", windows)))
                },
                |set| !set.is_match(rel),
            );
            !is_skipped && self.custom_level(custom) != Severity::Off
        })
    }

    fn custom_findings<'t>(
        &self,
        custom: &'t CustomCompiled,
        rel: &str,
        text: &'t str,
    ) -> Vec<Hit> {
        let level = self.custom_level(custom);
        let found = custom.regex.find_iter(text).map(move |found| {
            let mut finding = Finding::new(found.start(), found.end(), custom.message.clone());
            if let Some(replace) = &custom.replace {
                let replacement = custom
                    .regex
                    .replace(found.as_str(), replace.as_str())
                    .into_owned();
                finding = finding.with_fix(replacement);
            }
            (custom.reported.clone(), level, finding)
        });
        self.guarded(rel, text, found.collect())
    }
}

fn not_text(rel: &str) -> &'static str {
    if crate::fmt::Kind::detect(rel).is_some() || Lang::detect(rel) != Lang::Text {
        "contains a NUL byte"
    } else {
        "binary"
    }
}

pub(crate) fn preview_fix(
    path: &Path,
    (shown, rel): (&str, &str),
    plan: &Plan,
) -> Result<Option<(String, String)>> {
    if skip_by_name(rel) {
        return Ok(None);
    }
    let file = plan.for_file(rel);
    let len = std::fs::metadata(path).map_or(0, |about| about.len());
    if len > file.options.max_bytes && crate::skipped::too_large(path, len) {
        return Ok(None);
    }
    let _reading = rasp_crash::reading(ENGINE, path);
    let Some(bytes) = read_bytes(path) else {
        return Ok(None);
    };
    let text = match contents(rel, bytes) {
        Contents::Text(text) => text,
        Contents::Damaged(text, _) => {
            let found = file.analyze(rel, &text);
            if found.iter().any(|(_, _, finding)| finding.fix.is_some()) {
                crate::keep::note_left(path, crate::keep::Keep::Foreign);
            }
            return Ok(None);
        }
        Contents::Binary => {
            crate::skipped::asked(path, not_text(rel));
            return Ok(None);
        }
    };
    let found = file.analyze(rel, &text);
    let mut messages = found.iter().map(|(_, _, finding)| &finding.message);
    let has_a_fix = !wanted_fixes(&text, &found).is_empty()
        || messages.any(|text| crate::keep::named_in(text).is_some());
    if !has_a_fix || crate::keep::leaves_alone(path, &text, Change::Content) {
        return Ok(None);
    }
    let fixed = file.fixed((shown, rel), &text, &found)?;
    Ok(fixed.map(|fixed| (text, fixed.text)))
}

pub(crate) fn apply_fixes(text: &str, edits: Vec<Fix>) -> Option<String> {
    apply_counted(text, edits).map(|(result, _)| result)
}

fn apply_counted(text: &str, mut edits: Vec<Fix>) -> Option<(String, usize)> {
    edits.sort_by(|a, b| b.start.cmp(&a.start).then(b.end.cmp(&a.end)));
    let mut floor = usize::MAX;
    edits.retain(|edit| {
        let applies = edit.end <= floor
            && edit.start <= edit.end
            && text.is_char_boundary(edit.start)
            && text.is_char_boundary(edit.end);
        if applies {
            floor = edit.start;
        }
        applies
    });
    let mut result = String::with_capacity(text.len());
    let mut from = 0;
    for edit in edits.iter().rev() {
        result.push_str(text.get(from..edit.start).unwrap_or(""));
        result.push_str(&edit.replacement);
        from = edit.end;
    }
    result.push_str(text.get(from..).unwrap_or(""));
    (result != text).then_some((result, edits.len()))
}

const IGNORE: &str = "rasp-ignore";
const NEXT_LINE: &str = "-next-line";

#[derive(Debug, Default)]
struct Suppressions<'a> {
    lines: HashMap<usize, Suppressed<'a>>,
    names: Vec<Range<usize>>,
}

#[derive(Debug, Default)]
struct Suppressed<'a> {
    every_rule: bool,
    rules: HashSet<&'a str>,
}

const COMMENT_ENDS: [&str; 17] = [
    "*/", "-->", "--%>", "%>", "%}", "#}", "}}", "--]]", "]]", "*)", "-}", "|#", "#>", "=#", "*@",
    "*#", "*}",
];

const ENCLOSING_ENDS: [char; 7] = ['"', '\'', '`', ')', ']', '}', '>'];

fn belongs_to_a_name(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn starts_a_reason(word: &str) -> bool {
    word.strip_prefix("--")
        .is_some_and(|rest| !rest.starts_with(belongs_to_a_name))
}

const fn separates(c: char) -> bool {
    c.is_whitespace() || c == ','
}

const LONGEST_RULE: usize = 128;

#[derive(Clone, Copy)]
struct Ends {
    enclosing: usize,
    comment: usize,
}

impl Ends {
    fn seen_from(self, text: &str, from: usize, to: usize) -> Self {
        let part = text.get(from..to).unwrap_or("");
        let comment = COMMENT_ENDS.iter().filter_map(|end| part.find(end)).min();
        Self {
            enclosing: part
                .find(ENCLOSING_ENDS)
                .map_or(self.enclosing, |at| from + at),
            comment: comment.map_or(self.comment, |at| from + at),
        }
    }
}

struct Piece<'t> {
    forms: [&'t str; 3],
    is_everything: bool,
    is_last: bool,
}

impl<'t> Piece<'t> {
    fn of(text: &'t str, start: usize, end: usize, ends: Ends) -> Self {
        let up_to = |end: usize| text.get(start..end).unwrap_or("");
        let (word, shown) = (up_to(end), up_to(ends.comment));
        let name = up_to(ends.enclosing.min(ends.comment));
        let is_reason = starts_a_reason(word);
        let is_named = !is_reason && !name.is_empty() && name != "\\";
        Self {
            forms: if is_named {
                [name, shown, word]
            } else {
                [""; 3]
            },
            is_everything: is_reason
                || !is_named && (!name.is_empty() || !shown.contains(belongs_to_a_name)),
            is_last: is_reason || ends.comment < end || word.starts_with("--"),
        }
    }

    fn words(&self, start: usize) -> impl Iterator<Item = (usize, &'t str)> {
        let [name, shown, word] = self.forms;
        let is_shown = shown.len() != name.len();
        let is_word = word.len() != shown.len();
        [(true, name), (is_shown, shown), (is_word, word)]
            .into_iter()
            .filter(|(is_new, form)| *is_new && !form.is_empty())
            .map(move |(_, form)| (start, form))
    }
}

fn suppressions<'a>(text: &'a str, index: &LineIndex) -> Suppressions<'a> {
    let mut found = Suppressions::default();
    let markers: Vec<usize> =
        memchr::memmem::find_iter(text.as_bytes(), IGNORE.as_bytes()).collect();
    for markers in markers.chunk_by(|one, other| index.line_of(*one) == index.line_of(*other)) {
        if let Some(&first) = markers.first() {
            let line = index.line_of(first) + 1;
            let end = first + index.rest_of_line(text, line, first).len();
            line_suppressions(text.get(..end).unwrap_or(text), markers, line, &mut found);
        }
    }
    found
        .names
        .sort_unstable_by_key(|name| (name.start, name.end));
    found.names.dedup_by(|next, name| {
        let overlaps = next.start < name.end;
        if overlaps {
            name.end = name.end.max(next.end);
        }
        overlaps
    });
    found
}

fn line_suppressions<'a>(
    text: &'a str,
    markers: &[usize],
    line: usize,
    found: &mut Suppressions<'a>,
) {
    let mut markers = markers.iter().rev().copied().peekable();
    let mut later: Vec<(usize, &'a str)> = Vec::new();
    let mut is_everything = true;
    let mut added = [0; 2];
    let mut named = 0;
    let mut end = text.len();
    while markers.peek().is_some() {
        let before = text.get(..end).unwrap_or("");
        let split = before.char_indices().rfind(|(_, c)| separates(*c));
        let start = split.map_or(0, |(at, c)| at + c.len_utf8());
        let mut ends = Ends {
            enclosing: end,
            comment: end,
        };
        let mut seen = end;
        while let Some(marker) = markers.next_if(|marker| *marker >= start) {
            let mut from = marker + IGNORE.len();
            let after = |from: usize| text.get(from..end).unwrap_or("");
            let is_next = after(from).starts_with(NEXT_LINE);
            from += if is_next { NEXT_LINE.len() } else { 0 };
            from += usize::from(after(from).starts_with(':'));
            ends = ends.seen_from(text, from, seen);
            seen = from;
            let piece = Piece::of(text, from, end, ends);
            let suppressed = found.lines.entry(line + usize::from(is_next)).or_default();
            suppressed.every_rule |= piece.is_everything && (piece.is_last || is_everything);
            for (at, word) in piece.words(from) {
                if can_be_a_rule(word) {
                    _ = suppressed.rules.insert(word);
                }
                if is_rule_name(word) {
                    found.names.push(at..at + word.len());
                }
            }
            if piece.is_last {
                continue;
            }
            for added in added.iter_mut().skip(usize::from(is_next)).take(1) {
                let new = later.iter().skip(*added).map(|(_, word)| *word);
                let new = new.filter(|word| can_be_a_rule(word));
                suppressed.rules.extend(new);
                *added = later.len();
            }
            let new = later.iter().skip(named);
            let new = new.filter(|(_, word)| is_rule_name(word));
            found
                .names
                .extend(new.map(|(at, word)| *at..at + word.len()));
            named = later.len();
        }
        if markers.peek().is_some() {
            ends = ends.seen_from(text, start, seen);
            let piece = Piece::of(text, start, end, ends);
            if piece.is_last {
                later.clear();
                added = [0; 2];
                named = 0;
                is_everything = true;
            }
            is_everything &= piece.is_everything;
            later.extend(piece.words(start));
        }
        end = split.map_or(0, |(at, _)| at);
    }
}

fn can_be_a_rule(named: &str) -> bool {
    named.len() <= LONGEST_RULE || named.starts_with(CUSTOM) && !named.contains(IGNORE)
}

fn is_rule_name(word: &str) -> bool {
    word.starts_with(CUSTOM) || word.len() <= LONGEST_RULE && rules::meta(word).is_some()
}

fn changes_a_name(names: &[Range<usize>], fix: &Fix) -> bool {
    let next = names.partition_point(|name| name.end <= fix.start);
    names.get(next).is_some_and(|name| name.start < fix.end)
}

pub(crate) fn suppressed(text: &str) -> impl Fn(usize, &str) -> bool + use<'_> {
    let suppressions = suppressions(text, &LineIndex::new(text));
    move |line, rule| is_suppressed(&suppressions, line, rule)
}

fn is_suppressed(suppressions: &Suppressions<'_>, line: usize, rule: &str) -> bool {
    suppressions.lines.get(&line).is_some_and(|found| {
        found.rules.contains(rule) || found.every_rule && !rules::by_language::is_about_syntax(rule)
    })
}

fn is_silenced_by_name(text: &str, start: usize, rule: &str) -> bool {
    let index = LineIndex::new(text);
    is_suppressed(&suppressions(text, &index), index.line_of(start) + 1, rule)
}

pub(crate) const LOCKFILE_CONFLICT: &str = "lockfile-conflict";

fn lockfile_conflicts(root: &Path, files: &[PathBuf], plan: &Plan) -> Vec<Diagnostic> {
    const LOCKS: &[(&str, &str)] = &[
        ("package-lock.json", "npm"),
        ("npm-shrinkwrap.json", "npm"),
        ("pnpm-lock.yaml", "pnpm"),
        ("yarn.lock", "yarn"),
        ("bun.lock", "bun"),
        ("bun.lockb", "bun"),
    ];
    let mut by_dir: BTreeMap<String, BTreeMap<&str, &str>> = BTreeMap::new();
    let locks: Vec<&PathBuf> = files
        .par_iter()
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| LOCKS.iter().any(|(lock, _)| name == *lock))
        })
        .collect();
    for path in locks {
        let rel = relative(root, path);
        let (dir, name) = rel.rsplit_once('/').unwrap_or(("", rel.as_str()));
        if let Some((lock, manager)) = LOCKS.iter().find(|(lock, _)| *lock == name) {
            _ = by_dir
                .entry(dir.to_owned())
                .or_default()
                .insert(lock, manager);
        }
    }
    by_dir
        .into_iter()
        .filter_map(|(dir, locks)| {
            let managers: BTreeSet<&str> = locks.values().copied().collect();
            if managers.len() < 2 {
                return None;
            }
            let prefix = if dir.is_empty() {
                String::new()
            } else {
                format!("{dir}/")
            };
            let manifest = format!("{prefix}package.json");
            let path = if root.join(&manifest).is_file() {
                manifest
            } else {
                LOCKS
                    .iter()
                    .find(|(lock, _)| locks.contains_key(lock))
                    .map_or(manifest, |(lock, _)| format!("{prefix}{lock}"))
            };
            let level = plan.level(LOCKFILE_CONFLICT, &path);
            (level != Severity::Off).then(|| Diagnostic {
                rule: LOCKFILE_CONFLICT.into(),
                severity: level,
                path: path.into(),
                line: 1,
                column: 1,
                end_line: 1,
                end_column: 1,
                message: format!(
                    "lockfiles from {} package managers: {}",
                    managers.len(),
                    managers.into_iter().collect::<Vec<_>>().join(", ")
                )
                .into(),
                source: None,
                fixable: false,
                unsafe_fix: false,
            })
        })
        .collect()
}

#[cfg(test)]
mod before;

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{
        FixFailure, Outcome, apply_fixes, collect_files, is_suppressed, settled, suppressions,
    };
    use crate::diagnostic::{Finding, Severity};

    #[test]
    fn only_utf16_is_called_no_utf8_text_when_a_file_has_nul_bytes() {
        let wide = |text: &str, bytes: fn(u16) -> [u8; 2]| -> Vec<u8> {
            text.encode_utf16().flat_map(bytes).collect()
        };
        let text = "SELECT 1;\n";
        for bytes in [wide(text, u16::to_le_bytes), wide(text, u16::to_be_bytes)] {
            assert_eq!(super::why_no_text(&bytes), Some("not UTF-8 text"));
        }
        assert_eq!(super::why_no_text(b"\xe9\n"), Some("not UTF-8 text"));
        assert_eq!(super::why_no_text(b"\xc3\xa9\n"), None);
        for bytes in [&b"SELECT 1;\0\n"[..], b"a\0b\n", b"a\0\0b", b"# a\0\n"] {
            assert_eq!(super::why_no_text(bytes), Some(super::HAS_A_NUL));
        }
    }

    #[test]
    fn the_number_of_fixes_is_told_only_when_every_linter_said_it() {
        let sum = |before: (usize, usize), changed, (files, problems): (usize, usize)| {
            let mut outcome = Outcome {
                files_fixed: before.0,
                fixes_applied: before.1,
                ..Outcome::default()
            };
            outcome.add_fixed(changed, rasp_write::Tally { files, problems });
            (outcome.files_fixed, outcome.fixes_applied)
        };
        assert_eq!(sum((0, 0), 0, (0, 0)), (0, 0));
        assert_eq!(sum((1, 2), 0, (0, 0)), (1, 2));
        assert_eq!(sum((1, 2), 2, (2, 4)), (3, 6));
        assert_eq!(sum((0, 0), 1, (2, 2)), (1, 2));
        assert_eq!(sum((1, 2), 2, (1, 3)), (3, 0), "one file unsaid");
        assert_eq!(sum((1, 0), 1, (1, 3)), (2, 0), "the other tools unsaid");
    }

    #[test]
    fn an_absolute_path_is_the_one_of_the_standard_library() {
        let paths = [
            "/a", "/a/b.c", "/a/../b", "/..", "/a/.b", "/a/b/", "/a//b", "/a/./b", "/a/.", "//a",
            "///a", "/", "/.", "/./a", "a", "./a", "a/", "..",
        ];
        for path in paths.map(Path::new) {
            let found = super::absolute(path).unwrap();
            let wanted = std::path::absolute(path).unwrap();
            assert_eq!(found.as_os_str(), wanted.as_os_str(), "{path:?}");
        }
        assert!(super::absolute(Path::new("")).ok().is_none());
    }

    #[test]
    fn a_path_is_split_like_the_standard_library_splits_it() {
        for path in [
            "", "/", "a", "/a", "a/b", "/a/b.rs", "a/b/", "a//b", "a/./b", "a/.", "a/..", "./a",
            "../a", "/./a", "ü/ß",
        ] {
            let path = Path::new(path);
            let wanted = path
                .parent()
                .and_then(|folder| Some((folder.as_os_str(), path.file_name()?)));
            assert_eq!(super::folder_and_name(path), wanted, "{}", path.display());
        }
    }

    #[test]
    fn the_quick_look_leaves_out_the_same_names() {
        let stems = [
            "a",
            "",
            ".",
            "a.b",
            "a.min",
            "A.MIN",
            "min",
            ".min",
            "a.min.b",
            "package-lock",
            "yarn",
            "a.enc",
            ".a",
            "a.",
            "a.lock",
        ];
        let exts = [
            "ts", "tsx", "js", "jsx", "mjs", "cjs", "py", "rs", "go", "java", "kt", "rb", "php",
            "c", "h", "cc", "cpp", "hpp", "cs", "swift", "css", "html", "vue", "json", "md", "png",
            "a", "o", "map", "snap", "mdx", "scss", "yaml", "yml", "toml", "sh", "sql", "txt",
            "enc", "lock", "sum", "JS", "",
        ];
        for stem in stems {
            for ext in exts {
                let name = format!("{stem}.{ext}");
                let wanted = super::name_skip_with_care(&name);
                assert_eq!(super::name_skip(&name), wanted, "{name}");
                assert_eq!(super::name_skip(&format!("a.min/{name}")), wanted, "{name}");
            }
        }
        assert_eq!(super::name_skip("a.min.js"), Some("minified"));
        assert_eq!(super::name_skip("src/a.js"), None);
    }

    #[test]
    fn a_path_is_split_as_the_standard_library_does() {
        let paths = [
            "/a/b.c",
            "/a",
            "/",
            "a",
            "a/b",
            "./a",
            ".",
            "..",
            "",
            "/a/b/",
            "/a//b",
            "/a/./b",
            "/a/.",
            "/a/..",
            "/a/../b",
            "//a",
            "/./a",
            "a/./b",
            "/a/.b",
            "/a./b",
            "/a/b/c d/\u{e9}",
        ];
        for path in paths.map(Path::new) {
            let wanted = path.parent().zip(path.file_name());
            let found = super::split(path);
            let text = |(dir, name): (&Path, &std::ffi::OsStr)| {
                (dir.as_os_str().to_owned(), name.to_owned())
            };
            assert_eq!(found.map(text), wanted.map(text), "{path:?}");
        }
    }

    #[test]
    fn only_a_target_at_or_above_the_start_makes_a_walk_whole() {
        let whole = |targets: &[&str]| {
            let targets: Vec<_> = targets.iter().map(std::path::PathBuf::from).collect();
            super::Scope::new(&targets).holds_all_below(Path::new("/a/b"))
        };
        assert!(whole(&[]) && whole(&["/a/b"]) && whole(&["/a"]) && whole(&["/c", "/a/b"]));
        assert!(!whole(&["/a/b/c"]) && !whole(&["/a/bc"]) && !whole(&["/c"]));
    }

    #[test]
    fn files_are_skipped_by_the_end_of_their_name() {
        let skipped = [
            "a.map",
            "a/b.SNAP",
            "a.min.js",
            "a.MIN.js.gz",
            "a.min.",
            ".min.",
            "a.b.map",
            ".snap",
            "a.png",
            ".png",
            "a/b.c/x.PNG",
        ];
        for name in skipped {
            assert!(super::skip_by_name(name), "{name}");
        }
        let read = [
            ".map",
            "map",
            "a.min",
            "min.js",
            "a.minimal.js",
            "a.min.d/b.js",
            "a",
            "",
            ".",
            "a.",
            "a.js",
        ];
        for name in read {
            assert!(!super::skip_by_name(name), "{name}");
        }
    }

    #[test]
    fn a_path_below_a_folder_is_cut_as_the_standard_library_does() {
        let roots = [
            "/a", "/a/", "/", "", ".", "/a/b", "/a/.", "a", "./a", "/a//b",
        ];
        let paths = [
            "/a/b",
            "/a/b/",
            "/a/b/.",
            "/a//b",
            "/a/./b",
            "/a/b//c",
            "/a/b/./c",
            "/a",
            "/ab",
            "/a/..",
            "/a/.hid",
            "./b",
            "a/b",
            "./a/b",
            "",
            ".",
            "/",
            "/a/b c/\u{e9}.rs",
            "/a/b/../c",
            "/a/.",
        ];
        for root in roots.map(Path::new) {
            for path in paths.map(Path::new) {
                let cut = path.strip_prefix(root).unwrap_or(path);
                let slashed = cut
                    .to_str()
                    .unwrap()
                    .replace(std::path::MAIN_SEPARATOR, "/");
                assert_eq!(super::relative(root, path), slashed, "{root:?} {path:?}");
            }
        }
    }

    #[test]
    fn many_findings_on_one_long_line_take_little_time() {
        let text = |count: usize| (count, "let word = 1; ".repeat(2 * count));
        crate::growth::in_a_straight_line("findings", 50_000, text, |(count, text)| {
            let found = (0..*count)
                .map(|at| {
                    (
                        "typos".to_owned(),
                        Severity::Error,
                        Finding::new(16 * at, 16 * at + 3, String::new()),
                    )
                })
                .collect();
            let diagnostics = super::to_diagnostics("a.js", text, found);
            assert_eq!(diagnostics.len(), *count);
        });
    }

    #[test]
    fn ignore_comments_are_found_by_line_in_any_order() {
        let text = "// rasp-ignore-next-line rule-a rasp-ignore rule-b\n\
                    x // rasp-ignore rule-c\n\
                    y // rasp-ignore rule-a // rasp-ignore rule-d\n\
                    z\n\
                    // rasp-ignore-next-line\n\
                    w\n";
        let index = LineIndex::new(text);
        let suppressed = suppressions(text, &index);
        let rules = ["rule-a", "rule-b", "rule-c", "rule-d"];
        let silenced: Vec<String> = (0..=7)
            .map(|line| {
                rules
                    .iter()
                    .filter(|rule| is_suppressed(&suppressed, line, rule))
                    .map(|rule| rule.trim_start_matches("rule-"))
                    .collect()
            })
            .collect();
        assert_eq!(silenced, ["", "b", "abc", "ad", "", "", "abcd", ""]);
    }

    #[cfg(windows)]
    #[test]
    fn a_tool_path_without_the_verbatim_prefix_is_relative_to_a_verbatim_root() {
        assert_eq!(
            super::relative(
                Path::new(r"\\?\C:\work\repo"),
                Path::new("C:/work/repo/src/ok.c")
            ),
            "src/ok.c"
        );
    }
    use crate::config::Config;
    use crate::diagnostic::{Fix, LineIndex};

    #[test]
    fn every_marker_on_a_line_names_the_rules_after_it() {
        let all = ["one", "two", "three"].as_slice();
        for (text, here, next) in [
            ("rasp-ignore", all, [].as_slice()),
            ("rasp-ignore one, two", &["one", "two"], &[]),
            ("rasp-ignore: one", &["one"], &[]),
            ("rasp-ignore one -- two", &["one"], &[]),
            ("rasp-ignore -- one", all, &[]),
            ("rasp-ignore-- one", all, &[]),
            ("rasp-ignore one\u{a0}two", &["one", "two"], &[]),
            ("rasp-ignore (one)", &[], &[]),
            ("(rasp-ignore one)", &["one"], &[]),
            ("{% rasp-ignore one%}, two", &["one"], &[]),
            ("rasp-ignore\\", all, &[]),
            ("rasp-ignore-next-line one", &[], &["one"]),
            ("rasp-ignore-next-line", &[], all),
            (
                "rasp-ignore one rasp-ignore-next-line two",
                &["one", "two"],
                &["two"],
            ),
            ("rasp-ignore one */ rasp-ignore two", &["one", "two"], &[]),
            ("rasp-ignore */ rasp-ignore two", all, &[]),
            ("rasp-ignore (rasp-ignore-old )", &[], &[]),
            ("rasp-ignore one (rasp-ignore)", all, &[]),
            ("rasp-ignorerasp-ignore one", &["one"], &[]),
            ("rasp-ignore one\nrasp-ignore two", &["one"], &["two"]),
            ("rasp-ignore\r\n", all, &[]),
        ] {
            let index = LineIndex::new(text);
            let found = suppressions(text, &index);
            for (line, want) in [(1, here), (2, next)] {
                let silent: Vec<&str> = all
                    .iter()
                    .copied()
                    .filter(|rule| is_suppressed(&found, line, rule))
                    .collect();
                assert_eq!(silent, want, "line {line} of {text:?}");
            }
        }
    }

    #[test]
    fn virtualenvs_and_site_packages_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for (path, text) in [
            ("app.py", "x = 1\n"),
            ("myenv/pyvenv.cfg", "home = /usr/bin\n"),
            ("myenv/Lib/site-packages/pkg/mod.py", "y = 2\n"),
            ("myenv/share/data.json", "{}\n"),
            ("vendor-libs/site-packages/other.py", "z = 3\n"),
            ("envs/readme.md", "not a virtualenv\n"),
        ] {
            let file = root.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
        let files: Vec<String> = collect_files(root, &[], &Config::default())
            .unwrap()
            .iter()
            .map(|path| super::relative(root, path))
            .collect();
        assert_eq!(files, ["app.py", "envs/readme.md"]);
    }

    #[test]
    fn a_file_that_keeps_changing_is_given_up_and_named() {
        let grow = |text: &str| {
            let finding = Finding::new(text.len(), text.len(), "grows").with_fix("a");
            vec![("grows".to_owned(), Severity::Warn, finding)]
        };
        let error = settled("a.txt", "a".to_owned(), grow("a"), grow).unwrap_err();
        assert!(error.downcast_ref::<FixFailure>().is_some());
        assert!(error.to_string().contains("a.txt still changes"), "{error}");
    }

    #[test]
    fn the_fixes_of_all_passes_are_counted() {
        let grow = |text: &str| {
            let finding = Finding::new(text.len(), text.len(), "grows").with_fix("a");
            if text.len() < 4 {
                vec![("grows".to_owned(), Severity::Warn, finding)]
            } else {
                Vec::new()
            }
        };
        let fixed = settled("a.txt", "a".to_owned(), grow("a"), grow).unwrap();
        assert_eq!((fixed.text.as_str(), fixed.fixes), ("aaaa", 3));
    }

    #[test]
    fn a_source_folder_with_a_stray_pyvenv_file_is_not_a_virtualenv() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for (path, text) in [
            ("pkg/pyvenv.cfg", "home = /usr/bin\n"),
            ("pkg/core/app.py", "x = 1\n"),
            ("tools/pyvenv.cfg", "home = /usr/bin\n"),
            ("tools/bin/tool.py", "y = 2\n"),
            ("tools/lib/util.py", "y = 2\n"),
            ("posix/pyvenv.cfg", "home = /usr/bin\n"),
            ("posix/bin/python", ""),
            ("posix/lib/tool.py", "y = 2\n"),
            ("windows/pyvenv.cfg", "home = C:/Python\n"),
            ("windows/Scripts/python.exe", ""),
            ("windows/tool.py", "z = 3\n"),
            ("committed/pyvenv.cfg", "home = /usr/bin\n"),
            ("committed/lib/python3.13/site-packages/a.py", "a = 1\n"),
            ("committed/share/data.json", "{}\n"),
        ] {
            let file = root.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
        let files: Vec<String> = collect_files(root, &[], &Config::default())
            .unwrap()
            .iter()
            .map(|path| super::relative(root, path))
            .collect();
        assert_eq!(
            files,
            [
                "pkg/core/app.py",
                "pkg/pyvenv.cfg",
                "tools/bin/tool.py",
                "tools/lib/util.py",
                "tools/pyvenv.cfg"
            ]
        );
    }

    #[test]
    fn fixes_apply_back_to_front_and_skip_overlaps() {
        let edits = vec![
            Fix {
                start: 0,
                end: 1,
                replacement: "X".to_owned(),
            },
            Fix {
                start: 2,
                end: 3,
                replacement: String::new(),
            },
            Fix {
                start: 0,
                end: 3,
                replacement: "overlap".to_owned(),
            },
        ];
        assert_eq!(apply_fixes("abc", edits).as_deref(), Some("Xb"), "applied");
    }

    #[test]
    fn a_python_package_named_like_an_output_folder_is_source() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for path in [
            "coverage/__init__.py",
            "coverage/parser.py",
            "tool/build/__init__.py",
            "tool/build/steps/run.py",
            "build/lib/tool/__init__.py",
            "dist/tool.py",
            "node_modules/__init__.py",
        ] {
            let file = root.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, "x = 1\n").unwrap();
        }
        let files: Vec<String> = collect_files(root, &[], &Config::default())
            .unwrap()
            .iter()
            .map(|path| super::relative(root, path))
            .collect();
        assert_eq!(
            files,
            [
                "coverage/__init__.py",
                "coverage/parser.py",
                "tool/build/__init__.py",
                "tool/build/steps/run.py"
            ]
        );
    }
}
