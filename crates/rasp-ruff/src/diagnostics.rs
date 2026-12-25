#![cfg_attr(target_family = "wasm", allow(dead_code))]

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::io;
use std::io::Write;
use std::ops::{Add, AddAssign};
use std::path::Path;
use std::sync::{Mutex, OnceLock, PoisonError};

use anyhow::{Context, Result};
use colored::Colorize;
use log::{debug, error, warn};
use ruff_db::diagnostic::{Diagnostic, DiagnosticId, LintName, SecondaryCode};
use ruff_linter::codes::Rule;
use ruff_linter::linter::{
    FixTable, FixerResult, LinterResult, ParseSource, lint_fix, lint_only, parse_unchecked_source,
};
use ruff_linter::package::PackageRoot;
use ruff_linter::packaging::detect_package_root;
use ruff_linter::settings::types::UnsafeFixes;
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
use crate::findings::Finding;
use crate::reach::Reach;
use crate::recall;

/// A collection of [`Diagnostic`]s and additional information needed to render them.
///
/// Note that `notebook_indexes` may be empty if there are no diagnostics because the
/// `NotebookIndex` isn't cached in this case. This isn't a problem for any current uses as of
/// 2025-08-12, which are all related to diagnostic rendering, but could be surprising if used
/// differently in the future.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Diagnostics {
    pub(crate) inner: Vec<Diagnostic>,
    pub(crate) recalled: Vec<Finding>,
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
                let dummy = SourceFileBuilder::new(name, "").finish();
                Self::new(
                    vec![Diagnostic::invalid_syntax(dummy, err, TextRange::default())],
                    FxHashMap::default(),
                )
            }
        }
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

