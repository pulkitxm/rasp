#![cfg_attr(target_family = "wasm", allow(dead_code))]

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::ops::{Add, AddAssign};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use anyhow::{Context, Result};
use colored::Colorize;
use log::{debug, error, warn};
use ruff_db::diagnostic::{Diagnostic, DiagnosticId, LintName, SecondaryCode};
use ruff_linter::codes::Rule;
use ruff_linter::linter::{FixTable, FixerResult, ParseSource, lint_only, parse_unchecked_source};
use ruff_linter::package::PackageRoot;
use ruff_linter::packaging::detect_package_root;
use ruff_linter::settings::types::{PreviewMode, UnsafeFixes};
use ruff_linter::settings::{LinterSettings, flags};
use ruff_linter::source_kind::{SourceError, SourceKind, SourceKindDiff};
use ruff_linter::toml::{TomlFixerResult, lint_fix_toml, lint_toml};
use ruff_linter::{IOError, Violation, fs};
use ruff_notebook::{NotebookError, NotebookIndex};
use ruff_python_ast::{SourceType, TomlSourceType};
use ruff_source_file::SourceFileBuilder;
use ruff_text_size::TextRange;
use ruff_workspace::resolver::Project;
use ruff_workspace::script::script;
use rustc_hash::FxHashMap;

use crate::args::ConfigArguments;
use crate::cache::{Cache, FileCache, FileCacheKey, ScriptCacheMode};
use crate::careful::lint_fix;
use crate::chosen::Chosen;
use crate::findings::{self, Packed};
use crate::linked::Unwritten;
use crate::reach::Reach;
use crate::recall;
use crate::repairs::{Repairs, Watched};

/// A collection of [`Diagnostic`]s and additional information needed to render them.
///
/// Note that `notebook_indexes` may be empty if there are no diagnostics because the
/// `NotebookIndex` isn't cached in this case. This isn't a problem for any current uses as of
/// 2025-08-12, which are all related to diagnostic rendering, but could be surprising if used
/// differently in the future.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Diagnostics {
    pub(crate) inner: Vec<Diagnostic>,
    pub(crate) recalled: Vec<Packed>,
    pub(crate) reach: Option<Reach>,
    pub(crate) fixed: FixMap,
    pub(crate) notebook_indexes: FxHashMap<String, NotebookIndex>,
}

impl Diagnostics {
    pub(crate) fn new(
        diagnostics: Vec<Diagnostic>,
        notebook_indexes: FxHashMap<String, NotebookIndex>,
    ) -> Self {
        Self {
            inner: diagnostics,
            recalled: Vec::new(),
            reach: None,
            fixed: FixMap::default(),
            notebook_indexes,
        }
    }

    /// Generate [`Diagnostics`] based on a [`SourceError`].
    fn from_source_error(
        err: &SourceError,
        path: Option<&Path>,
        settings: &LinterSettings,
    ) -> Self {
        match err {
            // IO errors.
            SourceError::Io(_)
            | SourceError::Notebook(NotebookError::Io(_) | NotebookError::Json(_)) => {
                let path_or_stdin = path.unwrap_or_else(|| Path::new("-"));
                note_unread(path_or_stdin, err);
                let closed = path.is_some_and(|path| crate::undone::is_closed(path, err));
                if closed || settings.rules.enabled(Rule::IOError) {
                    let name = path.map_or_else(|| "-".into(), Path::to_string_lossy);
                    let source_file = SourceFileBuilder::new(name, "").finish();
                    Self::new(
                        vec![
                            IOError {
                                message: err.to_string(),
                            }
                            .into_diagnostic(TextRange::default(), &source_file),
                        ],
                        FxHashMap::default(),
                    )
                } else {
                    match path {
                        Some(path) => {
                            warn!(
                                "{}{}{} {err}",
                                "Failed to lint ".bold(),
                                fs::relativize_path(path).bold(),
                                ":".bold()
                            );
                        }
                        None => {
                            warn!("{}{} {err}", "Failed to lint".bold(), ":".bold());
                        }
                    }

                    Self::default()
                }
            }
            // Syntax errors.
            SourceError::Notebook(
                NotebookError::InvalidJson(_)
                | NotebookError::InvalidSchema(_)
                | NotebookError::InvalidFormat(_),
            ) => {
                let name = path.map_or_else(|| "-".into(), Path::to_string_lossy);
                note_unparsed(&name);
                let dummy = SourceFileBuilder::new(name, "").finish();
                Self::new(
                    vec![Diagnostic::invalid_syntax(dummy, err, TextRange::default())],
                    FxHashMap::default(),
                )
            }
        }
    }
}

