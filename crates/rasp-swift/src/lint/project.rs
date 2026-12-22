use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};

use rustc_hash::FxHashMap;

use super::config::Configuration;
use super::config_file::{PathFilter, load, nested_config_path, root_configuration};

#[derive(Debug)]
pub struct Project {
    root: PathBuf,
    base: Arc<Configuration>,
    filter: PathFilter,
    reads_nested: bool,
    nested: RwLock<FxHashMap<PathBuf, Arc<Configuration>>>,
}

impl Project {
    pub fn open(root: &Path) -> Result<Self, String> {
        let mut configuration = root_configuration(root)?;
        configuration.read_baseline(root);
        Self::new(root, configuration, true)
    }

    pub fn with_configuration(root: &Path, configuration: Configuration) -> Result<Self, String> {
        Self::new(root, configuration, false)
    }

    fn new(root: &Path, base: Configuration, reads_nested: bool) -> Result<Self, String> {
        Ok(Self {
            root: root.to_owned(),
            filter: PathFilter::new(&base)?,
            base: Arc::new(base),
            reads_nested,
            nested: RwLock::default(),
        })
    }

    pub fn root_configuration(&self) -> &Configuration {
        &self.base
    }

    pub fn configuration(&self, path: &Path) -> Result<Option<Arc<Configuration>>, String> {
        if !self.filter.accepts(path) {
            return Ok(None);
        }
        let nested = self
            .reads_nested
            .then(|| self.root.join(path))
            .and_then(|path| nested_config_path(&self.root, path.parent()?));
        nested
            .map_or_else(|| Ok(Arc::clone(&self.base)), |path| self.nested(path))
            .map(Some)
    }

    fn nested(&self, path: PathBuf) -> Result<Arc<Configuration>, String> {
        let known = self
            .nested
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&path)
            .cloned();
        if let Some(configuration) = known {
            return Ok(configuration);
        }
        let configuration = Arc::new(self.base.merged_with(load(&path)?));
        _ = self
            .nested
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(path, Arc::clone(&configuration));
        Ok(configuration)
    }
}
