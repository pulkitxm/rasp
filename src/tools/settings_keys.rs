use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use memchr::memmem;
use twox_hash::XxHash3_128;

const ANOTHER_FOLDER: &[u8] = b"InheritParentConfig=";

type Folders = Mutex<HashMap<PathBuf, Option<u128>>>;

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Sources {
    pub(crate) files: &'static [&'static str],
    pub(crate) derived: Option<fn(&Path) -> Option<String>>,
}

#[derive(Debug, Default)]
pub(crate) struct SettingsKeys {
    sources: Sources,
    above: Folders,
    folders: Folders,
}

impl SettingsKeys {
    pub(crate) fn from(sources: Sources) -> Self {
        Self {
            sources,
            ..Self::default()
        }
    }

    pub(crate) fn of(&self, path: &Path) -> Option<u128> {
        let in_files = !self.sources.files.is_empty();
        if !in_files && !super::has_settings_in_key(path) {
            return Some(0);
        }
        let folder = path.parent()?;
        let known = lock(&self.folders).get(folder).copied();
        known.unwrap_or_else(|| {
            let settings = if in_files {
                self.in_files(path, folder)
            } else {
                super::settings_in_key(path)
            };
            _ = lock(&self.folders).insert(folder.to_path_buf(), settings);
            settings
        })
    }

    pub(crate) fn still_hold(&self, path: &Path) -> bool {
        self.of(path) == Self::from(self.sources).of(path)
    }

    fn in_files(&self, path: &Path, folder: &Path) -> Option<u128> {
        let above = self.above(&std::path::absolute(folder).ok()?)?;
        let derived = self.sources.derived.map(|derive| derive(path));
        Some(XxHash3_128::oneshot(
            format!("{above:x} {derived:?}").as_bytes(),
        ))
    }

    fn above(&self, folder: &Path) -> Option<u128> {
        if let Some(known) = lock(&self.above).get(folder) {
            return *known;
        }
        let parent = folder.parent().map_or(Some(0), |parent| self.above(parent));
        let key = parent.and_then(|mut key| {
            for name in self.sources.files {
                let file = folder.join(name);
                let Ok(bytes) = std::fs::read(&file) else {
                    continue;
                };
                if memmem::find(&bytes, ANOTHER_FOLDER).is_some() {
                    return None;
                }
                let content = XxHash3_128::oneshot(&bytes);
                let part = format!("{key:x} {content:x} {}", file.display());
                key = XxHash3_128::oneshot(part.as_bytes());
            }
            Some(key)
        });
        _ = lock(&self.above).insert(folder.to_path_buf(), key);
        key
    }
}

fn lock(folders: &Folders) -> MutexGuard<'_, HashMap<PathBuf, Option<u128>>> {
    folders.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::{SettingsKeys, Sources};

    #[test]
    fn only_files_below_a_config_have_it_in_their_key() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("a/.conf");
        std::fs::create_dir_all(dir.path().join("a/b")).unwrap();
        std::fs::create_dir_all(dir.path().join("c")).unwrap();
        let sources = Sources {
            files: &[".conf"],
            derived: None,
        };
        let key = |rel: &str| SettingsKeys::from(sources).of(&dir.path().join(rel));
        let (inside, beside) = (key("a/b/x"), key("c/x"));
        assert!(inside.is_some());
        assert_eq!(inside, beside);
        for text in ["one", "two"] {
            let before = key("a/b/x");
            std::fs::write(&config, text).unwrap();
            assert_ne!(key("a/b/x"), before);
            assert_eq!(key("a/b/x"), key("a/y"));
            assert_eq!(key("c/x"), beside);
        }
        std::fs::write(&config, "BasedOnStyle: InheritParentConfig=../other").unwrap();
        assert_eq!(key("a/b/x"), None);
        assert_eq!(key("c/x"), beside);
    }

    #[test]
    fn the_edition_of_a_workspace_beside_the_package_is_in_the_key() {
        let dir = tempfile::tempdir().unwrap();
        let write = |rel: &str, text: &str| {
            let path = dir.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        let package = "[package]\nname = \"a\"\nworkspace = \"../ws\"\n";
        write(
            "a/Cargo.toml",
            &format!("{package}edition.workspace = true\n"),
        );
        let sources = Sources {
            files: &["rustfmt.toml"],
            derived: Some(crate::tools::rust::edition),
        };
        let key = |edition: &str| {
            let table = "[workspace.package]\nedition = ";
            write("ws/Cargo.toml", &format!("{table}\"{edition}\"\n"));
            SettingsKeys::from(sources).of(&dir.path().join("a/src/lib.rs"))
        };
        assert_eq!(key("2021"), key("2021"));
        assert_ne!(key("2021"), key("2024"));
    }

    #[cfg(feature = "sql")]
    #[test]
    fn settings_edited_during_a_run_do_not_hold() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.sql");
        let settings = dir.path().join(".sqruff");
        std::fs::write(&settings, "[sqruff]\nmax_line_length = 80\n").unwrap();
        let before = SettingsKeys::default();
        assert!(before.still_hold(&file));
        std::fs::write(&settings, "[sqruff]\nmax_line_length = 90\n").unwrap();
        assert!(!before.still_hold(&file));
        assert!(before.still_hold(&dir.path().join("a.sh")));
    }
}
