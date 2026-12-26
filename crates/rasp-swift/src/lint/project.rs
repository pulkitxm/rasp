use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};

use rustc_hash::FxHashMap;

use super::baseline::Baseline;
use super::config::Configuration;
use super::config_file::{CONFIG_FILE_NAME, load, load_nested, standardized};
use super::report::Violation;
use super::scope::Scope;

type Folders = RwLock<FxHashMap<PathBuf, Result<Folder, BrokenConfiguration>>>;

#[derive(Debug)]
pub struct Project {
    root: PathBuf,
    main: Folder,
    reads_files: bool,
    folders: Folders,
    bases: Folders,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrokenConfiguration {
    pub path: PathBuf,
    pub reason: String,
}

#[derive(Clone, Debug)]
pub struct Folder {
    pub configuration: Arc<Configuration>,
    base: Arc<Base>,
}

#[derive(Debug)]
struct Base {
    folder: PathBuf,
    configuration: Arc<Configuration>,
    scope: Scope,
    baseline: Option<Baseline>,
    files: Vec<PathBuf>,
}

impl Project {
    pub fn open(root: &Path) -> Result<Self, String> {
        let root = std::path::absolute(root).map_err(|error| error.to_string())?;
        let main = if rasp_write::is_there(&root.join(CONFIG_FILE_NAME)) {
            Folder::open(&root, Path::new(""))?
        } else {
            Folder::base(&root, Path::new(""), Configuration::default(), Vec::new())?
        };
        Ok(Self::new(root, main, true))
    }

    pub fn with_configuration(root: &Path, configuration: Configuration) -> Result<Self, String> {
        let root = std::path::absolute(root).map_err(|error| error.to_string())?;
        let configuration = configuration.placed_in(&root).checked()?;
        let main = Folder::base(&root, Path::new(""), configuration, Vec::new())?;
        Ok(Self::new(root, main, false))
    }

    fn new(root: PathBuf, main: Folder, reads_files: bool) -> Self {
        Self {
            root,
            main,
            reads_files,
            folders: RwLock::default(),
            bases: RwLock::default(),
        }
    }

    pub fn root_configuration(&self) -> &Configuration {
        &self.main.configuration
    }

    pub fn folder(&self, path: &Path) -> Result<Option<Folder>, BrokenConfiguration> {
        let Some(directory) = path.parent().filter(|_| self.reads_files) else {
            return Ok(self.main.accepts(path).then(|| self.main.clone()));
        };
        if !self.base_above(directory)?.accepts(path) {
            return Ok(None);
        }
        self.folder_at(directory).map(Some)
    }

    fn base_above(&self, directory: &Path) -> Result<Folder, BrokenConfiguration> {
        if !self.main.base.files.is_empty() {
            return Ok(self.main.clone());
        }
        if let Some(base) = known(&self.bases, directory) {
            return base;
        }
        let mut folders: Vec<_> = directory.ancestors().collect();
        folders.reverse();
        let base = folders
            .into_iter()
            .find(|folder| rasp_write::is_there(&self.root.join(folder).join(CONFIG_FILE_NAME)))
            .map_or_else(|| Ok(self.main.clone()), |folder| self.folder_at(folder));
        remember(&self.bases, directory, &base);
        base
    }

    pub fn thresholds(&self) -> Vec<(PathBuf, usize)> {
        let folders = self.folders.read().unwrap_or_else(PoisonError::into_inner);
        let mut thresholds: Vec<(PathBuf, usize)> = folders
            .values()
            .flatten()
            .chain([&self.main])
            .filter_map(|folder| {
                let threshold = folder.base.configuration.warning_threshold?;
                Some((folder.base.folder.clone(), threshold))
            })
            .collect();
        thresholds.sort_unstable();
        thresholds.dedup();
        thresholds
    }

    pub fn broken_rules(&self) -> Vec<(PathBuf, String)> {
        let folders = self.folders.read().unwrap_or_else(PoisonError::into_inner);
        let mut seen = BTreeSet::new();
        let mut all: Vec<_> = folders
            .iter()
            .filter_map(|(path, folder)| Some((path, folder.as_ref().ok()?)))
            .collect();
        all.sort_unstable_by_key(|(folder, _)| *folder);
        [(&PathBuf::new(), &self.main)]
            .into_iter()
            .chain(all)
            .flat_map(|(path, folder)| {
                let reasons = folder.configuration.broken_rules();
                reasons.iter().map(move |reason| (path, reason))
            })
            .filter(|(_, reason)| seen.insert((*reason).clone()))
            .map(|(path, reason)| (path.clone(), reason.clone()))
            .collect()
    }

    fn folder_at(&self, directory: &Path) -> Result<Folder, BrokenConfiguration> {
        if directory.as_os_str().is_empty() {
            return Ok(self.main.clone());
        }
        if let Some(folder) = known(&self.folders, directory) {
            return folder;
        }
        let folder = self
            .folder_at(directory.parent().unwrap_or(Path::new("")))
            .and_then(|parent| {
                self.below(parent, directory)
                    .map_err(|reason| BrokenConfiguration {
                        path: directory.join(CONFIG_FILE_NAME),
                        reason,
                    })
            });
        remember(&self.folders, directory, &folder);
        folder
    }

    fn below(&self, parent: Folder, directory: &Path) -> Result<Folder, String> {
        let path = self.root.join(directory).join(CONFIG_FILE_NAME);
        if !rasp_write::is_there(&path) || parent.base.files.contains(&standardized(&path)) {
            return Ok(parent);
        }
        if parent.base.files.is_empty() {
            return Folder::open(&self.root, directory);
        }
        let nested = load_nested(&path)?;
        Ok(Folder {
            configuration: Arc::new(parent.base.configuration.with_nested(nested)),
            base: parent.base,
        })
    }
}

fn known(folders: &Folders, directory: &Path) -> Option<Result<Folder, BrokenConfiguration>> {
    let folders = folders.read().unwrap_or_else(PoisonError::into_inner);
    folders.get(directory).cloned()
}

fn remember(folders: &Folders, directory: &Path, folder: &Result<Folder, BrokenConfiguration>) {
    _ = folders
        .write()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(directory.to_owned(), folder.clone());
}

impl Folder {
    fn open(root: &Path, folder: &Path) -> Result<Self, String> {
        let (configuration, files) = load(&root.join(folder).join(CONFIG_FILE_NAME))?;
        Self::base(root, folder, configuration, files)
    }

    fn base(
        root: &Path,
        folder: &Path,
        mut configuration: Configuration,
        files: Vec<PathBuf>,
    ) -> Result<Self, String> {
        let baseline = configuration.read_baseline();
        let scope = Scope::new(
            &root.join(folder),
            &configuration.included,
            &configuration.excluded,
        )?;
        let configuration = Arc::new(configuration);
        Ok(Self {
            configuration: Arc::clone(&configuration),
            base: Arc::new(Base {
                folder: folder.to_owned(),
                configuration,
                scope,
                baseline,
                files,
            }),
        })
    }

    fn accepts(&self, path: &Path) -> bool {
        self.base.scope.accepts(self.base.relative(path))
    }

    pub fn without_known(
        &self,
        path: &Path,
        source: &str,
        violations: Vec<Violation>,
    ) -> Vec<Violation> {
        match &self.base.baseline {
            Some(baseline) => {
                let path = self.base.relative(path).to_string_lossy();
                baseline.without_known(&path, source, violations)
            }
            None => violations,
        }
    }
}

impl Base {
    fn relative<'a>(&self, path: &'a Path) -> &'a Path {
        path.strip_prefix(&self.folder).unwrap_or(path)
    }
}