fn show_diff(path: &Path, diff: &SourceKindDiff<'_>) -> io::Result<()> {
    const SHOWN: &str = "ruff diff";
    if rasp_crash::kept(SHOWN, path).is_some() {
        return Ok(());
    }
    let diff = diff.to_string();
    let mut out = io::stdout().lock();
    out.write_all(diff.as_bytes())?;
    out.flush()?;
    rasp_crash::keep(SHOWN, path, String::new());
    Ok(())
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

pub type RefuseSource = fn(&str) -> Option<String>;

static REFUSE_SOURCE: OnceLock<RefuseSource> = OnceLock::new();
static REFUSED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

pub fn refuse_sources_with(refuse: RefuseSource) {
    _ = REFUSE_SOURCE.set(refuse);
}

pub(crate) fn refused(path: Option<&Path>, source: &SourceKind) -> Option<Diagnostics> {
    let reason = REFUSE_SOURCE.get()?(source.source_code())?;
    let name = path.map_or_else(|| "-".into(), Path::to_string_lossy);
    REFUSED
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

pub(crate) fn report_refused() -> bool {
    let refused = std::mem::take(&mut *REFUSED.lock().unwrap_or_else(PoisonError::into_inner));
    for message in &refused {
        error!("{message}");
    }
    !refused.is_empty()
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
    recalls: bool,
) -> Result<Diagnostics> {
    let settings = &project.settings.linter;
    let source_type = settings.extension.get_source_type(path);
    let script_mode = ScriptCacheMode::new(project.settings.preview, source_type, overrides);
    // Check the cache.
    let mut caching = match cache {
        Some(cache) if noqa.is_enabled() => {
            let relative_path = cache
                .relative_path(path)
                .expect("wrong package cache for file");

            let keyed = FileCacheKey::from_path(path, script_mode, &project.settings, cache);
            let cache_key = match keyed {
                Ok(cache_key) => cache_key,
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
                        .still_holds(package, recalled)
                });
            if let Some(recalled) = recalled {
                return Ok(Diagnostics {
                    recalled: recalled.findings.clone(),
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
                let contents = match std::fs::read_to_string(path).map_err(SourceError::from) {
                    Ok(contents) => contents,
                    Err(err) => {
                        return Ok(Diagnostics::from_source_error(&err, Some(path), settings));
                    }
                };
                if matches!(fix_mode, flags::FixMode::Apply | flags::FixMode::Diff) {
                    let TomlFixerResult {
                        diagnostics,
                        transformed,
                        fixed,
                    } = lint_fix_toml(path, &contents, settings, source_type, unsafe_fixes);

                    if !fixed.is_empty() {
                        match fix_mode {
                            flags::FixMode::Apply => {
                                crate::undone::save_and(
                                    path,
                                    &contents,
                                    transformed.as_bytes(),
                                    || keep_fixes(path, &fixed),
                                )?;
                            }
                            flags::FixMode::Diff => {
                                show_diff(
                                    path,
                                    &SourceKindDiff::from_text(
                                        &contents,
                                        transformed.as_ref(),
                                        Some(path),
                                    ),
                                )?;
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
                }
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
    let source_kind = match SourceKind::from_path(path, SourceType::Python(source_type)) {
        Ok(Some(source_kind)) => match source_kind {
            SourceKind::Markdown(_) => return Ok(Diagnostics::default()), // skip linting markdown
            _ => source_kind,
        },
        Ok(None) => return Ok(Diagnostics::default()),
        Err(err) => {
            return Ok(Diagnostics::from_source_error(&err, Some(path), settings));
        }
    };
    if let Some(refused) = refused(Some(path), &source_kind) {
        return Ok(refused);
    }

    let script = match script(
        project,
        overrides,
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
    let settings = script.as_ref().map_or(settings, |script| {
        &script.settings(&project.settings).linter
    });

    let parse = |source_kind: &SourceKind| {
        let target_version = settings.resolve_target_version(path).parser_version();
        parse_unchecked_source(source_kind, source_type, target_version)
    };
    let mut place = None;
    let warnings = crate::logging::warnings();
    // Lint the file.
    let (result, transformed, fixed) =
        if matches!(fix_mode, flags::FixMode::Apply | flags::FixMode::Diff) {
            if let Ok(FixerResult {
                result,
                transformed,
                fixed,
            }) = lint_fix(
                path,
                package,
                noqa,
                unsafe_fixes,
                settings,
                &source_kind,
                source_type,
            ) {
                if !fixed.is_empty() {
                    match fix_mode {
                        flags::FixMode::Apply => {
                            let mut contents = Vec::new();
                            transformed.write(&mut contents)?;
                            let read = crate::unchanged::text(&source_kind, notebook.as_deref());
                            if source_kind.as_ipy_notebook().is_some() {
                                contents = crate::notebook::in_order(read, contents);
                            }
                            crate::undone::save_and(path, read, contents, || {
                                keep_fixes(path, &fixed);
                            })?;
                        }
                        flags::FixMode::Diff => {
                            show_diff(path, &source_kind.diff(&transformed, Some(path)).unwrap())?;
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
                // If we fail to fix, lint the original source code.
                let result = lint_only(
                    path,
                    package,
                    settings,
                    noqa,
                    &source_kind,
                    source_type,
                    ParseSource::None,
                );
                let transformed = source_kind;
                let fixed = FixTable::default();
                (result, transformed, fixed)
            }
        } else {
            let parsed = parse(&source_kind);
            place = caching.as_ref().map(|(cache, ..)| {
                cache
                    .surroundings(&project.settings)
                    .place(outer_package, recall::imported(path, package, &parsed))
            });
            let result = lint_only(
                path,
                package,
                settings,
                noqa,
                &source_kind,
                source_type,
                ParseSource::Precomputed(parsed),
            );
            let transformed = source_kind;
            let fixed = FixTable::default();
            (result, transformed, fixed)
        };

    let diagnostics = result.diagnostics;

    let notebook_indexes = if let SourceKind::IpyNotebook(notebook) = &transformed {
        FxHashMap::from_iter([(path.to_string_lossy().to_string(), notebook.index().clone())])
    } else {
        FxHashMap::default()
    };
    let diagnostics = Diagnostics {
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
            surroundings.remember(path, outer_package, place, &diagnostics)
        } else {
            None
        };
        cache.set_linted(relative_path.to_owned(), &key, recalled);
    }

    Ok(Diagnostics {
        fixed: FixMap::from_iter([(fs::relativize_path(path), fixed)]),
        ..diagnostics
    })
}

/// Generate `Diagnostic`s from source code content derived from stdin.
pub(crate) fn lint_stdin(
    path: Option<&Path>,
    source_type: SourceType,
    contents: String,
    settings: &LinterSettings,
    noqa: flags::Noqa,
    fix_mode: flags::FixMode,
    unsafe_fixes: UnsafeFixes,
) -> Result<Diagnostics> {
    let _working = rasp_crash::reading(ENGINE, path.unwrap_or_else(|| Path::new("-")));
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

                let (diagnostics, fixed) =
                    if matches!(fix_mode, flags::FixMode::Apply | flags::FixMode::Diff) {
                        let TomlFixerResult {
                            diagnostics,
                            transformed,
                            fixed,
                        } = lint_fix_toml(path, &contents, settings, source_type, unsafe_fixes);

                        match fix_mode {
                            flags::FixMode::Apply => {
                                write!(&mut io::stdout().lock(), "{transformed}")?;
                            }
                            flags::FixMode::Diff => {
                                if !fixed.is_empty() {
                                    write!(
                                        &mut io::stdout().lock(),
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
                        (
                            lint_toml(path, &contents, settings, source_type),
                            FixTable::default(),
                        )
                    };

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

    // Extract the sources from the file.
    let source_kind = match SourceKind::from_source_code(contents, source_type) {
        Ok(Some(source_kind)) => source_kind,
        Ok(None) => return Ok(Diagnostics::default()),
        Err(err) => {
            return Ok(Diagnostics::from_source_error(&err, path, settings));
        }
    };
    if let Some(refused) = refused(path, &source_kind) {
        if fix_mode.is_apply() {
            source_kind.write(&mut io::stdout().lock())?;
        }
        return Ok(refused);
    }

    // Lint the inputs.
    let package = path.and_then(Path::parent).and_then(|parent| {
        detect_package_root(parent, &settings.namespace_packages).map(PackageRoot::root)
    });
    let (LinterResult { diagnostics, .. }, transformed, fixed) =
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
            ) {
                match fix_mode {
                    flags::FixMode::Apply => {
                        // Write the contents to stdout, regardless of whether any errors were fixed.
                        transformed.write(&mut io::stdout().lock())?;
                    }
                    flags::FixMode::Diff => {
                        // But only write a diff if it's non-empty.
                        if !fixed.is_empty() {
                            write!(
                                &mut io::stdout().lock(),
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
                    source_kind.write(&mut io::stdout().lock())?;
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
