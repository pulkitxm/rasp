use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::UNIX_EPOCH;

use twox_hash::XxHash3_128;

type Stamp = Option<(u64, u128)>;

#[derive(Clone)]
enum Listing {
    Absent,
    Hidden,
    Names(Arc<HashSet<String>>),
}

#[derive(Default)]
pub(super) struct Stamps {
    files: Mutex<HashMap<PathBuf, Stamp>>,
    folders: Mutex<HashMap<PathBuf, Listing>>,
}

fn known<T: Clone>(
    memo: &Mutex<HashMap<PathBuf, T>>,
    path: &Path,
    read: impl FnOnce(&Path) -> T,
) -> T {
    let find = || {
        memo.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(path)
            .cloned()
    };
    find().unwrap_or_else(|| {
        let value = read(path);
        memo.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(path.to_path_buf())
            .or_insert(value)
            .clone()
    })
}

fn folded(name: &std::ffi::OsStr) -> String {
    name.to_string_lossy().to_lowercase()
}

impl Stamps {
    fn stamp(&self, path: &Path) -> Stamp {
        known(&self.files, path, |path| {
            let meta = std::fs::metadata(path).ok()?;
            let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
            Some((meta.len(), modified.as_nanos()))
        })
    }

    fn listing(&self, folder: &Path) -> Listing {
        known(&self.folders, folder, |folder| {
            let entries = match std::fs::read_dir(folder) {
                Ok(entries) => entries,
                Err(error)
                    if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) =>
                {
                    return Listing::Absent;
                }
                Err(_) => return Listing::Hidden,
            };
            let names = entries.map(|entry| Ok(folded(&entry?.file_name())));
            names
                .collect::<std::io::Result<_>>()
                .map_or(Listing::Hidden, |names| Listing::Names(Arc::new(names)))
        })
    }

    pub(super) fn digest(&self, deps: &[PathBuf], bases: &[PathBuf], missing: &[String]) -> String {
        let mut hasher = XxHash3_128::new();
        for path in deps.iter().chain(bases) {
            write_stamp(&mut hasher, self.stamp(path));
        }
        let mut wanted: BTreeMap<&Path, Vec<(String, &std::ffi::OsStr)>> = BTreeMap::new();
        let below = deps
            .iter()
            .flat_map(|dep| bases.iter().filter_map(|base| dep.strip_prefix(base).ok()));
        for file in below.chain(missing.iter().map(Path::new)) {
            if let Some((folder, name)) = file.parent().zip(file.file_name()) {
                wanted.entry(folder).or_default().push((folded(name), name));
            }
        }
        for (folder, mut files) in wanted {
            files.sort_unstable();
            files.dedup();
            for base in bases {
                let folder = base.join(folder);
                let listing = self.listing(&folder);
                let listed = |name: &String| match &listing {
                    Listing::Absent => false,
                    Listing::Hidden => true,
                    Listing::Names(names) => names.contains(name),
                };
                for (_, name) in files.iter().filter(|(folded, _)| listed(folded)) {
                    let path = folder.join(name);
                    if let Some(stamp) = self.stamp(&path) {
                        hasher.write(path.as_os_str().as_encoded_bytes());
                        write_stamp(&mut hasher, Some(stamp));
                    }
                }
            }
        }
        format!("{:x}", hasher.finish_128())
    }
}

fn write_stamp(hasher: &mut XxHash3_128, stamp: Stamp) {
    match stamp {
        Some((len, modified)) => {
            hasher.write(&[1]);
            hasher.write(&len.to_le_bytes());
            hasher.write(&modified.to_le_bytes());
        }
        None => hasher.write(&[0]),
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::Stamps;

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn every_change_that_could_pick_another_header_changes_the_digest() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let bases: Vec<PathBuf> = ["first", "second", "second/sub", "absent"]
            .iter()
            .map(|name| root.join(name))
            .collect();
        let deps = [root.join("second/sub/a.h"), root.join("second/b.h")];
        for dep in &deps {
            write(dep, "int a;\n");
        }
        std::fs::create_dir_all(root.join("first")).unwrap();
        let missing = ["gone/c.h".to_owned()];
        let digest = || Stamps::default().digest(&deps, &bases, &missing);
        let before = digest();
        assert_eq!(before, digest());
        write(&root.join("first/unrelated.h"), "");
        let settled = digest();
        for shadow in [
            "first/a.h",
            "first/sub/a.h",
            "first/b.h",
            "second/a.h",
            "absent/b.h",
            "second/sub/gone/c.h",
        ] {
            let path = root.join(shadow);
            write(&path, "int b;\n");
            assert_ne!(digest(), settled, "{shadow}");
            std::fs::remove_file(&path).unwrap();
        }
        write(&deps[1], "int longer;\n");
        assert_ne!(digest(), settled);
    }
}