fn pack_of(findings: &Packed) -> Vec<Packed> {
    if findings.is_empty() {
        Vec::new()
    } else {
        vec![findings.clone()]
    }
}

impl Diagnostics {
    pub(crate) fn packed(mut self, preview: PreviewMode) -> Self {
        if self.inner.iter().any(findings::is_plain) {
            let (plain, inner): (Vec<_>, Vec<_>) =
                self.inner.into_iter().partition(findings::is_plain);
            self.inner = inner;
            self.recalled
                .push(findings::pack(&plain, &self.notebook_indexes, preview));
        }
        self
    }
}

impl Add for Diagnostics {
    type Output = Diagnostics;

    fn add(mut self, other: Self) -> Self::Output {
        self += other;
        self
    }
}

impl AddAssign for Diagnostics {
    fn add_assign(&mut self, other: Self) {
        self.inner.extend(other.inner);
        self.recalled.extend(other.recalled);
        self.fixed += other.fixed;
        self.notebook_indexes.extend(other.notebook_indexes);
    }
}

/// A collection of fixes indexed by file path.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct FixMap(FxHashMap<String, FixTable>);

impl FixMap {
    /// Returns `true` if there are no fixes in the map.
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Returns an iterator over the fixes in the map, along with the file path.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&String, &FixTable)> {
        self.0.iter()
    }

    /// Returns an iterator over the fixes in the map.
    pub(crate) fn values(&self) -> impl Iterator<Item = &FixTable> {
        self.0.values()
    }
}

pub(crate) const ENGINE: &str = "ruff";
const FIXES: &str = "ruff fixes";

fn keep_fixes(path: &Path, fixed: &FixTable) {
    let mut lines: Vec<String> = fixed
        .iter()
        .map(|(id, code, count)| {
            format!(
                "{} {} {count}",
                id.as_str(),
                code.map_or("-", |code| code.as_str())
            )
        })
        .collect();
    lines.extend(rasp_crash::kept(FIXES, path).map(str::to_owned));
    rasp_crash::keep(FIXES, path, lines.join("\n"));
}

fn earlier_fixes(path: &Path) -> FixTable {
    let mut fixed = FixTable::default();
    for line in rasp_crash::kept(FIXES, path)
        .into_iter()
        .flat_map(str::lines)
    {
        let mut parts = line.split(' ');
        if let (Some(name), Some(code), Some(Ok(count))) = (
            parts.next(),
            parts.next(),
            parts.next().map(str::parse::<usize>),
        ) {
            let code = (code != "-").then(|| SecondaryCode::new(code.to_owned()));
            *fixed
                .entry(DiagnosticId::Lint(LintName::of(name)))
                .or_default(code.as_ref()) += count;
        }
    }
    fixed
}

impl Diagnostics {
    pub(crate) fn with_earlier_fixes(self, path: &Path) -> Self {
        let earlier = earlier_fixes(path);
        if earlier.is_empty() {
            return self;
        }
        self + Self {
            fixed: FixMap::from_iter([(fs::relativize_path(path), earlier)]),
            ..Self::default()
        }
    }
}

impl FromIterator<(String, FixTable)> for FixMap {
    fn from_iter<T: IntoIterator<Item = (String, FixTable)>>(iter: T) -> Self {
        Self(
            iter.into_iter()
                .filter(|(_, fixes)| !fixes.is_empty())
                .collect(),
        )
    }
}

