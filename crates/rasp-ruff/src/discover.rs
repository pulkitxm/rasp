use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{self, AtomicUsize};
use std::sync::{Mutex, PoisonError, RwLock};

use anyhow::{Result, anyhow};
use globset::{Candidate, GlobSet};
use itertools::Itertools;
use log::debug;
use rasp_grep::ignore::{
    DirEntry, ParallelVisitor, ParallelVisitorBuilder, WalkBuilder, WalkState,
};
use rasp_write::ScriptKind;
use ruff_linter::fs;
use ruff_linter::package::PackageRoot;
use ruff_linter::packaging::is_package;
use ruff_workspace::pyproject::settings_toml;
use ruff_workspace::resolver::{
    ConfigurationCache, ConfigurationOrigin, ConfigurationTransformer, Project,
    PyprojectDiscoveryStrategy, ResolvedFile, RootProject, resolve_scoped_settings,
};
use ruff_workspace::{FileResolverSettings, Settings};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::args::ConfigArguments;
use crate::spread::{MANY, of_each};

mod listing;

pub use listing::Listing;

const FEW: usize = 1000;

static EXPECTED: AtomicUsize = AtomicUsize::new(usize::MAX);

pub fn expect_files(count: usize) {
    EXPECTED.store(count, atomic::Ordering::Relaxed);
}

pub fn walkers(files: usize) -> usize {
    if files < FEW {
        1
    } else {
        ruff_db::max_parallelism().get().min(12)
    }
}

#[derive(Debug)]
pub(crate) struct Resolver<'a> {
    root: &'a RootProject,
    projects: Vec<Project>,
    folders: FxHashMap<PathBuf, Option<usize>>,
}

impl<'a> Resolver<'a> {
    fn new(root: &'a RootProject) -> Self {
        Self {
            root,
            projects: Vec::new(),
            folders: FxHashMap::default(),
        }
    }

    pub(crate) const fn root_settings(&self) -> &Settings {
        &self.root.project.settings
    }

    const fn is_hierarchical(&self) -> bool {
        matches!(self.root.strategy, PyprojectDiscoveryStrategy::Hierarchical)
    }

    fn add(&mut self, folder: &Path, project: Option<Project>) {
        if folder.parent().is_none() || self.folders.contains_key(folder) {
            return;
        }
        let at = project.map(|project| {
            self.projects.push(project);
            self.projects.len() - 1
        });
        self.folders.insert(folder.to_path_buf(), at);
    }

    fn mark(&self) -> (usize, FxHashMap<PathBuf, Option<usize>>) {
        (self.projects.len(), self.folders.clone())
    }

    fn return_to(&mut self, (projects, folders): (usize, FxHashMap<PathBuf, Option<usize>>)) {
        self.projects.truncate(projects);
        self.folders = folders;
    }

    pub(crate) fn resolve(&self, path: &Path) -> &Settings {
        &self.resolve_with_path(path).settings
    }

    pub(crate) fn resolve_with_path(&self, path: &Path) -> &Project {
        self.place_of(path)
            .map_or(&self.root.project, |at| &self.projects[at])
    }

    fn place_of(&self, path: &Path) -> Option<usize> {
        if self.projects.is_empty() {
            return None;
        }
        path.ancestors()
            .find_map(|folder| self.folders.get(folder))
            .copied()
            .flatten()
    }

    pub(crate) fn settings(&self) -> impl Iterator<Item = &Settings> + Clone {
        std::iter::once(self.root_settings())
            .chain(self.projects.iter().map(|project| &project.settings))
    }

