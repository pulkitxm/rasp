use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};

use oxc_resolver::{Resolver, TsConfig};
use rustc_hash::FxHashMap;

type Found = Result<PathBuf, bool>;
type Configs = [Option<Arc<TsConfig>>; 2];

#[derive(Debug)]
struct Asker {
    configs: Configs,
    answers: RwLock<FxHashMap<String, Found>>,
}

#[derive(Debug, Default)]
pub(super) struct Bare {
    scopes: HashSet<PathBuf>,
    homes: RwLock<HashMap<PathBuf, PathBuf>>,
    askers: RwLock<HashMap<PathBuf, Vec<Arc<Asker>>>>,
}

impl Bare {
    pub(super) fn new(scopes: impl Iterator<Item = PathBuf>) -> Self {
        Self {
            scopes: scopes.collect(),
            ..Self::default()
        }
    }

    pub(super) fn resolved(
        &self,
        resolvers: [&Resolver; 2],
        from: &Path,
        specifier: &str,
        resolve: impl FnOnce() -> Found,
    ) -> Found {
        let Some(asker) = self.asker(resolvers, from, specifier) else {
            return resolve();
        };
        let known = asker.answers.read().unwrap_or_else(PoisonError::into_inner);
        if let Some(found) = known.get(specifier) {
            return found.clone();
        }
        drop(known);
        let found = resolve();
        let mut known = asker
            .answers
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        drop(known.insert(specifier.to_owned(), found.clone()));
        found
    }

    fn asker(&self, resolvers: [&Resolver; 2], from: &Path, specifier: &str) -> Option<Arc<Asker>> {
        if !is_bare(specifier) || from.components().any(|part| is_modules(part.as_os_str())) {
            return None;
        }
        let home = self.home(from.parent()?);
        let [first, second] = resolvers.map(|resolver| resolver.find_tsconfig(from).ok());
        let configs = [first?, second?];
        let same = |asker: &&Arc<Asker>| {
            asker.configs.iter().zip(&configs).all(|pair| match pair {
                (Some(one), Some(other)) => Arc::ptr_eq(one, other),
                (None, None) => true,
                _ => false,
            })
        };
        let known = self.askers.read().unwrap_or_else(PoisonError::into_inner);
        if let Some(asker) = known.get(&home).and_then(|all| all.iter().find(same)) {
            return Some(Arc::clone(asker));
        }
        drop(known);
        let mut known = self.askers.write().unwrap_or_else(PoisonError::into_inner);
        let all = known.entry(home).or_default();
        let found = all.iter().find(same).map(Arc::clone);
        let asker = found.unwrap_or_else(|| {
            let asker = Arc::new(Asker {
                configs,
                answers: RwLock::default(),
            });
            all.push(Arc::clone(&asker));
            asker
        });
        drop(known);
        Some(asker)
    }

    fn home(&self, folder: &Path) -> PathBuf {
        let known = self.homes.read().unwrap_or_else(PoisonError::into_inner);
        if let Some(home) = known.get(folder) {
            return home.clone();
        }
        drop(known);
        let home = folder
            .ancestors()
            .find(|dir| {
                self.scopes.contains(*dir)
                    || ["package.json", "node_modules"]
                        .iter()
                        .any(|name| dir.join(name).symlink_metadata().is_ok())
            })
            .unwrap_or_else(|| Path::new(""))
            .to_path_buf();
        let mut known = self.homes.write().unwrap_or_else(PoisonError::into_inner);
        drop(known.insert(folder.to_path_buf(), home.clone()));
        home
    }
}

fn is_modules(name: &std::ffi::OsStr) -> bool {
    name == "node_modules"
}

fn is_bare(specifier: &str) -> bool {
    specifier.starts_with(|first: char| first.is_ascii_alphanumeric() || first == '@')
        && !specifier.contains([':', '\\'])
        && !specifier.split('/').any(|part| part == "..")
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::super::resolver;
    use super::*;

    #[test]
    fn folders_of_one_package_ask_once_for_a_package() {
        let dir = tempfile::tempdir().expect("a folder");
        let file = |name: &str, text: &str| {
            let path = dir.path().join(name);
            std::fs::create_dir_all(path.parent().expect("a parent")).expect("its folder");
            std::fs::write(&path, text).expect("the file");
            path
        };
        for package in ["package.json", "nested/package.json"] {
            drop(file(package, "{}"));
        }
        drop(file("typed/tsconfig.json", "{}"));
        let near = file("one/a.ts", "");
        let far = file("two/deep/b.ts", "");
        let nested = file("nested/c.ts", "");
        let typed = file("typed/d.ts", "");
        let scoped = file("scoped/e.ts", "");
        let installed = file("node_modules/pack/f.ts", "");
        let (first, second) = (resolver(true), resolver(false));
        let bare = Bare::new(std::iter::once(dir.path().join("scoped")));
        let asked = Cell::new(0);
        let ask = |from: &Path, specifier: &str| {
            let before = asked.get();
            let found = bare.resolved([&first, &second], from, specifier, || {
                asked.set(before + 1);
                Err(false)
            });
            assert_eq!(found, Err(false), "{specifier} from {}", from.display());
            asked.get() > before
        };
        assert!(ask(&near, "react"), "the first one is looked up");
        assert!(!ask(&far, "react"), "the same package, another folder");
        assert!(ask(&far, "react/jsx"), "another name");
        for other in [&nested, &typed, &scoped] {
            assert!(ask(other, "react"), "{}", other.display());
            assert!(!ask(other, "react"), "{}", other.display());
        }
        for never in ["./react", "/react", "#react", "react/../vue"] {
            assert!(ask(&near, never), "{never}");
            assert!(ask(&near, never), "{never}");
        }
        assert!(ask(&installed, "react"), "an installed package");
        assert!(ask(&installed, "react"), "an installed package");
    }
}