impl AddAssign for FixMap {
    fn add_assign(&mut self, rhs: Self) {
        #[expect(
            clippy::iter_over_hash_type,
            reason = "fix counts are merged independently for each filename"
        )]
        for (filename, fixed) in rhs.0 {
            if fixed.is_empty() {
                continue;
            }
            let fixed_in_file = self.0.entry(filename).or_default();
            for (id, code, count) in fixed.iter() {
                if count > 0 {
                    *fixed_in_file.entry(id).or_default(code) += count;
                }
            }
        }
    }
}

pub(crate) fn source_at(
    path: &Path,
    source_type: SourceType,
) -> Result<Option<SourceKind>, SourceError> {
    let read = || match SourceKind::from_path(path, source_type) {
        Err(SourceError::Io(error)) => Err(error),
        read => Ok(read),
    };
    rasp_write::once_let_go(path, read)?
}

fn read_source(path: &Path, source_type: SourceType) -> Result<Option<SourceKind>, SourceError> {
    if !rasp_write::is_held(path) {
        return source_at(path, source_type);
    }
    SourceKind::from_source_code(rasp_write::read_to_string(path)?, source_type)
}

pub type RefuseSource = fn(&str) -> Option<String>;

static REFUSE_SOURCE: OnceLock<RefuseSource> = OnceLock::new();
static TOO_DEEP: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

pub fn refuse_sources_with(refuse: RefuseSource) {
    _ = REFUSE_SOURCE.set(refuse);
}

pub(crate) fn too_deep(path: Option<&Path>, source: &SourceKind) -> Option<Diagnostics> {
    let reason = REFUSE_SOURCE.get()?(source.source_code())?;
    let name = path.map_or_else(|| "-".into(), Path::to_string_lossy);
    TOO_DEEP
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(format!("{name}: {reason}"));
    let file = SourceFileBuilder::new(name, "").finish();
    Some(Diagnostics::new(
        vec![Diagnostic::invalid_syntax(
            file,
            reason,
            TextRange::default(),
        )],
        FxHashMap::default(),
    ))
}

pub(crate) fn report_too_deep() -> bool {
    let files = std::mem::take(&mut *TOO_DEEP.lock().unwrap_or_else(PoisonError::into_inner));
    for message in &files {
        error!("{message}");
    }
    !files.is_empty()
}

fn with_rules<'a>(
    chosen: Option<&Chosen>,
    settings: &'a LinterSettings,
    repairs: impl Fn() -> Arc<Repairs>,
) -> Cow<'a, LinterSettings> {
    chosen.map_or(Cow::Borrowed(settings), |chosen| {
        Cow::Owned(chosen.applied(settings, repairs))
    })
}