    pub(crate) fn package_roots(
        &'a self,
        files: &[&'a Path],
    ) -> FxHashMap<&'a Path, Option<PackageRoot<'a>>> {
        let mut packages: FxHashMap<&Path, bool> = files
            .iter()
            .filter(|file| file.ends_with("__init__.py"))
            .filter_map(|file| Some((file.parent()?, true)))
            .collect();
        let namespaces = self
            .settings()
            .any(|settings| !settings.linter.namespace_packages.is_empty());
        let mut roots: FxHashMap<&Path, Option<PackageRoot<'_>>> = FxHashMap::default();
        for file in files {
            let Some(folder) = file.parent() else {
                continue;
            };
            roots.entry(folder).or_insert_with(|| {
                let namespaces = if namespaces {
                    self.resolve(file).linter.namespace_packages.as_slice()
                } else {
                    &[]
                };
                folder
                    .ancestors()
                    .take_while(|folder| {
                        *packages
                            .entry(folder)
                            .or_insert_with(|| is_package(folder, namespaces))
                    })
                    .last()
                    .map(|path| PackageRoot::Root { path })
            });
        }
        let found: BTreeSet<&Path> = roots
            .values()
            .flatten()
            .copied()
            .map(PackageRoot::path)
            .collect();
        let mut outermost: FxHashSet<&Path> = FxHashSet::default();
        for root in found {
            if let Some(above) = root
                .ancestors()
                .skip(1)
                .find(|folder| outermost.contains(folder))
            {
                debug!(
                    "Ignoring nested package root: {} (under {})",
                    root.display(),
                    above.display()
                );
                roots.insert(root, Some(PackageRoot::nested(root)));
            } else if root.parent().is_some() && !has_brace(root) {
                outermost.insert(root);
            }
        }
        roots
    }
}

fn has_brace(path: &Path) -> bool {
    path.to_string_lossy().contains(['{', '}'])
}

fn is_left_out(path: &Path, settings: &Settings) -> bool {
    let Some(name) = path.file_name() else {
        debug!("Ignored path due to error in parsing: {path:?}");
        return true;
    };
    let (whole, name) = (Candidate::new(path), Candidate::new(name));
    let matches = |globs: &GlobSet| {
        !globs.is_empty() && (globs.is_match_candidate(&whole) || globs.is_match_candidate(&name))
    };
    let rules = &settings.file_resolver;
    if matches(&rules.exclude) {
        debug!("Ignored path via `exclude`: {path:?}");
        return true;
    }
    if matches(&rules.extend_exclude) {
        debug!("Ignored path via `extend-exclude`: {path:?}");
        return true;
    }
    false
}

fn is_included(path: &Path, rules: &FileResolverSettings) -> bool {
    if path.extension().is_none() {
        return is_matched(path, rules)
            || is_matched(&path.with_extension("py"), rules)
                && ScriptKind::of_file(path) == Some(ScriptKind::Python);
    }
    is_matched(path, rules)
}

fn is_matched(path: &Path, rules: &FileResolverSettings) -> bool {
    if rules.include.is_match(path) {
        debug!("Included path via `include`: {path:?}");
        return true;
    }
    if rules.extend_include.is_match(path) {
        debug!("Included path via `extend-include`: {path:?}");
        return true;
    }
    false
}

fn is_file_left_out(path: &Path, resolver: &Resolver<'_>) -> bool {
    for path in path.ancestors() {
        let settings = resolver.resolve(path);
        if path.file_name().is_none() {
            return false;
        }
        if is_left_out(path, settings) {
            return true;
        }
        if path == settings.file_resolver.project_root {
            return false;
        }
    }
    false
}

type Listed = Vec<Result<ResolvedFile, rasp_grep::ignore::Error>>;

struct Walk<'a> {
    resolver: RwLock<Resolver<'a>>,
    found: Mutex<(Listed, Result<()>)>,
    configurations: ConfigurationCache,
    transformer: &'a (dyn ConfigurationTransformer + Sync),
    rooted: Option<&'a Path>,
}

fn is_special(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|about| !about.is_file() && !about.is_dir())
}

fn refusal(error: &anyhow::Error) -> Option<std::io::Error> {
    let mut causes = error.chain().filter_map(|cause| cause.downcast_ref());
    causes.find_map(rasp_write::refusal)
}

fn may_pass(error: &anyhow::Error) -> Option<std::io::Error> {
    let mut causes = error.chain().filter_map(|cause| cause.downcast_ref());
    causes.find_map(rasp_write::may_pass)
}

pub fn once_let_go<T>(path: &Path, mut open: impl FnMut() -> Result<T>) -> Result<T> {
    let mut done = None;
    drop(rasp_write::once_let_go(path, || {
        let refused = done.insert(open()).as_ref().err().and_then(may_pass);
        refused.map_or(Ok(()), Err)
    }));
    done.unwrap_or_else(open)
}

const CONFIGS: [&str; 3] = [".ruff.toml", "ruff.toml", "pyproject.toml"];

pub fn may_configure(folder: &Path) -> bool {
    CONFIGS.iter().any(|name| folder.join(name).is_file())
}

pub fn dead_config(folder: &Path) -> Option<(PathBuf, std::io::Error)> {
    let mut configs = CONFIGS.iter().map(|name| folder.join(name));
    configs
        .find_map(|config| Some((rasp_write::dead_link(&config)?, config)))
        .map(|(error, config)| (config, error))
}

fn first_folders<'p>(paths: &'p [PathBuf], are_files: &[bool]) -> Vec<&'p Path> {
    let first = |(path, is_file): (&'p PathBuf, &bool)| path.ancestors().nth((*is_file).into());
    let mut folders: Vec<&Path> = paths.iter().zip(are_files).filter_map(first).collect();
    folders.dedup_by(|a, b| a.as_os_str() == b.as_os_str());
    folders
}

