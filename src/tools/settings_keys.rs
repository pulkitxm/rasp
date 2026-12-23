use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

#[derive(Debug, Default)]
pub(crate) struct SettingsKeys {
    folders: Mutex<HashMap<PathBuf, Option<u128>>>,
}

impl SettingsKeys {
    pub(crate) fn key(&self, path: &Path, rel: &str) -> Option<String> {
        if !super::has_settings_in_key(path) {
            return Some(rel.to_owned());
        }
        let folder = path.parent()?;
        let known = self.folders().get(folder).copied();
        let settings = known.unwrap_or_else(|| {
            let settings = super::settings_in_key(path);
            _ = self.folders().insert(folder.to_path_buf(), settings);
            settings
        })?;
        Some(format!("{rel}\n{settings:032x}"))
    }

    fn folders(&self) -> std::sync::MutexGuard<'_, HashMap<PathBuf, Option<u128>>> {
        self.folders.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
