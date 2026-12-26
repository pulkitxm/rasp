mod entered;
mod path_order;
mod tracked;
mod walk;

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
#[cfg(unix)]
use std::ffi::OsString;
use std::ops::Range;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anyhow::Result;
use globset::GlobSet;
use rayon::prelude::*;
use regex::Regex;

use crate::cache::{self, Computed, FileState, ResultCache};
use crate::config::{self, Config, Group, Home, RuleSetting, Tree};
use crate::diagnostic::{Diagnostic, Finding, Fix, LineIndex, Severity};
pub(crate) use crate::jvm_package::is_jvm_package;
use crate::lang::Lang;
use crate::lsp::details::Detail;
use crate::rules::{self, CATALOG, FileCtx, Options};
use crate::skipped::Skipped;
#[cfg(unix)]
pub(crate) use tracked::{forget as forget_index, index_file};
use walk::{PassesBy, Walk};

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

const SKIPPED_NAMES: &[&str] = &[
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
}

impl Request<'_> {
    pub(crate) fn within(&self) -> Option<Vec<PathBuf>> {
        let within: Vec<PathBuf> = self.only.iter().flatten().cloned().collect();
        (self.only.is_none() || !within.is_empty()).then_some(within)
    }
}

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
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
    Unformatted,
    FixFailed,
    Unsaved,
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
                } else {
                    Problem::SetupUnused
                }
            } else if error.is::<crate::tools::FileFailure>() {
                Problem::FileFailed
            } else if error.is::<crate::tools::FixFailure>() || crate::tools::is_refused_fix(error)
            {
                Problem::FixFailed
            } else if error.downcast_ref::<Unsaved>().is_some() {
                Problem::Unsaved
            } else {
                Problem::Failed
            },
            message: format!("{error:#}"),
        }
    }
}

impl Problem {
    const ALL: [Self; 10] = [
        Self::Missing,
        Self::NotInstalled,
        Self::Failed,
        Self::FileFailed,
        Self::Unread,
        Self::RulesLeftOut,
        Self::SetupUnused,
        Self::Unformatted,
        Self::FixFailed,
        Self::Unsaved,
    ];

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
            Self::Unformatted => "could not format every file",
            Self::FixFailed => "could not fix every file",
            Self::Unsaved => "could not save every fix",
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
}

#[derive(Debug)]
struct CustomCompiled {
    id: String,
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
    levels: BTreeMap<&'static str, Severity>,
    engine_levels: BTreeMap<String, Severity>,
    rule_filter: Vec<String>,
    overrides: Vec<OverrideCompiled>,
    custom: Vec<CustomCompiled>,
    options: Arc<Options>,
    base_options: BTreeMap<String, toml::Table>,
    file_options: Mutex<HashMap<Vec<usize>, Arc<Options>>>,
}

