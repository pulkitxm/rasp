use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{PoisonError, RwLock};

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

use crate::diagnostics::Diagnostics;
use crate::findings::{self, Finding};

#[derive(Debug, Clone, rkyv::Archive, rkyv::Deserialize, rkyv::Serialize)]
pub(crate) struct Recalled {
    pub(crate) findings: Vec<Finding>,
    modules: String,
    place: u64,
}

#[derive(Debug)]
pub(crate) struct Surroundings {
    pub(crate) settings: u64,
    preview: PreviewMode,
    directory: Option<PathBuf>,
    src: Vec<PathBuf>,
    folders: RwLock<FxHashMap<String, Vec<usize>>>,
    sources: RwLock<FxHashMap<String, Option<usize>>>,
}

fn known<T: Clone>(map: &RwLock<FxHashMap<String, T>>, name: &str, find: impl FnOnce() -> T) -> T {
    if let Some(found) = map.read().unwrap_or_else(PoisonError::into_inner).get(name) {
        return found.clone();
    }
    let found = find();
    map.write()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(name.to_owned(), found.clone());
    found
}

fn is_source(root: &Path, relative: &Path) -> bool {
    let candidate = root.join(relative);
    candidate.is_dir()
        || ["py", "pyi"]
            .iter()
            .any(|extension| candidate.with_extension(extension).is_file())
}

impl Surroundings {
    pub(crate) fn new(
        settings: &Settings,
        preview: PreviewMode,
        directory: Option<&PathBuf>,
    ) -> Self {
        let mut hasher = CacheKeyHasher::new();
        settings.cache_key(&mut hasher);
        Self {
            settings: hasher.finish(),
            preview,
            directory: directory.cloned(),
            src: settings.linter.src.clone(),
            folders: RwLock::default(),
            sources: RwLock::default(),
        }
    }

    fn source_of(&self, module: &str) -> Option<usize> {
        known(&self.sources, module, || {
            let relative: PathBuf = module.split('.').collect();
            let mut parts = relative.components();
            let first = parts.next()?;
            if parts.next().is_none() {
                return self.src.iter().position(|root| is_source(root, &relative));
            }
            let first = first.as_os_str().to_string_lossy();
            known(&self.folders, &first, || {
                (0..self.src.len())
                    .filter(|&root| self.src[root].join(&*first).is_dir())
                    .collect()
            })
            .into_iter()
            .find(|&root| is_source(&self.src[root], &relative))
        })
    }

    fn place(&self, package: Option<PackageRoot<'_>>, modules: &str) -> u64 {
        let mut hasher = FxHasher::default();
        self.preview.is_enabled().hash(&mut hasher);
        self.directory.hash(&mut hasher);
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
        package: Option<PackageRoot<'_>>,
        recalled: &Recalled,
    ) -> bool {
        self.place(package, &recalled.modules) == recalled.place
    }

    pub(crate) fn remember(
        &self,
        path: &Path,
        package: Option<PackageRoot<'_>>,
        modules: String,
        diagnostics: &Diagnostics,
    ) -> Option<Recalled> {
        let looks_above =
            matches!(package, Some(PackageRoot::Nested { .. })) && path.ends_with("__init__.py");
        let fatal = diagnostics
            .inner
            .iter()
            .any(|diagnostic| diagnostic.severity() == Severity::Fatal);
        (!looks_above && !fatal).then(|| Recalled {
            findings: findings::collect(diagnostics, self.preview),
            place: self.place(package, &modules),
            modules,
        })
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
