use std::ffi::OsString;
use std::fmt::Write;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Instant;

use anyhow::Result;
use colored::Colorize;
use log::{debug, warn};
use rasp_grep::ignore::Error;
use ruff_linter::message::{RenderContext, create_panic_diagnostic};
use ruff_python_ast::{SourceType, TomlSourceType};
use rustc_hash::{FxHashMap, FxHashSet};

use ruff_db::panic::catch_unwind;
use ruff_linter::package::PackageRoot;
use ruff_linter::settings::flags;
use ruff_linter::settings::types::UnsafeFixes;
use ruff_linter::{IOError, Violation, warn_user_once};
use ruff_source_file::SourceFileBuilder;
use ruff_text_size::TextRange;
use ruff_workspace::resolver::{Project, ResolvedFile, RootProject};

use crate::args::ConfigArguments;
use crate::cache::{Cache, PackageCacheMap, PackageCaches};
use crate::diagnostics::Diagnostics;
use crate::discover::project_files_in_path;
use crate::linked::{Linked, Unwritten, is_excluded};
use crate::reach::Reach;
use crate::recall::check_key;
use crate::removed::was_removed;
use crate::spread;

static LINTED: AtomicUsize = AtomicUsize::new(0);
static FOLDERS_READ: LazyLock<Mutex<FxHashSet<OsString>>> = LazyLock::new(Mutex::default);
static NAMED_READ: LazyLock<Mutex<FxHashSet<PathBuf>>> = LazyLock::new(Mutex::default);

fn remember(path: &Path, named: bool) {
    if named {
        let path = path.to_path_buf();
        NAMED_READ
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(path);
        return;
    }
    let mut read = FOLDERS_READ.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(folder) = path.parent()
        && !read.contains(folder.as_os_str())
    {
        read.insert(folder.as_os_str().to_owned());
    }
}

pub fn folders_read() -> Vec<PathBuf> {
    let read = FOLDERS_READ.lock().unwrap_or_else(PoisonError::into_inner);
    read.iter().map(PathBuf::from).collect()
}

pub fn named_read() -> Vec<PathBuf> {
    let read = NAMED_READ.lock().unwrap_or_else(PoisonError::into_inner);
    read.iter().cloned().collect()
}

pub fn linted_files() -> usize {
    LINTED.load(Ordering::Relaxed)
}

