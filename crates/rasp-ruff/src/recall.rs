use std::borrow::Borrow;
use std::collections::BTreeSet;
use std::fs::Metadata;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError, RwLock};
use std::time::SystemTime;

use ruff_cache::{CacheKey, CacheKeyHasher};
use ruff_db::diagnostic::Severity;
use ruff_linter::package::PackageRoot;
use ruff_linter::settings::types::PreviewMode;
use ruff_python_ast::helpers::{resolve_imported_module_path, to_module_path};
use ruff_python_ast::statement_visitor::{StatementVisitor, walk_stmt};
use ruff_python_ast::{ModModule, Stmt};
use ruff_python_parser::Parsed;
use ruff_workspace::Settings;
use rustc_hash::{FxHashMap, FxHashSet, FxHasher};
use twox_hash::XxHash3_64;

use crate::diagnostics::Diagnostics;
use crate::findings::{self, Packed};

#[derive(Debug, Clone, rkyv::Archive, rkyv::Deserialize, rkyv::Serialize)]
pub(crate) struct Recalled {
    pub(crate) findings: Packed,
    kept: Option<String>,
    run: u64,
    place: Place,
}

#[derive(Debug, Clone, rkyv::Archive, rkyv::Deserialize, rkyv::Serialize)]
pub(crate) struct Place {
    modules: String,
    hash: u64,
}

#[derive(Debug)]
pub(crate) struct Surroundings {
    pub(crate) settings: u64,
    preview: PreviewMode,
    run: u64,
    src: Vec<PathBuf>,
    folders: RwLock<FxHashMap<String, Vec<usize>>>,
    sources: RwLock<FxHashMap<u64, Option<u32>>>,
    above: RwLock<FxHashSet<String>>,
    links: Mutex<BTreeSet<PathBuf>>,
    lost_sight: AtomicBool,
    since: SystemTime,
}

pub(crate) type SettingsKey = fn(&Settings) -> u64;

pub(crate) fn check_key(settings: &Settings) -> u64 {
    let mut hasher = CacheKeyHasher::new();
    settings.cache_key(&mut hasher);
    crate::careful::is_careful().cache_key(&mut hasher);
    hasher.finish()
}

pub(crate) fn format_key(settings: &Settings) -> u64 {
    let mut hasher = CacheKeyHasher::new();
    "format".cache_key(&mut hasher);
    settings.preview.cache_key(&mut hasher);
    settings.linter.cache_key(&mut hasher);
    settings.formatter.cache_key(&mut hasher);
    hasher.finish()
}

fn known<K, Q, T>(map: &RwLock<FxHashMap<K, T>>, name: &Q, find: impl FnOnce() -> T) -> T
where
    K: Borrow<Q> + Eq + Hash,
    Q: ToOwned<Owned = K> + Eq + Hash + ?Sized,
    T: Clone,
{
    if let Some(found) = map.read().unwrap_or_else(PoisonError::into_inner).get(name) {
        return found.clone();
    }
    let found = find();
    map.write()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(name.to_owned(), found.clone());
    found
}

impl Surroundings {
    pub(crate) fn new(
        settings: &Settings,
        key: SettingsKey,
        preview: PreviewMode,
        directory: Option<&PathBuf>,
    ) -> Self {
        rasp_write::note_own_changes();
        let mut run = FxHasher::default();
        (preview.is_enabled(), directory).hash(&mut run);
        Self {
            settings: key(settings),
            preview,
            run: run.finish(),
            src: settings.linter.src.clone(),
            folders: RwLock::default(),
            sources: RwLock::default(),
            above: RwLock::default(),
            links: Mutex::default(),
            lost_sight: AtomicBool::new(false),
            since: SystemTime::now(),
        }
    }

    pub(crate) fn held(&self) -> bool {
        let modules = self.modules().unwrap_or_default();
        self.src
            .iter()
            .chain(&modules)
            .filter(|folder| folder.exists())
            .all(|folder| rasp_write::kept_its_names(folder, self.since))
    }

    pub(crate) fn lose_sight(&self) {
        self.lost_sight.store(true, Ordering::Relaxed);
    }