/// Lint the source code at the given `Path`.
#[expect(clippy::too_many_arguments)]
pub(crate) fn lint_path(
    path: &Path,
    package: Option<PackageRoot<'_>>,
    package_roots: &FxHashMap<&Path, Option<PackageRoot<'_>>>,
    project: &Project,
    overrides: &ConfigArguments,
    cache: Option<&Cache>,
    noqa: flags::Noqa,
    fix_mode: flags::FixMode,
    unsafe_fixes: UnsafeFixes,
    unwritten: &Unwritten,
    recalls: bool,
) -> Result<Diagnostics> {
    let chosen = crate::chosen::of(path);
    let of_project = || Repairs::of_project(project, overrides);
    let settings = &with_rules(chosen.as_deref(), &project.settings.linter, of_project);
    let source_type = settings.extension.get_source_type(path);
    let script_mode = ScriptCacheMode::new(project.settings.preview, source_type, overrides);
    // Check the cache.
    let mut caching = match cache {
        Some(cache) if noqa.is_enabled() && !rasp_write::is_holding() => {
            let relative_path = cache
                .relative_path(path)
                .expect("wrong package cache for file");

            let keyed = FileCacheKey::from_path(path, script_mode, &project.settings, cache);
            let cache_key = match keyed {
                Ok(cache_key) => match &chosen {
                    Some(chosen) => {
                        cache_key.with_rules(chosen.key(&project.settings.linter, of_project))
                    }
                    None => cache_key,
                },
                Err(err) => {
                    let err = SourceError::Io(err);
                    return Ok(Diagnostics::from_source_error(&err, Some(path), settings));
                }
            };
            let recalled = cache
                .get(relative_path, &cache_key)
                .and_then(FileCache::linted)
                .filter(|recalled| {
                    recalled.findings.is_empty() || (recalls && fix_mode.is_generate())
                })
                .filter(|recalled| {
                    cache
                        .surroundings(&project.settings)
                        .still_holds(path, package, recalled)
                });
            if let Some(recalled) = recalled {
                return Ok(Diagnostics {
                    recalled: pack_of(&recalled.findings),
                    ..Diagnostics::default()
                });
            }

            // Stash the file metadata for later so when we update the cache it reflects the prerun
            // information
            Some((cache, relative_path, cache_key))
        }
        _ => None,
    };

    debug!("Checking: {}", path.display());

    let source_type = match source_type {
        SourceType::Toml(source_type @ (TomlSourceType::Pyproject | TomlSourceType::Ruff)) => {
            let (diagnostics, fixed) = if settings
                .rules
                .iter_enabled()
                .any(|rule_code| rule_code.lint_source().is_toml())
            {
                let contents = match rasp_write::read_to_string(path).map_err(SourceError::from) {
                    Ok(contents) => contents,
                    Err(err) => {
                        return Ok(Diagnostics::from_source_error(&err, Some(path), settings));
                    }
                };
                let mut refused = None;
                let (mut diagnostics, fixed) = if let Some(TomlFixerResult {
                    diagnostics,
                    transformed,
                    fixed,
                }) = fixes(fix_mode)
                    .then(|| lint_fix_toml(path, &contents, settings, source_type, unsafe_fixes))
                    .filter(|result| {
                        if !result.fixed.is_empty() {
                            refused = why_kept(path, &contents, &result.transformed);
                        }
                        refused.is_none()
                    }) {
                    if !fixed.is_empty() {
                        match fix_mode {
                            flags::FixMode::Apply => {
                                crate::undone::save_and(
                                    path,
                                    &contents,
                                    transformed.as_bytes(),
                                    unwritten,
                                    || keep_fixes(path, &fixed),
                                )?;
                            }
                            flags::FixMode::Diff => {
                                let diff = SourceKindDiff::from_text(
                                    &contents,
                                    transformed.as_ref(),
                                    Some(path),
                                );
                                crate::diffs::keep(path, diff.to_string());
                            }
                            flags::FixMode::Generate => {}
                        }
                    }

                    (diagnostics, fixed)
                } else {
                    (
                        lint_toml(path, &contents, settings, source_type),
                        FixTable::default(),
                    )
                };
                if fixed.is_empty() {
                    _ = say_why_not_fixed(path, &contents, refused, &mut diagnostics);
                }
                (diagnostics, fixed)
            } else {
                (vec![], FixTable::default())
            };
            return Ok(Diagnostics {
                fixed: FixMap::from_iter([(fs::relativize_path(path), fixed)]),
                ..Diagnostics::new(diagnostics, FxHashMap::default())
            });
        }
        SourceType::Toml(_) | SourceType::Markdown => return Ok(Diagnostics::default()),
        SourceType::Python(source_type) => source_type,
    };

    let notebook = crate::unchanged::notebook(path, SourceType::Python(source_type));
    // Extract the sources from the file.
    let source_kind = match read_source(path, SourceType::Python(source_type)) {
        Ok(Some(source_kind)) => match source_kind {
            SourceKind::Markdown(_) => return Ok(Diagnostics::default()), // skip linting markdown
            _ => source_kind,
        },
        Ok(None) => return Ok(Diagnostics::default()),
        Err(err) => {
            return Ok(Diagnostics::from_source_error(&err, Some(path), settings));
        }
    };
    if let Some(too_deep) = too_deep(Some(path), &source_kind) {
        return Ok(too_deep);
    }

    let watched = Watched::new(overrides);
    let script = match script(
        project,
        &watched,
        overrides.script_configuration(),
        Some(path),
        SourceType::Python(source_type),
        source_kind.source_code(),
    ) {
        Ok(script) => script,
        Err(error) => {
            if let Some((cache, ..)) = &caching {
                cache.surroundings(&project.settings).lose_sight();
            }
            return Ok(Diagnostics::new(
                vec![error.diagnostic],
                FxHashMap::default(),
            ));
        }
    };
    caching = caching.filter(|(cache, ..)| {
        let allowed = script_mode.allows(script.as_ref());
        if !allowed {
            cache.surroundings(&project.settings).lose_sight();
        }
        allowed
    });
    let outer_package = package;
    let package = script.as_ref().map_or(package, |script| {
        script.package_root(path, &project.settings.linter, package, package_roots)
    });
    let of_script = script.as_ref().map(|script| {
        let settings = &script.settings(&project.settings).linter;
        with_rules(chosen.as_deref(), settings, || watched.repairs(project))
    });
    let settings = of_script.as_ref().unwrap_or(settings);

    let parse = |source_kind: &SourceKind| {
        let target_version = settings.resolve_target_version(path).parser_version();
        parse_unchecked_source(source_kind, source_type, target_version)
    };
    let mut place = None;
    let warnings = crate::logging::warnings();
    // Lint the file.
    let mut refused = None;
    let (result, transformed, fixed) = if let Some(FixerResult {
        result,
        transformed,
        fixed,
    }) = fixes(fix_mode)
        .then(|| {
            lint_fix(
                path,
                package,
                noqa,
                unsafe_fixes,
                settings,
                &source_kind,
                source_type,
            )
            .ok()
        })
        .flatten()
        .filter(|result| {
            if !result.fixed.is_empty() {
                let after = result.transformed.source_code();
                refused = why_kept(path, source_kind.source_code(), after);
            }
            refused.is_none()
        }) {
        if !fixed.is_empty() {
            match fix_mode {
                flags::FixMode::Apply => {
                    let mut contents = Vec::new();
                    transformed.write(&mut contents)?;
                    let read = crate::unchanged::text(&source_kind, notebook.as_deref());
                    if source_kind.as_ipy_notebook().is_some() {
                        contents = crate::notebook::in_order(read, contents);
                    }
                    crate::undone::save_and(path, read, contents, unwritten, || {
                        keep_fixes(path, &fixed);
                    })?;
                }
                flags::FixMode::Diff => {
                    let diff = source_kind.diff(&transformed, Some(path)).unwrap();
                    crate::diffs::keep(path, diff.to_string());
                }
                flags::FixMode::Generate => {}
            }
        }
        let transformed = if let Cow::Owned(transformed) = transformed {
            transformed
        } else {
            source_kind
        };
        (result, transformed, fixed)
    } else {
        // Without a fix, and when a fix fails, lint the original source code.
        let parsed = parse(&source_kind);
        place = caching.as_ref().map(|(cache, ..)| {
            cache
                .surroundings(&project.settings)
                .place(outer_package, recall::imported(path, package, &parsed))
        });
        rasp_write::pause_at("linting");
        let result = lint_only(
            path,
            package,
            settings,
            noqa,
            &source_kind,
            source_type,
            ParseSource::Precomputed(parsed),
        );
        (result, source_kind, FixTable::default())
    };

    if result.has_invalid_syntax() {
        note_unparsed(&path.to_string_lossy());
    }
    let mut diagnostics = result.diagnostics;
    crate::careful::mark(path, &transformed, settings, &mut diagnostics);
    let mut kept = None;
    if fixed.is_empty() {
        kept = say_why_not_fixed(path, transformed.source_code(), refused, &mut diagnostics);
    }

    let notebook_indexes = if let SourceKind::IpyNotebook(notebook) = &transformed {
        FxHashMap::from_iter([(path.to_string_lossy().to_string(), notebook.index().clone())])
    } else {
        FxHashMap::default()
    };
    let mut diagnostics = Diagnostics {
        notebook_indexes,
        ..Diagnostics::new(diagnostics, FxHashMap::default())
    };

    if let Some((cache, relative_path, key)) = caching {
        // `FixMode::Apply` and `FixMode::Diff` rely on side-effects (writing to disk,
        // and writing the diff to stdout, respectively). If a file has diagnostics
        // with fixes, we need to avoid reading from and writing to the cache in these
        // modes.
        let use_fixes = match fix_mode {
            flags::FixMode::Generate => true,
            flags::FixMode::Apply | flags::FixMode::Diff => fixed.is_empty(),
        };

        let whole = use_fixes && (fix_mode.is_generate() || diagnostics.inner.is_empty());
        let recalled = if whole && warnings == crate::logging::warnings() {
            let surroundings = cache.surroundings(&project.settings);
            let place = place.unwrap_or_else(|| {
                let modules = recall::imported(path, package, &parse(&transformed));
                surroundings.place(outer_package, modules)
            });
            surroundings.remember(path, outer_package, place, &diagnostics, kept)
        } else {
            None
        };
        if recalls && let Some(recalled) = &recalled {
            diagnostics.inner = Vec::new();
            diagnostics.recalled = pack_of(&recalled.findings);
        }
        cache.set_linted(relative_path.to_owned(), &key, recalled);
    }

    Ok(Diagnostics {
        fixed: FixMap::from_iter([(fs::relativize_path(path), fixed)]),
        ..diagnostics
    })
}

