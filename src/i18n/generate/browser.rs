use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use rayon::iter::{IntoParallelRefIterator as _, ParallelIterator as _};

use super::uses::{self, Module, Use};
use crate::i18n::formats;

const ROUTE_FILES: &[&str] = &[
    "default",
    "error",
    "forbidden",
    "global-error",
    "global-not-found",
    "layout",
    "loading",
    "not-found",
    "page",
    "template",
    "unauthorized",
];
const SCRIPTS: &[&str] = &["ts", "tsx", "js", "jsx", "mjs", "cjs", "mts", "cts"];

#[derive(Debug)]
pub(crate) struct Code {
    modules: HashMap<PathBuf, Module>,
    app: PathBuf,
    generated: PathBuf,
}

fn parsed(path: &Path) -> Option<Module> {
    let extension = path.extension()?.to_str()?;
    if !SCRIPTS.contains(&extension) {
        return None;
    }
    uses::read(path, &formats::read_text(path).ok()?)
}

impl Code {
    pub(crate) fn read(files: &[(PathBuf, String)], app: PathBuf, generated: PathBuf) -> Self {
        let own = files
            .par_iter()
            .filter(|(path, _)| !path.starts_with(&generated));
        let modules = own
            .filter_map(|(path, _)| Some((path.clone(), parsed(path)?)))
            .collect();
        Self {
            modules,
            app,
            generated,
        }
    }

    pub(crate) fn modules(&self) -> BTreeMap<&Path, &Module> {
        let all = self.modules.iter();
        all.map(|(path, module)| (path.as_path(), module)).collect()
    }

    pub(crate) fn reads_raw_elsewhere(&self) -> bool {
        self.modules()
            .values()
            .any(|module| module.reads_raw_elsewhere)
    }

    fn routes(&self) -> Vec<PathBuf> {
        let is_route = |path: &Path| {
            let stem = path.file_stem().and_then(|stem| stem.to_str());
            path.starts_with(&self.app) && stem.is_some_and(|stem| ROUTE_FILES.contains(&stem))
        };
        let all = self.modules().into_keys();
        all.filter(|path| is_route(path))
            .map(Path::to_path_buf)
            .collect()
    }

    fn scope(&self, path: &Path) -> Option<String> {
        let module = self.modules.get(path)?;
        module.scopes.iter().find_map(|(scope, _)| scope.clone())
    }

    fn scope_above(&self, route: &Path) -> String {
        let layouts = |folder: &Path| {
            let named = SCRIPTS
                .iter()
                .map(|end| folder.join(format!("layout.{end}")));
            named
                .filter(|layout| layout != route)
                .find_map(|layout| self.scope(&layout))
        };
        let folders = route.ancestors().skip(1);
        let inside = folders.take_while(|folder| folder.starts_with(&self.app));
        inside.into_iter().find_map(layouts).unwrap_or_default()
    }

    pub(crate) fn sent(&mut self) -> BTreeMap<String, Vec<Use>> {
        let mut scopes: BTreeMap<String, Vec<Use>> = BTreeMap::new();
        _ = scopes.entry(String::new()).or_default();
        let resolver = crate::deadcode::js::resolver(false);
        let mut seen: HashSet<(PathBuf, bool, String)> = HashSet::new();
        let mut open: Vec<(PathBuf, bool, String)> = self
            .routes()
            .into_iter()
            .map(|route| {
                let scope = self.scope_above(&route);
                (route, false, scope)
            })
            .collect();
        while let Some((path, from_client, outer)) = open.pop() {
            let Some(module) = self.module(&path) else {
                continue;
            };
            let is_client = module.is_client || (from_client && !module.is_action);
            let own = module.scopes.iter().find_map(|(scope, _)| scope.clone());
            let scope = own.filter(|_| !is_client).unwrap_or(outer);
            if !seen.insert((path.clone(), is_client, scope.clone())) {
                continue;
            }
            if is_client {
                let sent = scopes.entry(scope.clone()).or_default();
                sent.extend(module.uses.iter().cloned());
            } else if !module.scopes.is_empty() {
                _ = scopes.entry(scope.clone()).or_default();
            }
            let folder = path.parent().unwrap_or(&path);
            for import in &module.imports {
                let Ok(found) = resolver.resolve(folder, import) else {
                    continue;
                };
                let found = found.into_path_buf();
                let is_ours = !found.starts_with(&self.generated)
                    && !found
                        .components()
                        .any(|part| part.as_os_str() == "node_modules");
                if is_ours {
                    open.push((found, is_client, scope.clone()));
                }
            }
        }
        scopes
    }

    fn module(&mut self, path: &Path) -> Option<Module> {
        if !self.modules.contains_key(path) {
            let module = parsed(path)?;
            drop(self.modules.insert(path.to_path_buf(), module));
        }
        self.modules.get(path).cloned()
    }

    pub(crate) fn unnamed_scopes(&self) -> BTreeSet<(PathBuf, usize)> {
        let all = self.modules().into_iter();
        all.flat_map(|(path, module)| {
            let unnamed = module.scopes.iter().filter(|(scope, _)| scope.is_none());
            unnamed.map(|(_, line)| (path.to_path_buf(), *line))
        })
        .collect()
    }
}
