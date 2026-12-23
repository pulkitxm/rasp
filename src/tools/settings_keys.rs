use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use memchr::memmem;
use twox_hash::XxHash3_128;

type Folders<T> = Mutex<HashMap<PathBuf, Option<T>>>;

pub(crate) type OfFolder = Arc<dyn Fn(&Path) -> Option<String> + Send + Sync>;

#[derive(Clone, Default)]
pub(crate) struct Sources {
    pub(crate) files: &'static [&'static str],
    pub(crate) nearest: Option<Nearest>,
    pub(crate) folder: Option<OfFolder>,
}

#[derive(Clone, Copy)]
pub(crate) struct Nearest {
    pub(crate) name: &'static str,
    pub(crate) read: fn(&Path) -> Option<String>,
}

#[derive(Clone, Copy, Default)]
struct Above {
    files: u128,
    nearest: u128,
}

#[derive(Default)]
pub(crate) struct SettingsKeys {
    sources: Sources,
    above: Folders<Above>,
    folders: Folders<u128>,
}

impl SettingsKeys {
    pub(crate) fn from(sources: Sources) -> Self {
        Self {
            sources,
            ..Self::default()
        }
    }

    pub(crate) fn of(&self, path: &Path) -> Option<u128> {
        let in_files = !self.sources.files.is_empty() || self.sources.folder.is_some();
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
        self.of(path) == Self::from(self.sources.clone()).of(path)
    }

    fn in_files(&self, path: &Path, folder: &Path) -> Option<u128> {
        let Above { files, nearest } = self.above(&std::path::absolute(folder).ok()?)?;
        let own = match &self.sources.folder {
            Some(read) => read(path)?,
            None => String::new(),
        };
        Some(hash(&format!("{files:x} {nearest:x} {own}")))
    }

    fn above(&self, folder: &Path) -> Option<Above> {
        let mut unknown = Vec::new();
        let mut above = Some(Above::default());
        for folder in folder.ancestors() {
            if let Some(known) = lock(&self.above).get(folder) {
                above = *known;
                break;
            }
            unknown.push(folder);
        }
        for folder in unknown.into_iter().rev() {
            above = above.and_then(|above| self.with(above, folder));
            _ = lock(&self.above).insert(folder.to_path_buf(), above);
        }
        above
    }

    fn with(&self, mut above: Above, folder: &Path) -> Option<Above> {
        for name in self.sources.files {
            let file = folder.join(name);
            let Ok(bytes) = std::fs::read(&file) else {
                continue;
            };
            if name.ends_with("clang-format") && may_inherit_from_another_folder(&bytes) {
                return None;
            }
            let content = XxHash3_128::oneshot(&bytes);
            above.files = hash(&format!("{:x} {content:x} {}", above.files, file.display()));
        }
        if let Some(Nearest { name, read }) = self.sources.nearest {
            let file = folder.join(name);
            if file.is_file() {
                above.nearest = hash(&format!("{:?}", read(&file)));
            }
        }
        Some(above)
    }
}

fn may_inherit_from_another_folder(config: &[u8]) -> bool {
    let config = config.to_ascii_lowercase();
    let has = |text: &str| memmem::find(&config, text.as_bytes()).is_some();
    has("inheritparentconfig=") || ["\\x", "\\u", "\\\n", "\\\r"].into_iter().any(has)
}

fn hash(text: &str) -> u128 {
    XxHash3_128::oneshot(text.as_bytes())
}

fn lock<T>(folders: &Folders<T>) -> MutexGuard<'_, HashMap<PathBuf, Option<T>>> {
    folders.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::{Nearest, SettingsKeys, Sources};

    #[test]
    fn only_files_below_a_config_have_it_in_their_key() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("a/.conf");
        std::fs::create_dir_all(dir.path().join("a/b")).unwrap();
        std::fs::create_dir_all(dir.path().join("c")).unwrap();
        let key = |rel: &str| {
            let sources = Sources {
                files: &[".conf"],
                ..Sources::default()
            };
            SettingsKeys::from(sources).of(&dir.path().join(rel))
        };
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
    }

    #[test]
    fn a_config_that_inherits_from_another_folder_has_no_key() {
        let dir = tempfile::tempdir().unwrap();
        let key = |style: &str| {
            let sources = Sources {
                files: &[".clang-format"],
                ..Sources::default()
            };
            std::fs::write(dir.path().join(".clang-format"), style).unwrap();
            SettingsKeys::from(sources).of(&dir.path().join("a/b.c"))
        };
        for style in ["InheritParentConfig", "Google", "{ IndentWidth: 2 }"] {
            assert!(
                key(&format!("BasedOnStyle: {style}\n")).is_some(),
                "{style}"
            );
        }
        for style in [
            "InheritParentConfig=../other",
            "inheritPARENTconfig=../other",
            "\"InheritParentConfig\\x3d../other\"",
            "\"\\u0049nheritParentConfig=../other\"",
            "\"InheritParent\\\n  Config=../other\"",
        ] {
            assert_eq!(key(&format!("BasedOnStyle: {style}\n")), None, "{style}");
        }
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
        let key = |edition: &str| {
            let table = "[workspace.package]\nedition = ";
            write("ws/Cargo.toml", &format!("{table}\"{edition}\"\n"));
            let sources = Sources {
                files: &["rustfmt.toml"],
                nearest: Some(Nearest {
                    name: "Cargo.toml",
                    read: crate::tools::rust::edition_in,
                }),
                ..Sources::default()
            };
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