fn fixes(mode: flags::FixMode) -> bool {
    matches!(mode, flags::FixMode::Apply | flags::FixMode::Diff)
}

fn why_kept(path: &Path, before: &str, after: &str) -> Option<&'static str> {
    rasp_write::why_kept(&rasp_write::Attempt {
        path,
        before,
        after: Some(after),
        change: rasp_write::Change::Content,
        is_real: true,
    })
}

static HAS_REFUSED: AtomicBool = AtomicBool::new(false);
static HAS_UNREAD: AtomicBool = AtomicBool::new(false);

static UNPARSED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

fn note_unparsed(name: &str) {
    if let Ok(mut unparsed) = UNPARSED.lock() {
        unparsed.insert(name.to_owned());
    }
}

pub(crate) fn is_unparsed(name: &str) -> bool {
    UNPARSED
        .lock()
        .is_ok_and(|unparsed| unparsed.contains(name))
}

pub(crate) fn mark_unread() {
    HAS_UNREAD.store(true, Ordering::Relaxed);
}

static UNREAD: Mutex<BTreeMap<PathBuf, String>> = Mutex::new(BTreeMap::new());

pub(crate) fn note_unread(path: &Path, reason: &dyn std::fmt::Display) {
    if leads_to_no_file(path) {
        return;
    }
    mark_unread();
    if let Ok(mut unread) = UNREAD.lock() {
        unread
            .entry(path.to_path_buf())
            .or_insert_with(|| reason.to_string());
    }
}

