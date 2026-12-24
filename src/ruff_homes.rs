use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::Result;

use crate::canonical::Canonical;
use crate::config::{Home, Tree};
use crate::engine;
use crate::python::{self, Blocks, Invocation, Mode};

#[derive(Debug, Clone, Default)]
pub(crate) struct Folders {
    base: PathBuf,
    walked: Vec<PathBuf>,
    below: Arc<Mutex<HashMap<PathBuf, Arc<[PathBuf]>>>>,
}

impl Folders {
    pub(crate) fn new(base: PathBuf, walked: Vec<PathBuf>) -> Self {
        Self {
            base,
            walked,
            ..Self::default()
        }
    }

    fn below(&self, target: &Path, vendored: bool) -> Arc<[PathBuf]> {
        let mut known = self.below.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(found) = known.get(target) {
            return Arc::clone(found);
        }
        let is_below = |dir: &Path| dir.starts_with(target) && dir != target;
        let found: Arc<[PathBuf]> = if !self.walked.is_empty() && target.starts_with(&self.base) {
            self.walked
                .iter()
                .filter(|dir| is_below(dir))
                .cloned()
                .collect()
        } else {
            engine::walk_with(&[target.to_path_buf()], &[], true, true, vendored)
                .into_iter()
                .filter(|entry| entry.is_dir && is_below(&entry.path))
                .map(|entry| entry.path)
                .collect()
        };
        drop(known.insert(target.to_path_buf(), Arc::clone(&found)));
        found
    }
}

#[derive(Debug)]
pub(crate) struct Part {
    pub(crate) overrides: Vec<String>,
    pub(crate) files: Vec<PathBuf>,
    pub(crate) blocks: Blocks,
}

impl Part {
    pub(crate) fn invocation(
        &self,
        mode: Mode,
        options: &[OsString],
    ) -> Result<Option<Invocation>> {
        if self.files.is_empty() {
            return Ok(None);
        }
        let files = self.files.iter().map(|file| file.as_os_str().to_owned());
        let args: Vec<OsString> = options.iter().cloned().chain(files).collect();
        Ok(Some(python::parse(mode, &args, &self.overrides)?))
    }
}

#[derive(Debug)]
struct Territory {
    home: Arc<Home>,
    named: Vec<PathBuf>,
    inner: Vec<PathBuf>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Homes<'a> {
    pub(crate) tree: &'a Tree,
    pub(crate) root: &'a Path,
    pub(crate) cwd: &'a Path,
    pub(crate) folders: &'a Folders,
}

fn key(home: &Home) -> String {
    format!(
        "{}{:?}{:?}{:?}{:?}",
        home.base.display(),
        home.config.fmt.options,
        home.config.fmt.python,
        home.config.lint.python,
        home.config.files.exclude
    )
}

impl Homes<'_> {
    fn territories(&self, invocation: &Invocation) -> Result<Option<BTreeMap<String, Territory>>> {
        if invocation.stdin || invocation.range.is_some() || invocation.one_config {
            return Ok(None);
        }
        let start = self.tree.home(self.root)?;
        let start_key = key(&start);
        let mut canonical = Canonical::default();
        let targets: BTreeSet<PathBuf> = if invocation.files.is_empty() {
            BTreeSet::from([self.cwd.to_path_buf()])
        } else {
            invocation
                .files
                .iter()
                .map(|file| self.cwd.join(file))
                .map(|file| canonical.path(&file).unwrap_or(file))
                .collect()
        };
        let mut found: BTreeMap<String, Territory> = BTreeMap::new();
        let mut enter = |home: &Arc<Home>, path: PathBuf, named: bool| {
            let key = if Arc::ptr_eq(home, &start) {
                start_key.clone()
            } else {
                key(home)
            };
            let territory = found.entry(key).or_insert_with(|| Territory {
                home: Arc::clone(home),
                named: Vec::new(),
                inner: Vec::new(),
            });
            if named {
                territory.named.push(path);
            } else {
                territory.inner.push(path);
            }
        };
        for target in targets {
            if !target.is_dir() {
                let home = self.tree.home(target.parent().unwrap_or(self.root))?;
                enter(&home, target, true);
                continue;
            }
            let folders = self.folders.below(&target, start.config.files.vendored);
            self.tree.prepare(&folders);
            for dir in folders.iter() {
                let home = self.tree.home(dir)?;
                let above = self.tree.home(dir.parent().unwrap_or(self.root))?;
                if !Arc::ptr_eq(&home, &above) && key(&home) != key(&above) {
                    enter(&home, dir.clone(), false);
                }
            }
            enter(&self.tree.home(&target)?, target, true);
        }
        Ok((!found.keys().all(|key| *key == start_key)).then_some(found))
    }

    pub(crate) fn differ(&self, invocation: &Invocation) -> Result<bool> {
        Ok(self.territories(invocation)?.is_some())
    }

    pub(crate) fn split(&self, mode: Mode, invocation: &Invocation) -> Result<Option<Vec<Part>>> {
        let Some(territories) = self.territories(invocation)? else {
            return Ok(None);
        };
        let options = python::without_files(mode, invocation);
        let mut canonical = Canonical::default();
        let mut parts = Vec::with_capacity(territories.len());
        for (own_key, Territory { home, named, inner }) in territories {
            let targets: Vec<PathBuf> = named.iter().chain(&inner).cloned().collect();
            let overrides = python::overrides(&home.config, &home.base, &targets, &options)?.values;
            let mut known: HashMap<PathBuf, bool> = HashMap::new();
            let mut own = |path: &Path| {
                let path = canonical.path(path).unwrap_or_else(|_| path.to_path_buf());
                let dir = path.parent().unwrap_or(self.root);
                *known
                    .entry(dir.to_path_buf())
                    .or_insert_with(|| self.tree.home(dir).is_ok_and(|home| key(&home) == own_key))
            };
            let mut files = BTreeSet::new();
            let mut blocks = Blocks::default();
            for (paths, forced) in [(named, false), (inner, true)] {
                if paths.is_empty() {
                    continue;
                }
                let mut args = options.clone();
                if forced {
                    args.push("--force-exclude".into());
                }
                args.extend(
                    paths
                        .iter()
                        .map(|path| dunce::simplified(path).as_os_str().to_owned()),
                );
                let picked = python::selected(mode, &args, &overrides)?;
                files.extend(picked.files.into_iter().filter(|path| own(path)));
                blocks.extend(picked.blocks, &mut own);
            }
            parts.push(Part {
                overrides,
                files: files.into_iter().collect(),
                blocks,
            });
        }
        Ok(Some(parts))
    }
}
