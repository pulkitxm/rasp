use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::Context as _;

pub(crate) fn working_folder() -> anyhow::Result<PathBuf> {
    let folder = std::env::current_dir()
        .context("cannot find the current folder; it was removed or cannot be read")?;
    folder.canonicalize().with_context(|| {
        format!(
            "cannot enter the current folder {}; make it and every folder above it readable",
            folder.display()
        )
    })
}

pub(crate) fn named(path: &Path) -> anyhow::Result<PathBuf> {
    let full = working_folder()?.join(path);
    let real = full.ancestors().skip(1).find_map(|folder| {
        let rest = full.strip_prefix(folder).ok()?;
        Some(folder.canonicalize().ok()?.join(rest))
    });
    Ok(real.unwrap_or(full))
}

pub(crate) fn as_written(root: &Path, path: &Path) -> anyhow::Result<PathBuf> {
    let full = working_folder()?.join(path);
    let below_root = full
        .ancestors()
        .skip(1)
        .filter(|folder| folder.canonicalize().is_ok_and(|real| real == root))
        .last()
        .and_then(|folder| full.strip_prefix(folder).ok())
        .map(|rest| root.join(rest));
    Ok(below_root.unwrap_or(full))
}

pub(crate) fn inside(root: &Path, path: PathBuf) -> PathBuf {
    if !path.is_absolute() || path.starts_with(root) {
        return path;
    }
    let below_root = path
        .ancestors()
        .filter_map(|folder| Some((folder.canonicalize().ok()?, folder)))
        .filter(|(real, folder)| real.starts_with(root) && folder.is_dir())
        .last()
        .and_then(|(real, folder)| Some((real, path.strip_prefix(folder).ok()?)));
    match below_root {
        Some((real, rest)) if rest.as_os_str().is_empty() => real,
        Some((real, rest)) => real.join(rest),
        None => path,
    }
}

#[derive(Default)]
pub(crate) struct Canonical {
    dirs: HashMap<PathBuf, PathBuf>,
    last: Option<(PathBuf, PathBuf)>,
}

impl Canonical {
    pub(crate) fn path(&mut self, path: &Path) -> std::io::Result<PathBuf> {
        if crate::look::is_real_file(path) {
            return Ok(path.to_path_buf());
        }
        if std::fs::symlink_metadata(path)?.file_type().is_symlink() {
            return path.canonicalize();
        }
        self.entry(path)
    }

    pub(crate) fn entry(&mut self, path: &Path) -> std::io::Result<PathBuf> {
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return path.canonicalize();
        };
        if parent.as_os_str().is_empty() {
            return Ok(Path::new(".").canonicalize()?.join(name));
        }
        if let Some((last, dir)) = &self.last
            && last.as_os_str() == parent.as_os_str()
        {
            return Ok(dir.join(name));
        }
        let dir = if let Some(dir) = self.dirs.get(parent) {
            dir.clone()
        } else {
            let dir = if cfg!(target_os = "linux") {
                self.path(parent)?
            } else {
                parent.canonicalize()?
            };
            drop(self.dirs.insert(parent.to_path_buf(), dir.clone()));
            dir
        };
        let canonical = dir.join(name);
        self.last = Some((parent.to_path_buf(), dir));
        Ok(canonical)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::Canonical;

    fn assert_matches(paths: &[PathBuf]) {
        let mut canonical = Canonical::default();
        for path in paths {
            assert_eq!(
                canonical.path(path).unwrap(),
                path.canonicalize().unwrap(),
                "{}",
                path.display()
            );
        }
    }

    fn tree() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("a/b")).unwrap();
        std::fs::write(dir.path().join("a/b/one.py"), "").unwrap();
        std::fs::write(dir.path().join("a/two.py"), "").unwrap();
        dir
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn looks_at_each_folder_once() {
        use std::os::unix::fs::symlink;
        let dir = tree();
        let root = dir.path().canonicalize().unwrap();
        symlink(root.join("a"), root.join("link")).unwrap();
        assert_matches(&[
            root.join("link/./b/one.py"),
            root.join("link//b/../b/one.py"),
            root.join("link/b/one.py"),
        ]);
        let mut canonical = Canonical::default();
        let real = canonical.path(&root.join("link/b/one.py")).unwrap();
        std::fs::remove_file(root.join("link")).unwrap();
        std::fs::create_dir_all(root.join("link")).unwrap();
        std::fs::write(root.join("link/new.py"), "").unwrap();
        assert_eq!(real, root.join("a/b/one.py"));
        assert_eq!(
            canonical.path(&root.join("link/new.py")).unwrap(),
            root.join("a/new.py")
        );
    }

    #[test]
    fn matches_canonicalize_for_files_and_dirs() {
        let dir = tree();
        let root = dir.path();
        assert_matches(&[
            root.join("a/b/one.py"),
            root.join("a/./b/one.py"),
            root.join("a/b/../two.py"),
            root.join("a/b"),
            root.join("a/b/.."),
            root.join("a/two.py"),
        ]);
        assert_eq!(
            Canonical::default()
                .path(&root.join("a/missing.py"))
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::NotFound
        );
    }

    #[cfg(unix)]
    #[test]
    fn matches_canonicalize_through_symlinks() {
        let dir = tree();
        let root = dir.path();
        let link = |target: &str, at: &str| {
            std::os::unix::fs::symlink(root.join(target), root.join(at)).unwrap();
        };
        link("a/b", "link");
        link("a/two.py", "a/b/alias.py");
        let paths: Vec<PathBuf> = ["link/one.py", "link", "a/b/alias.py"]
            .iter()
            .map(|path| root.join(path))
            .collect();
        assert_matches(&paths);
    }
}