fn leads_to_no_file(path: &Path) -> bool {
    use std::io::ErrorKind::{NotADirectory, NotFound};
    match std::fs::metadata(path) {
        Ok(target) => target.is_dir(),
        Err(error) => matches!(error.kind(), NotFound | NotADirectory),
    }
}

pub fn unread() -> Vec<(PathBuf, String)> {
    let mut unread = UNREAD
        .lock()
        .map(|unread| unread.clone())
        .unwrap_or_default();
    if let Ok(unparsed) = UNPARSED.lock() {
        for name in unparsed.iter() {
            unread
                .entry(PathBuf::from(name))
                .or_insert_with(|| "it does not parse".to_owned());
        }
    }
    unread.into_iter().collect()
}

pub fn has_unread() -> bool {
    HAS_UNREAD.load(Ordering::Relaxed)
}

pub(crate) fn mark_refused() {
    HAS_REFUSED.store(true, Ordering::Relaxed);
}

pub(crate) fn has_refused() -> bool {
    HAS_REFUSED.load(Ordering::Relaxed)
}

fn say_why_not_fixed(
    path: &Path,
    text: &str,
    refused: Option<&'static str>,
    diagnostics: &mut [Diagnostic],
) -> Option<&'static str> {
    if refused.is_some() {
        mark_refused();
    }
    let mut fixable = diagnostics
        .iter_mut()
        .filter(|diagnostic| diagnostic.fix().is_some())
        .peekable();
    _ = fixable.peek()?;
    let reason = refused.or_else(|| rasp_write::why_unfixable(path, text))?;
    for diagnostic in fixable {
        let message = format!("{} ({reason})", diagnostic.headline_message());
        diagnostic.set_headline_message(message);
        diagnostic.remove_fix();
    }
    Some(reason)
}