impl Plan {
    pub(crate) fn new(config: &Config, rule_filter: &[String]) -> Result<Self> {
        let mut levels = BTreeMap::new();
        for meta in CATALOG {
            let level = if rule_filter.is_empty() {
                rules::base_level(config, meta)
            } else if rule_filter.iter().any(|r| r == meta.id) {
                match rules::base_level(config, meta) {
                    Severity::Off => meta.strict,
                    level => level,
                }
            } else {
                Severity::Off
            };
            _ = levels.insert(meta.id, level);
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
            .filter(|c| rule_filter.is_empty() || rule_filter.contains(&c.id))
            .map(|c| {
                Ok(CustomCompiled {
                    id: c.id.clone(),
                    regex: Regex::new(&c.pattern)?,
                    message: c.message.clone(),
                    files: if c.files.is_empty() {
                        None
                    } else {
                        Some(config::globset(&c.files)?)
                    },
                    level: config
                        .setting(&c.id)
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
        Ok(Self {
            levels,
            engine_levels,
            rule_filter: rule_filter.to_vec(),
            overrides,
            custom,
            options: Arc::new(Options::from_config(config)),
            base_options: option_tables(&config.rules),
            file_options: Mutex::new(HashMap::new()),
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
                Arc::new(Options::from_tables(|rule| tables.get(rule)))
            },
        )))
    }

    fn level(&self, rule: &str, path: &str) -> Severity {
        self.for_file(path).level(rule)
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

    fn level(&self, rule: &str) -> Severity {
        let base = self.plan.levels.get(rule).copied();
        self.overridden(rule, base.unwrap_or(Severity::Off))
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
        if path.is_dir() {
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
}

impl<'a> Layout<'a> {
    pub(crate) const fn of(root: &'a Path) -> Self {
        Self {
            root,
            passes_by: &|_| false,
            nested: AtomicBool::new(false),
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

#[derive(Debug)]
pub(crate) struct WalkEntry {
    pub(crate) path: PathBuf,
    pub(crate) is_dir: bool,
}

const OUTPUT_DIRS: &[&str] = &["build", "dist", "out", "target", "coverage"];

pub(crate) fn is_excluded_dir(start: &Path, dir: &Path) -> bool {
    is_pruned_dir(start, dir, false)
}

pub(crate) use entered::{entered, note_entered};
pub(crate) use path_order::{is_plain, sort as sort_by_path};
pub(crate) use tracked::index_asked_for;
pub(crate) use walk::{VIRTUALENV, is_virtualenv};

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
            || (!vendored && is_vendored(dir))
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
    file.ancestors()
        .skip(1)
        .flat_map(|dir| {
            let above = dir != top && top.starts_with(dir);
            [
                Some(".ignore"),
                Some(".raspignore"),
                above.then_some(".gitignore"),
            ]
            .into_iter()
            .flatten()
            .map(|name| dir.join(name))
        })
        .any(|rules| {
            ignore::gitignore::Gitignore::new(rules)
                .0
                .matched_path_or_any_parents(file, false)
                .is_ignore()
        })
}

pub(crate) fn is_left_out(
    start: &Path,
    file: &Path,
    configure: impl FnOnce(&mut ignore::WalkBuilder),
) -> bool {
    let mut builder = ignore::WalkBuilder::new(start);
    configure(&mut builder);
    let matcher = builder.build_matchers().pop();
    matcher
        .zip(file.strip_prefix(start).ok())
        .is_some_and(|(mut matcher, inside)| matcher.matched(inside, false).is_ignore())
}

pub(crate) fn is_excluded(root: &Path, file: &Path) -> bool {
    let entry = WalkEntry {
        path: file.to_path_buf(),
        is_dir: false,
    };
    Tree::new(root, None).is_ok_and(|tree| listed(root, vec![entry], &tree).is_empty())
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
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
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
            raspignore,
            chooses_files: layout.is_some(),
            wants: &|path| scope.holds(path),
            enters: &|dir| !is_pruned_name(start, dir, vendored),
            passes_by: &|dir| layout.is_some_and(|layout| (layout.passes_by)(dir)),
            configured: &|dir| {
                if let Some(layout) = layout {
                    layout.configured(dir);
                }
            },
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

    fn holds(&self, path: &Path) -> bool {
        self.targets.is_empty()
            || self.leading_there.contains(path)
            || path.ancestors().any(|above| self.targets.contains(above))
    }
}

#[expect(
    clippy::filetype_is_file,
    reason = "only regular files are read so FIFOs and sockets never block the walk"
)]
pub(crate) fn is_regular_file(file_type: std::fs::FileType) -> bool {
    file_type.is_file()
}

pub(crate) fn below<'a>(dir: &Path, path: &'a Path) -> Option<&'a Path> {
    path.strip_prefix(dir)
        .or_else(|_| dunce::simplified(path).strip_prefix(dunce::simplified(dir)))
        .ok()
}

pub(crate) fn is_stream(path: &Path) -> bool {
    path == Path::new("/dev/stdin")
        || path.starts_with("/dev/fd")
        || path.starts_with("/proc/self/fd")
}

fn plainly_below<'a>(root: &Path, path: &'a Path) -> Option<&'a str> {
    let below = path.to_str()?.strip_prefix(root.to_str()?)?;
    let below = below.strip_prefix('/')?;
    let plain = !below.starts_with('/') && !below.starts_with("./");
    (std::path::MAIN_SEPARATOR == '/' && plain).then_some(below)
}

pub(crate) fn relative(root: &Path, path: &Path) -> String {
    if let Some(below) = plainly_below(root, path) {
        return below.to_owned();
    }
    let rel = below(root, path).unwrap_or(path);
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
    let name = rel.rsplit('/').next().unwrap_or(rel);
    if SKIPPED_NAMES.contains(&name) {
        return Some("lock file");
    }
    let lower = name.to_ascii_lowercase();
    let ext = lower
        .rsplit_once('.')
        .filter(|(stem, _)| !stem.is_empty())
        .map(|(_, ext)| ext);
    if lower.contains(".min.") {
        Some("minified")
    } else if ext.is_some_and(|ext| ext == "map" || ext == "snap") {
        Some("generated")
    } else if is_encrypted(&lower) {
        Some("encrypted")
    } else {
        ext.is_some_and(|ext| BINARY_EXTENSIONS.contains(&ext))
            .then_some("binary")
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

pub(crate) fn select_groups_past(
    request: &Request<'_>,
    passes_by: PassesBy<'_>,
) -> Result<Vec<Group>> {
    let Some(within) = request.within() else {
        return Ok(Vec::new());
    };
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
    let entries = walk_noting(starts, &within, ALL_FILES, true, vendored, Some(&layout));
    grouped(request, entries, &layout)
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
    layout: &Layout<'_>,
) -> Result<Vec<Group>> {
    if request.only.is_none() {
        name_excluded(request.tree, request.root, &request.paths)?;
    }
    let mut files = file_paths(request.root, entries);
    if let Some(only) = &request.only {
        files.retain(|path| only.contains(path));
    }
    if layout.is_nested() {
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
        diagnostic.path = home.shown(root, &diagnostic.path);
    }
    diagnostic
}

pub(crate) fn read_text(path: impl AsRef<Path>) -> std::io::Result<String> {
    let mut text = std::fs::read_to_string(path)?;
    if text.starts_with('\u{feff}') {
        text.replace_range(..'\u{feff}'.len_utf8(), "");
    }
    Ok(text)
}

pub(crate) fn read_source(path: &Path, rel: &str) -> Option<String> {
    if skip_by_name(rel) {
        return None;
    }
    decode(read_bytes(path)?)
}

const FREE_FILE_WAITS: u32 = 10;

fn once_a_file_is_free<T>(open: impl Fn() -> std::io::Result<T>) -> std::io::Result<T> {
    let mut waits = 0..FREE_FILE_WAITS;
    loop {
        match open() {
            Err(error) if rasp_write::has_too_many_open_files(&error) => {
                let Some(wait) = waits.next() else {
                    return Err(error);
                };
                std::thread::sleep(Duration::from_millis(1 << wait));
            }
            done => return done,
        }
    }
}

pub(crate) fn read_bytes(path: &Path) -> Option<Vec<u8>> {
    once_a_file_is_free(|| rasp_write::read(path))
        .map_err(|error| crate::skipped::read_error(path, &error))
        .ok()
}

pub(crate) fn is_binary(bytes: &[u8]) -> bool {
    let probe = bytes.get(..bytes.len().min(8192)).unwrap_or(bytes);
    memchr::memchr(0, probe).is_some()
}

pub(crate) fn decode(bytes: Vec<u8>) -> Option<String> {
    if is_binary(&bytes) {
        return None;
    }
    String::from_utf8(bytes).ok()
}

pub(crate) fn result_cache(
    request: &Request<'_>,
    home: &Home,
    tool: &str,
    shared: &ResultCache,
) -> ResultCache {
    shared.fork(cache::namespace(
        tool,
        &[
            &home.base.to_string_lossy(),
            &format!("{:?}", home.config),
            &request.rule_filter.join("\n"),
        ],
    ))
}

pub(crate) struct Planned<'a> {
    pub(crate) group: &'a Group,
    pub(crate) at_root: bool,
    pub(crate) plan: Plan,
    pub(crate) results: ResultCache,
}

pub(crate) fn scopes<'a>(
    request: &Request<'_>,
    groups: &'a [Group],
    tool: &str,
    shared: &ResultCache,
) -> Result<Vec<Planned<'a>>> {
    let home = request.tree.home(request.root)?;
    drop(Plan::new(&home.config, &request.rule_filter)?);
    let custom_ids: Vec<&str> = std::iter::once(&home)
        .chain(groups.iter().map(|group| &group.home))
        .flat_map(|home| home.config.custom.iter().map(|custom| custom.id.as_str()))
        .collect();
    rules::check_ids(&request.rule_filter, "", &custom_ids)?;
    groups
        .iter()
        .map(|group| {
            Ok(Planned {
                group,
                at_root: group.home.base == request.root,
                plan: Plan::new(&group.home.config, &request.rule_filter)?,
                results: result_cache(request, &group.home, tool, shared),
            })
        })
        .collect()
}

type Selected = (Arc<Home>, Arc<Plan>, PathBuf);

pub(crate) fn select_planned(request: &Request<'_>) -> Result<Vec<Selected>> {
    let mut files = Vec::new();
    for Group { home, files: paths } in select_groups(request)? {
        let plan = Arc::new(Plan::new(&home.config, &request.rule_filter)?);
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

pub(crate) fn run(request: &Request<'_>, progress: &(dyn Fn(usize) + Sync)) -> Result<Outcome> {
    let started = Instant::now();
    let shared = ResultCache::open(request.root, "check", 0);
    let whole_project = request.paths.is_empty() && request.only.is_none();
    let ((), groups) = rayon::join(
        || {
            if whole_project {
                shared.preload();
            }
        },
        || select_groups(request),
    );
    let groups = groups?;
    let scopes = scopes(request, &groups, "check", &shared)?;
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
    let unsaved = Mutex::new(Vec::new());
    let skipped = Mutex::new(Vec::new());
    let mut diagnostics: Vec<Diagnostic> = scopes
        .par_iter()
        .flat_map(|scope| {
            scope
                .group
                .files
                .par_chunk_by(|a, b| a.parent() == b.parent())
                .flat_map(|files| files.par_chunks(STATES_AT_ONCE))
                .flat_map(|files| files.par_iter().zip(cache::states(files)))
                .map(move |(path, state)| (scope, path, state))
        })
        .flat_map_iter(|(scope, path, state)| {
            let home = &scope.group.home;
            let slot = relative(request.root, path);
            let own = (!scope.at_root).then(|| home.rel(path));
            let result = cached_check(
                &scope.results,
                (path, state),
                (&slot, own.as_deref().unwrap_or(&slot)),
                &scope.plan,
                request.fix,
            );
            let done = checked.fetch_add(1, Ordering::Relaxed) + 1;
            if done.is_multiple_of(64) {
                progress(done);
            }
            let mut found = match result {
                Checked::Skipped(reason) => {
                    skipped
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push(Skipped::new(&slot, reason));
                    Vec::new()
                }
                Checked::File(file) => {
                    if file.fixes > 0 {
                        _ = fixed_files.fetch_add(1, Ordering::Relaxed);
                        _ = fixes_applied.fetch_add(file.fixes, Ordering::Relaxed);
                    }
                    if let Some(error) = file.unsaved {
                        unsaved
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .push(ToolFailure::new("check", &error.into()));
                    }
                    file.diagnostics
                }
                Checked::Unread => {
                    _ = unread.fetch_add(1, Ordering::Relaxed);
                    Vec::new()
                }
            };
            if !scope.at_root {
                for diagnostic in &mut found {
                    diagnostic.path = home.shown(request.root, &diagnostic.path);
                }
            }
            found
        })
        .collect();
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
    let files_checked = files.saturating_sub(skipped.len() + unread.into_inner());
    skipped.extend(crate::skipped::reported(request.root));
    skipped.sort();
    let mut failed = unsaved.into_inner().unwrap_or_else(PoisonError::into_inner);
    failed.extend(crate::skipped::failures("check"));
    Outcome {
        notes: Vec::new(),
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

#[derive(Debug)]
struct FileResult {
    diagnostics: Vec<Diagnostic>,
    fixes: usize,
    unsaved: Option<Unsaved>,
}

enum Checked {
    File(FileResult),
    Skipped(&'static str),
    Unread,
}

fn cached_check(
    results: &ResultCache,
    (path, state): (&Path, std::io::Result<FileState>),
    (slot, rel): (&str, &str),
    plan: &Plan,
    fix: bool,
) -> Checked {
    if let Some(reason) = name_skip(rel) {
        return Checked::Skipped(reason);
    }
    let state = match state {
        Ok(state) => state,
        Err(error) => return unreadable(path, &error),
    };
    let file = plan.for_file(rel);
    let len = rasp_write::held(path).map_or(state.len, |held| held.len() as u64);
    let large = len > file.options.max_bytes;
    if large && file.level("max-file-size") == Severity::Off {
        return Checked::Skipped("over the size limit");
    }
    let found = if large {
        file.oversized(rel, len)
    } else {
        let read = results.get_or_compute_known(path, slot, &state, |bytes| {
            let bytes = bytes?;
            let utf16 = bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]);
            let binary = !utf16 && is_binary(&bytes);
            Some(Computed::keep(
                decode(bytes)
                    .map(|text| file.check(rel, &text))
                    .ok_or(binary),
            ))
        });
        match read {
            Some(Ok(found)) => found,
            Some(Err(binary)) => return Checked::Skipped(not_text(rel, binary)),
            None => {
                return match std::fs::read(path) {
                    Err(error) => unreadable(path, &error),
                    Ok(_) => Checked::Skipped("changed while rasp was running"),
                };
            }
        }
    };
    if fix
        && found.iter().any(|d| d.fixable)
        && let Some(fixed) = file.fix(path, rel)
    {
        return Checked::File(fixed);
    }
    Checked::File(FileResult {
        diagnostics: found,
        fixes: 0,
        unsaved: None,
    })
}

fn unreadable(path: &Path, error: &std::io::Error) -> Checked {
    if error.kind() == std::io::ErrorKind::NotFound {
        return Checked::Skipped("removed while rasp was running");
    }
    crate::skipped::read_error(path, error);
    Checked::Unread
}

impl FilePlan<'_> {
    fn oversized(&self, rel: &str, len: u64) -> Vec<Diagnostic> {
        let severity = self.level("max-file-size");
        vec![Diagnostic {
            rule: "max-file-size".to_owned(),
            severity,
            path: rel.to_owned(),
            line: 1,
            column: 1,
            end_line: 1,
            end_column: 1,
            message: format!("{len} bytes, budget is {}", self.options.max_bytes),
            source: None,
            fixable: false,
        }]
    }

    fn check(&self, rel: &str, text: &str) -> Vec<Diagnostic> {
        to_diagnostics(rel, text, self.analyze(rel, text, Lang::detect(rel)))
    }

    fn fix(&self, path: &Path, rel: &str) -> Option<FileResult> {
        let text = decode(read_bytes(path)?)?;
        let found = self.analyze(rel, &text, Lang::detect(rel));
        let edits = wanted_fixes(&text, &found);
        let fixes = edits.len();
        let mut unsaved = None;
        if fixes > 0
            && let Some(updated) = apply_fixes(&text, edits)
        {
            match crate::write::update(path, &text, &updated) {
                Ok(()) => {
                    return Some(FileResult {
                        diagnostics: self.check(rel, &updated),
                        fixes,
                        unsaved,
                    });
                }
                Err(error) => unsaved = Some(Unsaved::new(path, error)),
            }
        }
        Some(FileResult {
            diagnostics: to_diagnostics(rel, &text, found),
            fixes: 0,
            unsaved,
        })
    }
}

pub(crate) fn wanted_fixes(text: &str, found: &[(String, Severity, Finding)]) -> Vec<Fix> {
    let index = LineIndex::new(text);
    let suppressed = suppressions(text, &index);
    found
        .iter()
        .filter_map(|(rule, _, finding)| Some((rule, finding, finding.fix.as_ref()?)))
        .filter(|(rule, finding, fix)| {
            !is_suppressed(&suppressed, index.line_of(finding.start) + 1, rule)
                && !changes_a_name(&suppressed.names, fix)
        })
        .map(|(_, _, fix)| fix.clone())
        .collect()
}

pub(crate) fn to_diagnostics(
    rel: &str,
    text: &str,
    found: Vec<(String, Severity, Finding)>,
) -> Vec<Diagnostic> {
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
        if is_suppressed(&suppressed, line, &rule) {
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
            rule,
            severity,
            path: rel.to_owned(),
            line,
            column,
            end_line,
            end_column,
            message: finding.message,
            source: Some(shown.1.clone()),
        };
        crate::lsp::details::record(&diagnostic, || {
            Detail::at(finding.start..finding.end).with_fix(fix.into_iter().collect(), true)
        });
        diagnostics.push(diagnostic);
    }
    diagnostics
}

impl FilePlan<'_> {
    fn analyze(&self, rel: &str, text: &str, lang: Lang) -> Vec<(String, Severity, Finding)> {
        let ctx = FileCtx::new(rel, text, lang);
        let mut out: Vec<(String, Severity, Finding)> = Vec::new();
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
        if lang == Lang::Json {
            run("json-syntax", &|o| rules::json_syntax(&ctx, o));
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
        for custom in &self.plan.custom {
            let skipped = custom.files.as_ref().map_or_else(
                || {
                    let name = rel.rsplit('/').next().unwrap_or(rel);
                    config::is_config_name(name, cfg!(any(target_os = "macos", windows)))
                },
                |set| !set.is_match(rel),
            );
            if skipped {
                continue;
            }
            let level = self.overridden(&custom.id, custom.level);
            if level == Severity::Off {
                continue;
            }
            for found in custom.regex.find_iter(text) {
                let mut finding = Finding::new(found.start(), found.end(), custom.message.clone());
                if let Some(replace) = &custom.replace {
                    let replacement = custom
                        .regex
                        .replace(found.as_str(), replace.as_str())
                        .into_owned();
                    finding = finding.with_fix(replacement);
                }
                out.push((format!("custom/{}", custom.id), level, finding));
            }
        }
        out
    }
}

fn not_text(rel: &str, is_binary: bool) -> &'static str {
    if is_binary && crate::fmt::Kind::detect(rel).is_some() {
        "contains a NUL byte"
    } else if is_binary {
        "binary"
    } else {
        "not UTF-8 text"
    }
}

pub(crate) fn preview_fix(path: &Path, rel: &str, plan: &Plan) -> Option<(String, String)> {
    if skip_by_name(rel) {
        return None;
    }
    let bytes = read_bytes(path)?;
    let is_binary = is_binary(&bytes);
    let Some(text) = decode(bytes) else {
        crate::skipped::asked(path, not_text(rel, is_binary));
        return None;
    };
    let found = plan.for_file(rel).analyze(rel, &text, Lang::detect(rel));
    let edits = wanted_fixes(&text, &found);
    if edits.is_empty() {
        return None;
    }
    let updated = apply_fixes(&text, edits)?;
    Some((text, updated))
}

pub(crate) fn apply_fixes(text: &str, mut edits: Vec<Fix>) -> Option<String> {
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
    let mut copied = 0;
    for edit in edits.iter().rev() {
        result.push_str(text.get(copied..edit.start).unwrap_or_default());
        result.push_str(&edit.replacement);
        copied = edit.end;
    }
    result.push_str(text.get(copied..).unwrap_or_default());
    (result != text).then_some(result)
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

const LONGEST_RULE: usize = 128;

fn suppressions<'a>(text: &'a str, index: &LineIndex) -> Suppressions<'a> {
    let mut found = Suppressions::default();
    let markers: Vec<usize> =
        memchr::memmem::find_iter(text.as_bytes(), IGNORE.as_bytes()).collect();
    for markers in markers.chunk_by(|one, other| index.line_of(*one) == index.line_of(*other)) {
        if let Some(&first) = markers.first() {
            let line = index.line_of(first) + 1;
            let markers = markers.iter().map(|at| at - first);
            line_suppressions(
                (first, index.rest_of_line(text, line, first)),
                markers,
                line,
                &mut found,
            );
        }
    }
    found
        .names
        .sort_unstable_by_key(|name| (name.start, name.end));
    found.names.dedup();
    found
}