fn folders_without_config<'p>(starts: &[&'p Path], seen: &FxHashSet<&Path>) -> FxHashSet<&'p Path> {
    if starts.len() < MANY {
        return FxHashSet::default();
    }
    let mut met = seen.clone();
    let mut folders = Vec::new();
    for start in starts {
        folders.extend(start.ancestors().take_while(|folder| met.insert(folder)));
    }
    let configured = of_each(&folders, |folder| may_configure(folder));
    let plain = folders.into_iter().zip(configured);
    let plain = plain.filter(|(_, is_configured)| !is_configured);
    plain.map(|(folder, _)| folder).collect()
}

fn unpoisoned<T>(result: Result<T, PoisonError<T>>) -> T {
    result.unwrap_or_else(PoisonError::into_inner)
}

impl Walk<'_> {
    fn project_of(&self, folder: &Path) -> Result<Option<Option<Project>>> {
        let Some(config) = settings_toml(folder)? else {
            return Ok(None);
        };
        self.project_at(&config).map(Some)
    }

    fn project_at(&self, config: &Path) -> Result<Option<Project>> {
        if self.rooted == Some(config) {
            return Ok(None);
        }
        resolve_scoped_settings(
            config,
            self.transformer,
            ConfigurationOrigin::Ancestor,
            Some(&self.configurations),
        )
        .map(Some)
    }
}

struct Visitor<'w, 'a> {
    walk: &'w Walk<'a>,
    hierarchical: bool,
    files: Listed,
    error: Result<()>,
}

impl Visitor<'_, '_> {
    fn enter(&mut self, entry: &DirEntry) -> WalkState {
        match once_let_go(entry.path(), || self.walk.project_of(entry.path())) {
            Ok(Some(project)) => {
                unpoisoned(self.walk.resolver.write()).add(entry.path(), project);
            }
            Ok(None) => {}
            Err(error) => {
                self.error = Err(error);
                return WalkState::Quit;
            }
        }
        WalkState::Continue
    }

    fn keep(&mut self, entry: DirEntry) {
        if entry.depth() == 0 {
            self.files.push(Ok(ResolvedFile::Root(entry.into_path())));
            return;
        }
        let resolver = unpoisoned(self.walk.resolver.read());
        if is_included(entry.path(), &resolver.resolve(entry.path()).file_resolver) {
            self.files.push(Ok(ResolvedFile::Nested(entry.into_path())));
        }
    }
}

impl ParallelVisitor for Visitor<'_, '_> {
    fn visit(&mut self, entry: Result<DirEntry, rasp_grep::ignore::Error>) -> WalkState {
        let entry = match entry {
            Ok(entry) => {
                if let Some(error) = entry.error().filter(|error| error.refusal().is_some()) {
                    self.files.push(Err(error.clone()));
                }
                entry
            }
            Err(error) => {
                self.files.push(Err(error));
                return WalkState::Continue;
            }
        };
        if entry.depth() > 0 {
            let resolver = unpoisoned(self.walk.resolver.read());
            if is_left_out(entry.path(), resolver.resolve(entry.path())) {
                return WalkState::Skip;
            }
        }
        match entry.file_type() {
            Some(kind) if kind.is_dir() => {
                if self.hierarchical {
                    return self.enter(&entry);
                }
            }
            Some(kind) if entry.depth() > 0 && !kind.is_file() && is_special(entry.path()) => {}
            Some(_) => self.keep(entry),
            None => {}
        }
        WalkState::Continue
    }
}

impl Drop for Visitor<'_, '_> {
    fn drop(&mut self) {
        let mut found = unpoisoned(self.walk.found.lock());
        found.0.append(&mut self.files);
        let error = std::mem::replace(&mut self.error, Ok(()));
        if found.1.is_ok() {
            found.1 = error;
        }
    }
}

impl<'w> ParallelVisitorBuilder<'w> for &'w Walk<'_> {
    fn build(&mut self) -> Box<dyn ParallelVisitor + 'w> {
        Box::new(Visitor {
            walk: self,
            hierarchical: unpoisoned(self.resolver.read()).is_hierarchical(),
            files: Vec::new(),
            error: Ok(()),
        })
    }
}

fn without_repeats(mut files: Listed) -> Listed {
    files.sort_by(|a, b| match (a, b) {
        (Ok(a), Ok(b)) => a.cmp(b),
        (Ok(_), Err(_)) => Ordering::Less,
        (Err(_), Ok(_)) => Ordering::Greater,
        (Err(_), Err(_)) => Ordering::Equal,
    });
    files.dedup_by(|a, b| matches!((a, b), (Ok(a), Ok(b)) if a.path() == b.path()));
    files
}

pub(crate) fn project_files_in_path<'a>(
    paths: &[PathBuf],
    root: &'a RootProject,
    arguments: &'a ConfigArguments,
) -> Result<(Listed, Resolver<'a>)> {
    let paths = paths.iter().map(fs::normalize_path).unique().collect();
    let threads = walkers(EXPECTED.load(atomic::Ordering::Relaxed));
    let cwd = std::env::current_dir().ok();
    let listing = arguments.listing();
    files_below(paths, root, arguments, cwd, threads, listing)
}