/// Generate `Diagnostic`s from source code content derived from stdin.
pub(crate) fn lint_stdin(
    path: Option<&Path>,
    source_type: SourceType,
    contents: String,
    settings: &LinterSettings,
    repairs: impl Fn() -> Arc<Repairs>,
    noqa: flags::Noqa,
    fix_mode: flags::FixMode,
    unsafe_fixes: UnsafeFixes,
) -> Result<Diagnostics> {
    let _working = rasp_crash::reading(ENGINE, path.unwrap_or_else(|| Path::new("-")));
    let chosen = path.and_then(crate::chosen::of);
    let settings = &*with_rules(chosen.as_deref(), settings, repairs);
    let py_source_type = match source_type {
        SourceType::Toml(source_type) => match source_type {
            TomlSourceType::Pyproject | TomlSourceType::Ruff => {
                if !settings
                    .rules
                    .iter_enabled()
                    .any(|rule_code| rule_code.lint_source().is_toml())
                {
                    return Ok(Diagnostics::default());
                }

                let path = path.context("Expected a filename for TOML input")?;

                let mut refused = None;
                let (mut diagnostics, fixed) = if let Some(TomlFixerResult {
                    diagnostics,
                    transformed,
                    fixed,
                }) = fixes(fix_mode)
                    .then(|| lint_fix_toml(path, &contents, settings, source_type, unsafe_fixes))
                    .filter(|result| {
                        if !result.fixed.is_empty() {
                            refused = why_kept(path, &contents, &result.transformed);
                        }
                        refused.is_none()
                    }) {
                    match fix_mode {
                        flags::FixMode::Apply => {
                            write!(&mut rasp_write::stdout().lock(), "{transformed}")?;
                        }
                        flags::FixMode::Diff => {
                            if !fixed.is_empty() {
                                write!(
                                    &mut rasp_write::stdout().lock(),
                                    "{}",
                                    SourceKindDiff::from_text(
                                        &contents,
                                        transformed.as_ref(),
                                        Some(path),
                                    )
                                )?;
                            }
                        }
                        flags::FixMode::Generate => {}
                    }

                    (diagnostics, fixed)
                } else {
                    if fix_mode.is_apply() {
                        write!(&mut rasp_write::stdout().lock(), "{contents}")?;
                    }
                    (
                        lint_toml(path, &contents, settings, source_type),
                        FixTable::default(),
                    )
                };
                if fixed.is_empty() {
                    _ = say_why_not_fixed(path, &contents, refused, &mut diagnostics);
                }

                return Ok(Diagnostics {
                    fixed: FixMap::from_iter([(fs::relativize_path(path), fixed)]),
                    ..Diagnostics::new(diagnostics, FxHashMap::default())
                });
            }

            _ => return Ok(Diagnostics::default()),
        },
        SourceType::Markdown => return Ok(Diagnostics::default()),
        SourceType::Python(py_source_type) => py_source_type,
    };

    let original = contents.clone();
    // Extract the sources from the file.
    let source_kind = match SourceKind::from_source_code(contents, source_type) {
        Ok(Some(source_kind)) => source_kind,
        Ok(None) => return Ok(Diagnostics::default()),
        Err(err) => {
            return Ok(Diagnostics::from_source_error(&err, path, settings));
        }
    };
    if let Some(too_deep) = too_deep(path, &source_kind) {
        if fix_mode.is_apply() {
            source_kind.write(&mut rasp_write::stdout().lock())?;
        }
        return Ok(too_deep);
    }

    // Lint the inputs.
    let package = path.and_then(Path::parent).and_then(|parent| {
        detect_package_root(parent, &settings.namespace_packages).map(PackageRoot::root)
    });
    let mut refused = None;
    let (result, transformed, fixed) =
        if matches!(fix_mode, flags::FixMode::Apply | flags::FixMode::Diff) {
            if let Ok(FixerResult {
                result,
                transformed,
                fixed,
            }) = lint_fix(
                path.unwrap_or_else(|| Path::new("-")),
                package,
                noqa,
                unsafe_fixes,
                settings,
                &source_kind,
                py_source_type,
            )
            .inspect(|result| {
                if !result.fixed.is_empty() {
                    let after = result.transformed.source_code();
                    refused =
                        path.and_then(|path| why_kept(path, source_kind.source_code(), after));
                }
            }) && refused.is_none()
            {
                match fix_mode {
                    flags::FixMode::Apply => {
                        // Write the contents to stdout, regardless of whether any errors were fixed.
                        transformed.write(&mut rasp_write::stdout().lock())?;
                    }
                    flags::FixMode::Diff => {
                        // But only write a diff if it's non-empty.
                        if !fixed.is_empty() {
                            write!(
                                &mut rasp_write::stdout().lock(),
                                "{}",
                                source_kind.diff(&transformed, path).unwrap()
                            )?;
                        }
                    }
                    flags::FixMode::Generate => {}
                }
                let transformed = if let Cow::Owned(transformed) = transformed {
                    transformed
                } else {
                    source_kind
                };
                (result, transformed, fixed)
            } else {
                // If we fail to fix, lint the original source code.
                let result = lint_only(
                    path.unwrap_or_else(|| Path::new("-")),
                    package,
                    settings,
                    noqa,
                    &source_kind,
                    py_source_type,
                    ParseSource::None,
                );

                // Write the contents to stdout anyway.
                if fix_mode.is_apply() {
                    if refused.is_some() {
                        rasp_write::stdout().lock().write_all(original.as_bytes())?;
                    } else {
                        source_kind.write(&mut rasp_write::stdout().lock())?;
                    }
                }

                let transformed = source_kind;
                let fixed = FixTable::default();
                (result, transformed, fixed)
            }
        } else {
            let result = lint_only(
                path.unwrap_or_else(|| Path::new("-")),
                package,
                settings,
                noqa,
                &source_kind,
                py_source_type,
                ParseSource::None,
            );
            let transformed = source_kind;
            let fixed = FixTable::default();
            (result, transformed, fixed)
        };

    if result.has_invalid_syntax() {
        note_unparsed(&path.map_or_else(|| "-".into(), Path::to_string_lossy));
    }
    let mut diagnostics = result.diagnostics;
    let named = path.unwrap_or_else(|| Path::new("-"));
    crate::careful::mark(named, &transformed, settings, &mut diagnostics);
    if let Some(path) = path.filter(|_| fixed.is_empty()) {
        _ = say_why_not_fixed(path, transformed.source_code(), refused, &mut diagnostics);
    }

    let notebook_indexes = if let SourceKind::IpyNotebook(notebook) = transformed {
        FxHashMap::from_iter([(
            path.map_or_else(|| "-".into(), |path| path.to_string_lossy().to_string()),
            notebook.into_index(),
        )])
    } else {
        FxHashMap::default()
    };

    Ok(Diagnostics {
        fixed: FixMap::from_iter([(
            fs::relativize_path(path.unwrap_or_else(|| Path::new("-"))),
            fixed,
        )]),
        ..Diagnostics::new(diagnostics, notebook_indexes)
    })
}
