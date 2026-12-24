use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::{Result, bail};

use crate::canonical::Canonical;
use crate::config::{Home, Tree};
use crate::engine;
use crate::python::{self, Blocks, Invocation, Mode, Unreadable};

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
    pub(crate) unreadable: &'a [Unreadable],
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
                .map(|file| {
                    let real = if file.is_dir() {
                        canonical.path(&file)
                    } else {
                        canonical.entry(&file)
                    };
                    real.unwrap_or(file)
                })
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
                let home = self.tree.home(&self.real_folder(&target))?;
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

    fn real_folder(&self, file: &Path) -> PathBuf {
        if let Some(target) = file
            .is_symlink()
            .then(|| file.canonicalize().ok())
            .flatten()
        {
            return target
                .parent()
                .filter(|dir| self.tree.covers(dir))
                .unwrap_or(self.root)
                .to_path_buf();
        }
        file.parent().unwrap_or(self.root).to_path_buf()
    }

    fn all_known(&self, unreadable: &[Unreadable], targets: &[PathBuf]) -> Result<()> {
        let missed = unreadable.iter().find(|config| {
            config.holds_python
                && targets.iter().any(|target| config.meets(target))
                && !self.unreadable.iter().any(|known| known.same(config))
        });
        match missed {
            Some(config) => bail!("{}", config.message(self.root, "checked")),
            None => Ok(()),
        }
    }

    pub(crate) fn differ(&self, invocation: &Invocation) -> Result<bool> {
        Ok(self.territories(invocation)?.is_some())
    }

    pub(crate) fn split(&self, mode: Mode, invocation: &Invocation) -> Result<Option<Vec<Part>>> {
        let Some(territories) = self.territories(invocation)? else {
            return Ok(None);
        };
        let options = python::without_files(mode, invocation);
        let mut claims = Claims::default();
        let mut parts = Vec::with_capacity(territories.len());
        for (own_key, territory) in territories {
            parts.push(self.part(mode, &options, &own_key, territory, &mut claims)?);
        }
        for (own_key, territory) in claims.unclaimed(self) {
            parts.push(self.part(mode, &options, &own_key, territory, &mut claims)?);
        }
        Ok(Some(parts))
    }

    fn part(
        &self,
        mode: Mode,
        options: &[OsString],
        own_key: &str,
        Territory { home, named, inner }: Territory,
        claims: &mut Claims,
    ) -> Result<Part> {
        let targets: Vec<PathBuf> = named.iter().chain(&inner).cloned().collect();
        let mut config = home.config.clone();
        config.files.vendored = self.tree.home(self.root)?.config.files.vendored;
        let found = python::overrides(&config, &home.base, &targets, options)?;
        self.all_known(&found.unreadable, &targets)?;
        let overrides = found.values;
        let mut problem = None;
        let mut own = |path: &Path| match claims.owned(self, own_key, path) {
            Ok(owned) => owned,
            Err(error) => {
                problem = Some(error);
                false
            }
        };
        let mut files = BTreeSet::new();
        let mut blocks = Blocks::default();
        for (paths, forced) in [(named, false), (inner, true)] {
            if paths.is_empty() {
                continue;
            }
            let force = forced.then(|| OsString::from("--force-exclude"));
            let args: Vec<OsString> = force
                .into_iter()
                .chain(options.iter().cloned())
                .chain(
                    paths
                        .iter()
                        .map(|path| dunce::simplified(path).as_os_str().to_owned()),
                )
                .collect();
            let picked = python::selected(mode, &args, &overrides)?;
            files.extend(picked.files.into_iter().filter(|path| own(path)));
            blocks.extend(picked.blocks, &mut own);
        }
        if let Some(error) = problem {
            return Err(error);
        }
        Ok(Part {
            overrides,
            files: files.into_iter().collect(),
            blocks,
        })
    }
}

#[derive(Default)]
struct Claims {
    canonical: Canonical,
    owners: HashMap<PathBuf, (String, Arc<Home>)>,
    claimed: HashSet<PathBuf>,
    passed_on: BTreeSet<PathBuf>,
}

impl Claims {
    fn owned(&mut self, homes: &Homes<'_>, own_key: &str, path: &Path) -> Result<bool> {
        let path = self
            .canonical
            .entry(path)
            .unwrap_or_else(|_| path.to_path_buf());
        let dir = homes.real_folder(&path);
        let owner = if let Some((owner, _)) = self.owners.get(&dir) {
            owner
        } else {
            let home = homes.tree.home(&dir)?;
            let owner = (key(&home), home);
            &self.owners.entry(dir).or_insert(owner).0
        };
        let mine = owner == own_key;
        if mine {
            _ = self.claimed.insert(path);
        } else {
            _ = self.passed_on.insert(path);
        }
        Ok(mine)
    }

    fn unclaimed(&mut self, homes: &Homes<'_>) -> BTreeMap<String, Territory> {
        let mut found = BTreeMap::new();
        for path in std::mem::take(&mut self.passed_on) {
            if self.claimed.contains(&path) {
                continue;
            }
            let Some((owner, home)) = self.owners.get(&homes.real_folder(&path)) else {
                continue;
            };
            found
                .entry(owner.clone())
                .or_insert_with(|| Territory {
                    home: Arc::clone(home),
                    named: Vec::new(),
                    inner: Vec::new(),
                })
                .inner
                .push(path);
        }
        found
    }
}
