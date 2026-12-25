use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;

use crate::config::{self, Config, Home};
use crate::engine::{self, WalkEntry};

pub(super) fn kept_files(
    root: &Path,
    entries: Vec<WalkEntry>,
    config: &Config,
) -> Result<Vec<PathBuf>> {
    let excludes = config::globset(&config.files.exclude)?;
    let tree = config::Tree::new(root, None)?;
    let mut homes: HashMap<PathBuf, Option<Arc<Home>>> = HashMap::new();
    let mut files = engine::file_paths(root, entries);
    files.retain(|file| {
        let folder = file.parent().unwrap_or(root);
        let is_excluded = |home: &Option<Arc<Home>>| {
            home.as_ref().map_or_else(
                || excludes.is_match(engine::relative(root, file)),
                |home| home.excludes(file),
            )
        };
        if let Some(home) = homes.get(folder) {
            return !is_excluded(home);
        }
        let home = tree.home(folder).ok();
        !is_excluded(homes.entry(folder.to_path_buf()).or_insert(home))
    });
    Ok(files)
}

pub(super) fn files(root: &Path, starts: &[PathBuf], config: &Config) -> Result<Vec<PathBuf>> {
    let entries = engine::walk_with(starts, &[], true, true, config.files.vendored);
    kept_files(root, entries, config)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(broken: bool) -> Vec<String> {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        let inner = if broken {
            "root = ["
        } else {
            "root = true\n[files]\nexclude = [\"b.js\"]\n"
        };
        for (name, text) in [
            ("rasp.toml", "[files]\nexclude = [\"**/a.js\"]\n"),
            ("a.js", ""),
            ("b.js", ""),
            ("in/rasp.toml", inner),
            ("in/a.js", ""),
            ("in/b.js", ""),
        ] {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let config = config::load(&root, None).unwrap().config;
        files(&root, std::slice::from_ref(&root), &config)
            .unwrap()
            .iter()
            .map(|file| engine::relative(&root, file))
            .filter(|name| Path::new(name).extension().is_some_and(|end| end == "js"))
            .collect()
    }

    #[test]
    fn the_nearest_config_says_which_files_are_left_out() {
        assert_eq!(names(false), ["b.js", "in/a.js"]);
    }

    #[test]
    fn a_broken_nested_config_leaves_the_excludes_of_the_root() {
        assert_eq!(names(true), ["b.js", "in/b.js"]);
    }
}
