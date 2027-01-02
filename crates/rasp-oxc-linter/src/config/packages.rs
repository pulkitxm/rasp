use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};

use rustc_hash::{FxHashMap, FxHashSet};
use serde_json::Value;

const LISTS: [&str; 3] = ["dependencies", "devDependencies", "peerDependencies"];

type Names = Arc<FxHashSet<String>>;

#[derive(Debug, Default)]
pub struct Packages(RwLock<FxHashMap<PathBuf, Names>>);

impl Packages {
    pub fn uses(&self, folder: &Path, wanted: &[String]) -> bool {
        let names = self.of(folder);
        wanted.iter().any(|name| names.contains(name))
    }

    fn of(&self, folder: &Path) -> Names {
        let known = self.0.read().unwrap_or_else(PoisonError::into_inner).get(folder).cloned();
        if let Some(names) = known {
            return names;
        }
        let own = named_in(&folder.join("package.json"));
        let names = match folder.parent() {
            Some(above) if own.is_empty() && !folder.join(".git").exists() => self.of(above),
            _ => Arc::new(own),
        };
        self.0
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(folder.to_path_buf(), Arc::clone(&names));
        names
    }
}

fn named_in(manifest: &Path) -> FxHashSet<String> {
    let manifest = std::fs::read(manifest)
        .ok()
        .and_then(|text| serde_json::from_slice::<Value>(&text).ok())
        .unwrap_or_default();
    LISTS
        .iter()
        .filter_map(|list| manifest.get(list)?.as_object())
        .flat_map(|packages| packages.keys().cloned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::Packages;

    #[test]
    fn the_nearest_manifest_that_names_a_package_decides() {
        let dir = tempfile::tempdir().unwrap();
        let write = |path: &str, text: &str| {
            let path = dir.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(".git/HEAD", "");
        write("package.json", r#"{"devDependencies":{"vitest":"1"}}"#);
        write("web/package.json", r#"{"dependencies":{"react":"19"}}"#);
        write("web/src/package.json", r#"{"type":"module"}"#);
        write("broken/package.json", "{");
        let packages = Packages::default();
        let uses =
            |folder: &str, name: &str| packages.uses(&dir.path().join(folder), &[name.to_owned()]);
        assert!(uses("web/src/deep", "react"));
        assert!(!uses("web/src/deep", "vitest"));
        assert!(uses("server", "vitest"));
        assert!(!uses("server", "react"));
        assert!(uses("broken", "vitest"));
    }
}