    pub(crate) fn links(&self) -> BTreeSet<PathBuf> {
        self.links
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn look(&self, path: PathBuf) -> Option<Metadata> {
        let found = std::fs::symlink_metadata(&path).ok()?;
        if !found.is_symlink() {
            return Some(found);
        }
        let target = std::fs::metadata(&path).ok();
        self.links
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(path);
        target
    }

    fn is_source(&self, root: &Path, relative: &Path) -> bool {
        let candidate = root.join(relative);
        let sources = ["py", "pyi"].map(|extension| candidate.with_extension(extension));
        self.look(candidate).is_some_and(|found| found.is_dir())
            || sources
                .into_iter()
                .any(|source| self.look(source).is_some_and(|found| found.is_file()))
    }

    pub(crate) fn modules(&self) -> Option<BTreeSet<PathBuf>> {
        if self.lost_sight.load(Ordering::Relaxed) {
            return None;
        }
        let folders = self.folders.read().unwrap_or_else(PoisonError::into_inner);
        let above = self.above.read().unwrap_or_else(PoisonError::into_inner);
        Some(
            above
                .iter()
                .flat_map(|above| {
                    let first = above.split('.').next().unwrap_or(above);
                    let roots = folders.get(first).map_or(&[][..], Vec::as_slice);
                    roots.iter().map(|&root| {
                        let relative: PathBuf = above.split('.').collect();
                        self.src[root].join(relative)
                    })
                })
                .collect(),
        )
    }

    fn source_of(&self, module: &str) -> Option<usize> {
        let name = XxHash3_64::oneshot(module.as_bytes());
        let found = known(&self.sources, &name, || {
            if let Some((above, _)) = module.rsplit_once('.') {
                self.above
                    .write()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(above.to_owned());
            }
            let relative: PathBuf = module.split('.').collect();
            let mut parts = relative.components();
            let first = parts.next()?;
            if parts.next().is_none() {
                let found = self
                    .src
                    .iter()
                    .position(|root| self.is_source(root, &relative));
                return found.and_then(|root| u32::try_from(root).ok());
            }
            let first = first.as_os_str().to_string_lossy();
            let root = known(&self.folders, &*first, || {
                (0..self.src.len())
                    .filter(|&root| {
                        self.look(self.src[root].join(&*first))
                            .is_some_and(|found| found.is_dir())
                    })
                    .collect()
            })
            .into_iter()
            .find(|&root| self.is_source(&self.src[root], &relative));
            root.and_then(|root| u32::try_from(root).ok())
        });
        found.map(|root| root as usize)
    }

    pub(crate) fn place(&self, package: Option<PackageRoot<'_>>, modules: String) -> Place {
        Place {
            hash: self.hash(package, &modules),
            modules,
        }
    }

    fn hash(&self, package: Option<PackageRoot<'_>>, modules: &str) -> u64 {
        let mut hasher = FxHasher::default();
        match package {
            Some(PackageRoot::Root { path }) => (1, path).hash(&mut hasher),
            Some(PackageRoot::Nested { path }) => (2, path).hash(&mut hasher),
            None => 0.hash(&mut hasher),
        }
        for module in modules.lines() {
            self.source_of(module).hash(&mut hasher);
        }
        hasher.finish()
    }

    pub(crate) fn still_holds(
        &self,
        path: &Path,
        package: Option<PackageRoot<'_>>,
        recalled: &Recalled,
    ) -> bool {
        (recalled.findings.is_empty() || recalled.run == self.run)
            && recalled.is_kept_alike(path)
            && self.hash(package, &recalled.place.modules) == recalled.place.hash
    }

    pub(crate) fn remember(
        &self,
        path: &Path,
        package: Option<PackageRoot<'_>>,
        place: Place,
        diagnostics: &Diagnostics,
        kept: Option<&'static str>,
    ) -> Option<Recalled> {
        let looks_above =
            matches!(package, Some(PackageRoot::Nested { .. })) && path.ends_with("__init__.py");
        let fatal = diagnostics
            .inner
            .iter()
            .any(|found| found.severity() == Severity::Fatal || found.is_invalid_syntax());
        (!looks_above && !fatal).then(|| Recalled {
            findings: findings::pack(
                &diagnostics.inner,
                &diagnostics.notebook_indexes,
                self.preview,
            ),
            kept: kept.map(str::to_owned),
            run: self.run,
            place,
        })
    }
}

impl Recalled {
    fn is_kept_alike(&self, path: &Path) -> bool {
        if self.kept.is_none() && !self.findings.has_fixable() {
            return true;
        }
        rasp_write::read_disk_to_string(path)
            .is_ok_and(|text| rasp_write::why_unfixable(path, &text) == self.kept.as_deref())
    }
}

struct Imports {
    module_path: Option<Vec<String>>,
    names: FxHashSet<String>,
}

impl StatementVisitor<'_> for Imports {
    fn visit_stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Import(import) => {
                self.names
                    .extend(import.names.iter().map(|alias| alias.name.to_string()));
            }
            Stmt::ImportFrom(import) => {
                self.names.extend(
                    resolve_imported_module_path(
                        import.level,
                        import.module.as_deref(),
                        self.module_path.as_deref(),
                    )
                    .map(String::from),
                );
            }
            _ => walk_stmt(self, stmt),
        }
    }
}

pub(crate) fn imported(
    path: &Path,
    package: Option<PackageRoot<'_>>,
    parsed: &Parsed<ModModule>,
) -> String {
    let mut imports = Imports {
        module_path: package.and_then(|package| to_module_path(package.path(), path)),
        names: FxHashSet::default(),
    };
    imports.visit_body(parsed.suite());
    let mut names: Vec<String> = imports.names.into_iter().collect();
    names.sort_unstable();
    names.join("\n")
}
