use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

#[derive(Debug, Default)]
pub(crate) struct SettingsKeys {
    folders: Mutex<HashMap<PathBuf, Option<u128>>>,
}

impl SettingsKeys {
    pub(crate) fn of(&self, path: &Path) -> Option<Option<u128>> {
        if !super::has_settings_in_key(path) {
            return Some(None);
        }
        let folder = path.parent()?;
        let known = self.folders().get(folder).copied();
        known
            .unwrap_or_else(|| {
                let settings = super::settings_in_key(path);
                _ = self.folders().insert(folder.to_path_buf(), settings);
                settings
            })
            .map(Some)
    }

    pub(crate) fn still_hold(&self, now: &Self, path: &Path) -> bool {
        self.of(path) == now.of(path)
    }

    fn folders(&self) -> MutexGuard<'_, HashMap<PathBuf, Option<u128>>> {
        self.folders.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(all(test, feature = "sql"))]
mod tests {
    use super::SettingsKeys;

    #[test]
    fn settings_edited_during_a_run_do_not_hold() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.sql");
        let settings = dir.path().join(".sqruff");
        std::fs::write(&settings, "[sqruff]\nmax_line_length = 80\n").unwrap();
        let before = SettingsKeys::default();
        assert!(before.still_hold(&SettingsKeys::default(), &file));
        std::fs::write(&settings, "[sqruff]\nmax_line_length = 90\n").unwrap();
        assert!(!before.still_hold(&SettingsKeys::default(), &file));
        assert!(before.still_hold(&SettingsKeys::default(), &dir.path().join("a.sh")));
    }
}
