use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use ruff_cache::{CacheKey, CacheKeyHasher};
use ruff_db::diagnostic::Severity;
use ruff_linter::package::PackageRoot;
use ruff_linter::registry::Rule;
use ruff_linter::settings::types::PreviewMode;
use ruff_python_ast::helpers::{resolve_imported_module_path, to_module_path};
use ruff_python_ast::statement_visitor::{StatementVisitor, walk_stmt};
use ruff_python_ast::{PySourceType, Stmt};
use ruff_python_parser::parse_unchecked_source;
use ruff_workspace::Settings;
use rustc_hash::{FxHashMap, FxHashSet, FxHasher};

use crate::diagnostics::Diagnostics;
use crate::findings::{self, Finding};

#[derive(Debug, Clone, rkyv::Archive, rkyv::Deserialize, rkyv::Serialize)]
pub(crate) struct Recalled {
    findings: Vec<Finding>,
    modules: Vec<String>,
    place: u64,
}

#[derive(Debug)]
pub(crate) struct Surroundings {
    pub(crate) settings: u64,
    recalls: bool,
    remembers: bool,
    preview: PreviewMode,
    src: Vec<PathBuf>,
    sources: RwLock<FxHashMap<String, Option<usize>>>,
}

fn is_source(root: &Path, relative: &Path) -> bool {
    let candidate = root.join(relative);
    candidate.is_dir()
        || ["py", "pyi"]
            .iter()
            .any(|extension| candidate.with_extension(extension).is_file())
}

impl Surroundings {
    pub(crate) fn new(settings: &Settings, recalls: bool) -> Self {
        let mut hasher = CacheKeyHasher::new();
        settings.cache_key(&mut hasher);
        let rules = &settings.linter.rules;
        let recalls = recalls
            && !rules.enabled(Rule::NonExecutableFileWithShebang)
            && !rules.enabled(Rule::ExecutableFileWithoutShebang);
        Self {
            settings: std::hash::Hasher::finish(&hasher),
            recalls,
            remembers: recalls && log::log_enabled!(log::Level::Warn),
            preview: settings.linter.preview,
            src: settings.linter.src.clone(),
            sources: RwLock::default(),
        }
    }

    fn source_of(&self, module: &str) -> Option<usize> {
        if let Some(known) = self.sources.read().unwrap().get(module) {
            return *known;
        }
        let relative: PathBuf = module.split('.').collect();
        let found = if relative.as_os_str().is_empty() {
            None
        } else {
            self.src.iter().position(|root| is_source(root, &relative))
        };
        self.sources
            .write()
            .unwrap()
            .insert(module.to_owned(), found);
        found
    }

    fn place(&self, package: Option<PackageRoot<'_>>, modules: &[String]) -> u64 {
        let mut hasher = FxHasher::default();
        std::env::current_dir().ok().hash(&mut hasher);
        match package {
            Some(PackageRoot::Root { path }) => (1, path).hash(&mut hasher),
            Some(PackageRoot::Nested { path }) => (2, path).hash(&mut hasher),
            None => 0.hash(&mut hasher),
        }
        for module in modules {
            self.source_of(module).hash(&mut hasher);
        }
        hasher.finish()
    }

    pub(crate) fn recall(
        &self,
        package: Option<PackageRoot<'_>>,
        recalled: &Recalled,
    ) -> Option<Vec<Finding>> {
        (self.recalls && self.place(package, &recalled.modules) == recalled.place)
            .then(|| recalled.findings.clone())
    }

    pub(crate) fn remember(
        &self,
        path: &Path,
        package: Option<PackageRoot<'_>>,
        source: &str,
        source_type: PySourceType,
        diagnostics: &Diagnostics,
    ) -> Option<Recalled> {
        let names_missing_init =
            matches!(package, Some(PackageRoot::Nested { .. })) && path.ends_with("__init__.py");
        let fatal = diagnostics
            .inner
            .iter()
            .any(|diagnostic| diagnostic.severity() == Severity::Fatal);
        if !self.remembers || names_missing_init || fatal {
            return None;
        }
        let modules = imported(path, package, source, source_type);
        Some(Recalled {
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
                let module = resolve_imported_module_path(
                    import.level,
                    import.module.as_deref(),
                    self.module_path.as_deref(),
                );
                if let Some(module) = module {
                    for alias in &import.names {
                        self.names.insert(format!("{module}.{}", alias.name));
                    }
                    self.names.insert(module.into_owned());
                }
            }
            _ => walk_stmt(self, stmt),
        }
    }
}

fn imported(
    path: &Path,
    package: Option<PackageRoot<'_>>,
    source: &str,
    source_type: PySourceType,
) -> Vec<String> {
    let mut imports = Imports {
        module_path: package.and_then(|package| to_module_path(package.path(), path)),
        names: FxHashSet::default(),
    };
    imports.visit_body(parse_unchecked_source(source, source_type).suite());
    let mut names: Vec<String> = imports.names.into_iter().collect();
    names.sort_unstable();
    names
}
