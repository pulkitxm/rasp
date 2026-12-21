use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(crate) struct Canonical {
    dirs: HashMap<PathBuf, PathBuf>,
}

impl Canonical {
    pub(crate) fn path(&mut self, path: &Path) -> std::io::Result<PathBuf> {
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return path.canonicalize();
        };
        if parent.as_os_str().is_empty()
            || std::fs::symlink_metadata(path)?.file_type().is_symlink()
        {
            return path.canonicalize();
        }
        if let Some(dir) = self.dirs.get(parent) {
            return Ok(dir.join(name));
        }
        let dir = parent.canonicalize()?;
        let canonical = dir.join(name);
        drop(self.dirs.insert(parent.to_path_buf(), dir));
        Ok(canonical)
    }
}

#[cfg(test)]
mod tests {
    use super::Canonical;

    #[test]
    fn matches_canonicalize_for_files_dirs_and_symlinks() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("a/b")).unwrap();
        std::fs::write(root.join("a/b/one.py"), "").unwrap();
        std::fs::write(root.join("a/two.py"), "").unwrap();
        let mut paths = vec![
            root.join("a/b/one.py"),
            root.join("a/./b/one.py"),
            root.join("a/b/../two.py"),
            root.join("a/b"),
            root.join("a/b/.."),
            root.join("a/two.py"),
        ];
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.join("a/b"), root.join("link")).unwrap();
            std::os::unix::fs::symlink(root.join("a/two.py"), root.join("a/b/alias.py")).unwrap();
            paths.push(root.join("link/one.py"));
            paths.push(root.join("link"));
            paths.push(root.join("a/b/alias.py"));
        }
        let mut canonical = Canonical::default();
        for path in &paths {
            assert_eq!(
                canonical.path(path).unwrap(),
                path.canonicalize().unwrap(),
                "{}",
                path.display()
            );
        }
        assert_eq!(
            canonical.path(&root.join("a/missing.py")).unwrap_err().kind(),
            std::io::ErrorKind::NotFound
        );
    }
}