fn line_suppressions<'a>(
    (line_start, line): (usize, &'a str),
    markers: impl DoubleEndedIterator<Item = usize>,
    number: usize,
    found: &mut Suppressions<'a>,
) {
    let ends_list = |word: &str| ["--", "*/", "-->"].iter().any(|end| word.starts_with(end));
    let allowed = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '/';
    let mut markers = markers.rev().peekable();
    let mut rules: Vec<(usize, &'a str)> = Vec::new();
    let mut added = [0; 2];
    let mut named_rules = 0;
    let mut left = Some(line);
    while let Some(part) = left {
        let (before, word) = part
            .rsplit_once(|c: char| c.is_whitespace() || c == ',')
            .map_or((None, part), |(before, word)| (Some(before), word));
        left = before;
        let word_end = part.len();
        let word_start = word_end - word.len();
        let rule_start = word
            .rfind(|c: char| !allowed(c))
            .map_or(word_start, |at| word_start + at + 1);
        while let Some(marker) = markers.next_if(|marker| *marker >= word_start) {
            let named = line.get(marker + IGNORE.len()..word_end).unwrap_or("");
            let (next, named) = named
                .strip_prefix(NEXT_LINE)
                .map_or((false, named), |rest| (true, rest));
            let suppressed = found.lines.entry(number + usize::from(next)).or_default();
            if ends_list(named) {
                suppressed.every_rule = true;
                continue;
            }
            let is_rule = !named.is_empty() && word_end - named.len() >= rule_start;
            if is_rule && can_be_a_rule(named) {
                _ = suppressed.rules.insert(named);
            }
            if is_rule && is_rule_name(named) {
                let end = line_start + word_end;
                found.names.push(end - named.len()..end);
            }
            suppressed.every_rule |= !is_rule && rules.is_empty();
            for added in added.iter_mut().skip(usize::from(next)).take(1) {
                let new = rules.iter().skip(*added);
                suppressed.rules.extend(new.map(|(_, rule)| *rule));
                *added = rules.len();
            }
            let new = rules.iter().skip(named_rules);
            let new = new.filter(|(_, rule)| is_rule_name(rule));
            found
                .names
                .extend(new.map(|(start, rule)| *start..start + rule.len()));
            named_rules = rules.len();
        }
        if ends_list(word) {
            rules.clear();
            added = [0; 2];
            named_rules = 0;
        } else if !word.is_empty() && rule_start == word_start {
            rules.push((line_start + word_start, word));
        }
    }
}

fn can_be_a_rule(named: &str) -> bool {
    named.len() <= LONGEST_RULE || named.starts_with("custom/") && !named.contains(IGNORE)
}

fn is_rule_name(word: &str) -> bool {
    word.starts_with("custom/") || word.len() <= LONGEST_RULE && rules::meta(word).is_some()
}

fn changes_a_name(names: &[Range<usize>], fix: &Fix) -> bool {
    let next = names.partition_point(|name| name.end <= fix.start);
    names.get(next).is_some_and(|name| name.start < fix.end)
}

fn is_suppressed(suppressions: &Suppressions<'_>, line: usize, rule: &str) -> bool {
    suppressions
        .lines
        .get(&line)
        .is_some_and(|found| found.every_rule || found.rules.contains(rule))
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
                rule: LOCKFILE_CONFLICT.to_owned(),
                severity: level,
                path,
                line: 1,
                column: 1,
                end_line: 1,
                end_column: 1,
                message: format!(
                    "lockfiles from {} package managers: {}",
                    managers.len(),
                    managers.into_iter().collect::<Vec<_>>().join(", ")
                ),
                source: None,
                fixable: false,
            })
        })
        .collect()
}