/// Run the linter over a collection of files.
pub(crate) fn check(
    files: &[PathBuf],
    root_project: &RootProject,
    config_arguments: &ConfigArguments,
    cache: flags::Cache,
    noqa: flags::Noqa,
    fix_mode: flags::FixMode,
    unsafe_fixes: UnsafeFixes,
    recalls: bool,
) -> Result<Diagnostics> {
    // Collect all the Python files to check.
    let start = Instant::now();
    let (mut paths, resolver) = project_files_in_path(files, root_project, config_arguments)?;
    debug!("Identified files to lint in: {:?}", start.elapsed());

    // Filter out paths for file types not supported for linting
    paths.retain(|path| {
        if let Ok(ResolvedFile::Root(path) | ResolvedFile::Nested(path)) = path {
            matches!(
                SourceType::from(path),
                SourceType::Python(_)
                    | SourceType::Toml(TomlSourceType::Pyproject | TomlSourceType::Ruff)
            )
        } else {
            !path.as_ref().is_err_and(was_removed)
        }
    });

    if paths.is_empty() {
        if !crate::linked::is_rehearsing() {
            warn_user_once!("No Python files found under the given path(s)");
        }
        return Ok(Diagnostics::default());
    }
    rasp_write::start_workers(None)?;

    // Discover the package root for each Python file.
    let package_roots = resolver.package_roots(
        &paths
            .iter()
            .flatten()
            .map(ResolvedFile::path)
            .collect::<Vec<_>>(),
    );

    // Load the caches.
    let caches = if cache.is_enabled() {
        Some(PackageCacheMap::init(
            &package_roots,
            &resolver,
            check_key,
            root_project.project.settings.linter.preview,
        ))
    } else {
        None
    };

    let start = Instant::now();
    let failed = |path: Option<PathBuf>, message: String| {
        if path.is_none() {
            crate::diagnostics::mark_unread();
        }
        if let Some(path) = &path {
            crate::diagnostics::note_unread(path, &message);
            let dummy = SourceFileBuilder::new(path.to_string_lossy().as_ref(), "").finish();

            Diagnostics::new(
                vec![IOError { message }.into_diagnostic(TextRange::default(), &dummy)],
                FxHashMap::default(),
            )
        } else {
            warn!("{} {message}", "Encountered error:".bold());
            Diagnostics::default()
        }
    };
    let lint = |resolved_file: &Result<ResolvedFile, Error>, fix_mode, unwritten: &Unwritten| {
        let result = match resolved_file {
            Ok(resolved_file) => {
                let path = resolved_file.path();
                let package = path
                    .parent()
                    .and_then(|parent| package_roots.get(parent))
                    .and_then(|package| *package);

                let project = resolver.resolve_with_path(path);
                let settings = &project.settings;

                if is_excluded(resolved_file, settings, &settings.linter.exclude) {
                    return None;
                }
                if !crate::linked::is_rehearsing()
                    && (resolved_file.is_root()
                        || matches!(SourceType::from(path), SourceType::Python(_)))
                {
                    remember(path, resolved_file.is_root());
                    if !rasp_crash::crashed(path)
                        && rasp_crash::left_out(crate::diagnostics::ENGINE, path).is_none()
                    {
                        LINTED.fetch_add(1, Ordering::Relaxed);
                    }
                }

                let cache_root = package
                    .map(PackageRoot::path)
                    .unwrap_or_else(|| path.parent().unwrap_or(path));
                let cache = caches.get(cache_root);

                lint_path(
                    path,
                    package,
                    &package_roots,
                    project,
                    config_arguments,
                    cache,
                    noqa,
                    fix_mode,
                    unsafe_fixes,
                    unwritten,
                    recalls,
                )
                .map_err(|e| {
                    (Some(path.to_path_buf()), {
                        let mut error = e.to_string();
                        for cause in e.chain() {
                            write!(&mut error, "\n  Cause: {cause}").unwrap();
                        }
                        error
                    })
                })
            }
            Err(e) => Err((
                if let Error::WithPath { path, .. } = e {
                    Some(path.clone())
                } else {
                    None
                },
                e.io_error()
                    .map_or_else(|| e.to_string(), io::Error::to_string),
            )),
        };

        let found = result.unwrap_or_else(|(path, message)| failed(path, message));
        Some(if recalls {
            found.packed(root_project.project.settings.linter.preview)
        } else {
            found
        })
    };
    let linked = Linked::new(&paths, matches!(fix_mode, flags::FixMode::Apply));
    let diagnostics_per_file = spread::over_files(&paths, |resolved_file| {
        let unwritten = resolved_file.as_ref().map_or_else(
            |_| Unwritten::default(),
            |file| linked.unwritten(file.path()),
        );
        let diagnostics = lint(resolved_file, fix_mode, &unwritten)?;
        let held = linked.hold(unwritten, (resolved_file, diagnostics));
        held.map(|(_, diagnostics)| diagnostics)
    });

    let mut checked_files = diagnostics_per_file.len();
    let mut all_diagnostics = diagnostics_per_file
        .into_iter()
        .fold(Diagnostics::default(), |all, more| all + more);

    let checked = paths.iter().flatten().filter(|file| {
        let settings = resolver.resolve(file.path());
        !is_excluded(file, settings, &settings.linter.exclude)
    });
    let linted = linted_files();
    for (fix, (resolved_file, fixed), written) in linked.write(checked) {
        checked_files += 1;
        all_diagnostics += match written {
            Ok(()) => fixed,
            Err(error) => {
                let left = lint(
                    resolved_file,
                    flags::FixMode::Generate,
                    &Unwritten::default(),
                );
                crate::undone::unsaved(&fix.path, &error);
                left.unwrap_or_default() + failed(Some(fix.path), error.to_string())
            }
        };
    }
    LINTED.store(linted, Ordering::Relaxed);

    let context = RenderContext::new(&all_diagnostics.notebook_indexes);
    all_diagnostics.inner.sort_by(|a, b| {
        a.rendering_sort_key(&context)
            .cmp(&b.rendering_sort_key(&context))
    });

    let complete = rasp_crash::crashes().is_empty();
    if recalls && complete && noqa.is_enabled() && fix_mode.is_generate() {
        all_diagnostics.reach = caches.as_ref().and_then(|caches| {
            Some(Reach {
                modules: caches.modules()?,
                links: caches.links(),
                ..Reach::of(&paths, &resolver)
            })
        });
    }

    if matches!(fix_mode, flags::FixMode::Apply) && !crate::linked::is_rehearsing() {
        for (path, fixed) in all_diagnostics.fixed.iter() {
            rasp_write::note_fixed(Path::new(path), fixed.counts().sum());
        }
    }

    // Store the caches.
    caches.persist();

    crate::diffs::print()?;

    let duration = start.elapsed();
    debug!("Checked {checked_files:?} files in: {duration:?}");

    Ok(all_diagnostics)
}

/// Lints one file, or leaves it out when ruff crashed on it before. Wraps
/// [`lint_path`](crate::diagnostics::lint_path) in a [`catch_unwind`](std::panic::catch_unwind)
/// and emits a diagnostic if linting the file panics, where a panic unwinds.
#[expect(clippy::too_many_arguments)]
fn lint_path(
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
    let Some(_working) = rasp_crash::working(crate::diagnostics::ENGINE, path) else {
        return Ok(Diagnostics::default().with_earlier_fixes(path));
    };
    let lint = || {
        rasp_crash::rehearse("inside ruff", path);
        crate::diagnostics::lint_path(
            path,
            package,
            package_roots,
            project,
            overrides,
            cache,
            noqa,
            fix_mode,
            unsafe_fixes,
            unwritten,
            recalls,
        )
    };
    let diagnostics = if rasp_crash::panics_are_final() {
        lint()?
    } else {
        match catch_unwind(lint) {
            Ok(inner) => inner?,
            Err(error) => {
                let diagnostic = create_panic_diagnostic(&error, Some(path));
                Diagnostics::new(vec![diagnostic], FxHashMap::default())
            }
        }
    };
    Ok(diagnostics.with_earlier_fixes(path))
}
