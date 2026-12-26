use std::fmt::Debug;
use std::panic::RefUnwindSafe;
use std::path::{Path, PathBuf};

use anyhow::Result;
use rayon::prelude::*;
use ruff_workspace::pyproject::settings_toml;
use ruff_workspace::resolver::ResolvedFile;
use rustc_hash::{FxHashMap, FxHashSet};

use super::{Listed, Resolver, Walk, is_included, is_left_out, once_a_file_is_free, unpoisoned};

const FEW_FOLDERS: usize = 16;
const FEW_FILES: usize = 128;

pub trait Listing: Debug + Send + Sync + RefUnwindSafe {
    fn top(&self) -> Option<&Path>;
    fn top_at_any_age(&self) -> Option<&Path>;
    fn folders(&self) -> Vec<&Path>;
    fn paths(&self) -> Vec<&Path>;
    fn unentered(&self) -> Vec<&Path>;
}

impl Walk<'_> {
    pub(super) fn files_of(&self, listing: &dyn Listing, top: &Path) -> Result<Option<Listed>> {
        rasp_write::start_workers(None)?;
        let mut resolver = unpoisoned(self.resolver.write());
        let before = resolver.mark();
        let hierarchical = resolver.is_hierarchical();
        if hierarchical && let Some(project) = once_a_file_is_free(|| self.project_of(top))? {
            resolver.add(top, project);
        }
        let mut folders = listing.folders();
        folders.sort_unstable();
        let top_project = resolver.place_of(top);
        let left_out = left_out_by(&resolver, top, &folders);
        let mut configs = if hierarchical {
            configs_in(&folders, &left_out)
        } else {
            FxHashMap::default()
        };
        let mut entered: FxHashSet<&Path> = std::iter::once(top).collect();
        for folder in folders {
            if !folder.parent().is_some_and(|above| entered.contains(above)) {
                continue;
            }
            let skip = if resolver.place_of(folder) == top_project {
                left_out.contains(folder)
            } else {
                is_left_out(folder, resolver.resolve(folder))
            };
            if skip {
                continue;
            }
            entered.insert(folder);
            let config = match configs.remove(folder) {
                Some(config) => config?,
                None if hierarchical => once_a_file_is_free(|| settings_toml(folder))?,
                None => None,
            };
            if let Some(config) = config {
                let project = once_a_file_is_free(|| self.project_at(&config))?;
                resolver.add(folder, project);
            }
        }
        let is_entered = |path: &Path| path.parent().is_some_and(|above| entered.contains(above));
        let left_out = |path: &Path| is_left_out(path, resolver.resolve(path));
        if !listing
            .unentered()
            .into_iter()
            .all(|path| !is_entered(path) || left_out(path))
        {
            resolver.return_to(before);
            return Ok(None);
        }
        let files = listing.paths();
        let files = files
            .par_iter()
            .with_min_len(FEW_FILES)
            .filter(|path| is_entered(path) && !left_out(path))
            .filter(|path| is_included(path, &resolver.resolve(path).file_resolver))
            .map(|path| Ok(ResolvedFile::Nested(path.to_path_buf())))
            .collect();
        Ok(Some(files))
    }
}

fn configs_in<'p>(
    folders: &[&'p Path],
    left_out: &FxHashSet<&Path>,
) -> FxHashMap<&'p Path, Result<Option<PathBuf>>> {
    let mut skipped: Option<&Path> = None;
    let mut entered = folders.to_vec();
    entered.retain(|folder| {
        if skipped.is_some_and(|skipped| folder.starts_with(skipped)) {
            return false;
        }
        skipped = left_out.contains(folder).then_some(*folder);
        skipped.is_none()
    });
    entered
        .par_iter()
        .with_min_len(FEW_FOLDERS)
        .map(|folder| (*folder, once_a_file_is_free(|| settings_toml(folder))))
        .collect()
}

fn left_out_by<'p>(
    resolver: &Resolver<'_>,
    top: &Path,
    folders: &[&'p Path],
) -> FxHashSet<&'p Path> {
    let settings = resolver.resolve(top);
    folders
        .par_iter()
        .with_min_len(FEW_FILES)
        .copied()
        .filter(|folder| is_left_out(folder, settings))
        .collect()
}