fn files_below<'a>(
    mut paths: Vec<PathBuf>,
    root: &'a RootProject,
    transformer: &'a (dyn ConfigurationTransformer + Sync),
    cwd: Option<PathBuf>,
    threads: usize,
    listing: Option<&dyn Listing>,
) -> Result<(Listed, Resolver<'a>)> {
    let config = root.project.config_path();
    let walk = Walk {
        resolver: RwLock::new(Resolver::new(root)),
        found: Mutex::new((Vec::new(), Ok(()))),
        configurations: ConfigurationCache::default(),
        transformer,
        rooted: config.filter(|config| {
            let folder = config.parent();
            cwd.as_ref()
                .zip(folder)
                .is_some_and(|(cwd, folder)| cwd.starts_with(folder))
        }),
    };
    let is_file = |path: &PathBuf| path.symlink_metadata().is_ok_and(|found| found.is_file());
    let are_files = of_each(&paths, is_file);
    if unpoisoned(walk.resolver.read()).is_hierarchical() {
        let mut seen: FxHashSet<&Path> = config.and_then(Path::parent).into_iter().collect();
        let starts = first_folders(&paths, &are_files);
        let plain = folders_without_config(&starts, &seen);
        for start in starts {
            for folder in start.ancestors() {
                if !seen.insert(folder) {
                    break;
                }
                if plain.contains(folder) {
                    continue;
                }
                if let Some(project) = once_let_go(folder, || walk.project_of(folder))? {
                    unpoisoned(walk.resolver.write()).add(folder, project);
                    break;
                }
            }
        }
    }
    let rules = &root.project.settings.file_resolver;
    if rules.force_exclude {
        let resolver = unpoisoned(walk.resolver.read());
        if log::log_enabled!(log::Level::Debug) {
            paths.retain(|path| !is_file_left_out(path, &resolver));
        } else {
            let mut left_out =
                of_each(&paths, |path| is_file_left_out(path, &resolver)).into_iter();
            paths.retain(|_| left_out.next() == Some(false));
        }
        drop(resolver);
        if paths.is_empty() {
            return Ok((Vec::new(), unpoisoned(walk.resolver.into_inner())));
        }
    }
    if !paths.is_empty() && (!are_files.contains(&false) || paths.iter().all(is_file)) {
        let files = paths.into_iter().map(ResolvedFile::Root).map(Ok).collect();
        let resolver = unpoisoned(walk.resolver.into_inner());
        return Ok((without_repeats(files), resolver));
    }
    let listing = listing
        .filter(|_| rules.respect_gitignore && !log::log_enabled!(log::Level::Debug))
        .zip(paths.first().filter(|_| paths.len() == 1))
        .filter(|(listing, top)| {
            listing.top_at_any_age().map(Path::as_os_str) == Some(top.as_os_str())
        });
    let is_fresh = listing.is_some_and(|(listing, _)| listing.top().is_some());
    let is_refused = !is_fresh && rasp_write::can_start(threads).is_err();
    if let Some((listing, top)) = listing.filter(|_| is_fresh || is_refused)
        && let Some(files) = walk.files_of(listing, top)?
    {
        let resolver = unpoisoned(walk.resolver.into_inner());
        return Ok((without_repeats(files), resolver));
    }
    let (first, rest) = paths
        .split_first()
        .ok_or_else(|| anyhow!("Expected at least one path to search for Python files"))?;
    let mut builder = WalkBuilder::new(first);
    if let Some(cwd) = cwd {
        builder.current_dir(cwd);
    }
    for path in rest {
        builder.add(path);
    }
    builder
        .standard_filters(rules.respect_gitignore)
        .hidden(false);
    let is_refused = is_refused || is_fresh && rasp_write::can_start(threads).is_err();
    let mut threads = if is_refused { 1 } else { threads };
    drop(rasp_write::once_a_file_is_free(|| {
        *unpoisoned(walk.found.lock()) = (Vec::new(), Ok(()));
        let walker = builder.threads(threads).build_parallel();
        walker.visit(&mut &walk);
        threads = 1;
        let found = unpoisoned(walk.found.lock());
        let mut errors = found.0.iter().filter_map(|file| file.as_ref().err());
        let refused = errors.find_map(rasp_grep::ignore::Error::refusal);
        let refused = refused.or_else(|| found.1.as_ref().err().and_then(refusal));
        refused.map_or(Ok(()), Err)
    }));
    let (files, error) = unpoisoned(walk.found.into_inner());
    error?;
    Ok((
        without_repeats(files),
        unpoisoned(walk.resolver.into_inner()),
    ))
}

#[cfg(test)]
mod tests;