#[cfg(test)]
mod before;

#[cfg(test)]
mod tests {
    use super::{apply_fixes, collect_files, is_suppressed, suppressions};

    #[test]
    fn many_findings_on_one_long_line_take_little_time() {
        let text = "let word = 1; ".repeat(60_000);
        let found = (0..50_000)
            .map(|at| {
                (
                    "typos".to_owned(),
                    crate::diagnostic::Severity::Error,
                    crate::diagnostic::Finding::new(16 * at, 16 * at + 3, String::new()),
                )
            })
            .collect();
        let started = std::time::Instant::now();
        let diagnostics = super::to_diagnostics("a.js", &text, found);
        assert_eq!(diagnostics.len(), 50_000);
        assert!(
            started.elapsed() < std::time::Duration::from_secs(10),
            "{:?}",
            started.elapsed()
        );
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
                std::path::Path::new(r"\\?\C:\work\repo"),
                std::path::Path::new("C:/work/repo/src/ok.c")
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
            ("rasp-ignore (one)", all, &[]),
            ("rasp-ignore-next-line one", &[], &["one"]),
            ("rasp-ignore-next-line", &[], all),
            (
                "rasp-ignore one rasp-ignore-next-line two",
                &["one", "two"],
                &["two"],
            ),
            ("rasp-ignore one */ rasp-ignore two", &["one", "two"], &[]),
            ("rasp-ignore */ rasp-ignore two", all, &[]),
            ("rasp-ignore (rasp-ignore-old )", all, &[]),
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
