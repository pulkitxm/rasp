use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::{Context as _, Result};
use rayon::prelude::*;
use sha2::{Digest as _, Sha256};

use super::Loaded;
use super::config::Step;
use super::graph::Node;
use crate::cache::{FileState, ResultCache};
use crate::output::hex;

type Kind = &'static [&'static str];
type Listed = Arc<[(String, PathBuf)]>;

const DIGESTS: &str = "digests";

const READ_TOGETHER: [Kind; 4] = [
    &[".tf", ".tofu", ".tf.json", ".tofu.json", ".tfvars", ".hcl"],
    &[".proto", "buf.yaml", "buf.mod", "buf.work.yaml"],
    &[".sh", ".bash", ".ksh", ".dash", ".bats"],
    &[
        ".c", ".h", ".cc", ".hh", ".cpp", ".hpp", ".cxx", ".hxx", ".c++", ".h++", ".inl", ".ipp",
        ".tpp",
    ],
];

const SCRIPTS_AND_PAGES: [&str; 11] = [
    "js", "cjs", "mjs", "jsx", "ts", "cts", "mts", "tsx", "md", "mdx", "markdown",
];

const SCRIPTS_WITH_SETTINGS: [&str; 4] = [
    ".prettierrc.",
    "prettier.config.",
    "oxlint.config.",
    "oxfmt.config.",
];

fn may_hold_settings(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let extension = path.extension().unwrap_or_default();
    !SCRIPTS_AND_PAGES.iter().any(|other| extension == *other)
        || SCRIPTS_WITH_SETTINGS
            .iter()
            .any(|start| name.starts_with(start))
}

#[derive(Debug, Default)]
struct Seen {
    files: Option<Listed>,
    together: HashMap<Vec<Kind>, String>,
    folders: HashMap<PathBuf, String>,
}

#[derive(Debug)]
pub(super) struct Around {
    top: PathBuf,
    results: ResultCache,
    seen: Mutex<Seen>,
}

impl Around {
    pub(super) fn new(root: &Path) -> Self {
        let repository = root.ancestors().find(|dir| dir.join(".git").exists());
        Self {
            top: repository.unwrap_or(root).to_path_buf(),
            results: ResultCache::open(root, DIGESTS, 0),
            seen: Mutex::default(),
        }
    }

    fn seen<T>(&self, look: impl FnOnce(&mut Seen) -> T) -> T {
        look(&mut self.seen.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub(super) fn forget(&self) {
        self.seen(|seen| *seen = Seen::default());
    }

    fn files(&self) -> Listed {
        self.seen(|seen| {
            let files = seen
                .files
                .get_or_insert_with(|| super::cache::all_inputs(&self.top).into());
            Arc::clone(files)
        })
    }

    fn digest(&self, path: &Path, name: &str) -> std::io::Result<String> {
        let meta = path.symlink_metadata()?;
        let is_kept = self.results.enabled() && !meta.is_symlink();
        let known = is_kept.then(|| {
            self.results
                .get_or_compute_known(path, name, &FileState::of(path, &meta), |bytes| {
                    Some(hex(&Sha256::digest(bytes?)))
                })
        });
        known
            .flatten()
            .map_or_else(|| super::cache::digest(path), Ok)
    }

    fn together(&self, kinds: Vec<Kind>) -> Result<String> {
        if let Some(known) = self.seen(|seen| seen.together.get(&kinds).cloned()) {
            return Ok(known);
        }
        let files = self.files();
        let read = files
            .par_iter()
            .filter(|(name, _)| kinds.iter().any(|kind| is_of(name, kind)))
            .filter_map(|(name, path)| readable(path, self.digest(path, name), name).transpose())
            .collect::<Result<Vec<_>>>()?;
        drop(self.results.save());
        let hash = hash_of(read);
        drop(self.seen(|seen| seen.together.insert(kinds, hash.clone())));
        Ok(hash)
    }

    fn settings_in(&self, folder: &Path) -> Result<String> {
        if let Some(known) = self.seen(|seen| seen.folders.get(folder).cloned()) {
            return Ok(known);
        }
        let files = ignore::WalkBuilder::new(folder)
            .hidden(false)
            .ignore(false)
            .max_depth(Some(1))
            .build()
            .filter_map(Result::ok)
            .filter(|entry| entry.file_type().is_some_and(|kind| !kind.is_dir()))
            .map(ignore::DirEntry::into_path)
            .filter(|path| may_hold_settings(path) && path.is_file());
        let hash = self.read(files.collect())?;
        drop(self.seen(|seen| seen.folders.insert(folder.to_path_buf(), hash.clone())));
        Ok(hash)
    }

    fn read(&self, mut files: Vec<PathBuf>) -> Result<String> {
        files.sort();
        let names: Vec<(String, PathBuf)> = files
            .into_iter()
            .map(|path| (crate::engine::relative(&self.top, &path), path))
            .collect();
        let read = names
            .iter()
            .filter_map(|(name, path)| readable(path, super::cache::digest(path), name).transpose())
            .collect::<Result<Vec<_>>>()?;
        Ok(hash_of(read))
    }

    fn above(&self, dir: &Path, root: &Path, config: &str) -> Result<Vec<String>> {
        let mut configs = Vec::new();
        if let Ok(config) = config.parse::<toml::Table>() {
            for (_, value) in config.iter().filter(|(name, _)| *name != "tasks") {
                named(value, root, &mut configs);
            }
        }
        let folders = dir.ancestors().skip(1);
        std::iter::once(self.read(configs))
            .chain(
                folders
                    .take_while(|folder| folder.starts_with(&self.top))
                    .map(|folder| self.settings_in(folder)),
            )
            .collect()
    }
}

fn is_of(name: &str, kind: Kind) -> bool {
    kind.iter().any(|end| name.ends_with(end))
}

fn readable<'a>(
    path: &Path,
    digest: std::io::Result<String>,
    name: &'a str,
) -> Result<Option<(&'a str, String)>> {
    match digest {
        Ok(digest) => Ok(Some((name, digest))),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(anyhow::Error::new(error))
            .with_context(|| format!("cannot read {}", path.display())),
    }
}

fn hash_of(read: Vec<(&str, String)>) -> String {
    let mut hasher = Sha256::new();
    for (name, digest) in read {
        hasher.update(name.as_bytes());
        hasher.update([0]);
        hasher.update(digest.as_bytes());
        hasher.update([0]);
    }
    hex(&hasher.finalize())
}

fn applies(node: &Node, top: &Path) -> bool {
    node.spec.step.is_some()
        && node.spec.run.is_none()
        && node.spec.inputs.is_none()
        && node.dir != top
        && node.dir.starts_with(top)
}

pub(super) fn of(node: &Node, loaded: &Loaded, files: &[String]) -> Result<Vec<String>> {
    let around = &loaded.around;
    if !applies(node, &around.top) {
        return Ok(Vec::new());
    }
    let mut found = around.above(&node.dir, &loaded.root, &loaded.config_text)?;
    let kinds: Vec<Kind> = READ_TOGETHER
        .into_iter()
        .filter(|kind| node.spec.step == Some(Step::Lint) && files.iter().any(|f| is_of(f, kind)))
        .collect();
    if !kinds.is_empty() {
        found.push(around.together(kinds)?);
    }
    Ok(found)
}

fn named(value: &toml::Value, root: &Path, files: &mut Vec<PathBuf>) {
    match value {
        toml::Value::String(name) => {
            files.extend(Some(root.join(name)).filter(|path| path.is_file()));
        }
        toml::Value::Array(values) => {
            for value in values {
                named(value, root, files);
            }
        }
        toml::Value::Table(values) => {
            for value in values.values() {
                named(value, root, files);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use super::{Around, READ_TOGETHER, hash_of};
    use crate::cache::{FileState, ResultCache};

    fn around(folder: &Path, store: &Path) -> Around {
        Around {
            results: ResultCache::at(store.to_path_buf(), 0),
            ..Around::new(folder)
        }
    }

    fn wait_until_settled(path: &Path) -> FileState {
        loop {
            let state = FileState::of(path, &std::fs::metadata(path).unwrap());
            if state.stamp.known() {
                return state;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn hash(around: &Around) -> String {
        around.together(READ_TOGETHER.to_vec()).unwrap()
    }

    #[test]
    fn a_file_that_did_not_change_is_not_read_again_by_a_later_run() {
        let folder = tempfile::tempdir().unwrap();
        let store = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.sh");
        std::fs::write(&file, "echo a\n").unwrap();
        let state = wait_until_settled(&file);
        let first = around(folder.path(), store.path());
        let kept = first
            .results
            .get_or_compute_known(&file, "a.sh", &state, |_| Some("kept".to_owned()));
        assert_eq!(kept.as_deref(), Some("kept"));
        first.results.save().unwrap();
        let later = hash(&around(folder.path(), store.path()));
        let unread = hash_of(vec![("a.sh", "kept".to_owned())]);
        assert_eq!(later, unread, "the file was read again");
        std::fs::write(&file, "echo b\n").unwrap();
        assert_ne!(hash(&around(folder.path(), store.path())), unread);
    }

    #[test]
    fn tasks_that_start_together_look_into_the_repository_once() {
        let folder = tempfile::tempdir().unwrap();
        let store = tempfile::tempdir().unwrap();
        let write = |name: &str| std::fs::write(folder.path().join(name), "a").unwrap();
        write("a.sh");
        write("a.tf");
        write("ruff.toml");
        let around = around(folder.path(), store.path());
        let settings = around.settings_in(folder.path()).unwrap();
        let [terraform, _, shell, _] = READ_TOGETHER;
        let first = around.together(vec![shell]).unwrap();
        write("b.sh");
        write("b.tf");
        write("rasp.toml");
        let a = &["a.sh".to_owned(), "a.tf".to_owned()];
        let names = |around: &Around| {
            let files = around.files();
            let names = files.iter().map(|(name, _)| name.clone());
            names
                .filter(|name| READ_TOGETHER.iter().any(|kind| super::is_of(name, kind)))
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&around), a);
        let both = around.together(vec![terraform, shell]).unwrap();
        assert_eq!(around.together(vec![shell]).unwrap(), first);
        assert_eq!(around.settings_in(folder.path()).unwrap(), settings);
        around.forget();
        assert_eq!(names(&around), ["a.sh", "a.tf", "b.sh", "b.tf"]);
        assert_ne!(around.together(vec![shell]).unwrap(), first);
        assert_ne!(around.together(vec![terraform, shell]).unwrap(), both);
        assert_ne!(around.settings_in(folder.path()).unwrap(), settings);
    }

    #[test]
    fn a_kept_digest_ends_with_every_change_of_a_file() {
        let folder = tempfile::tempdir().unwrap();
        let store = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.tf");
        std::fs::write(&file, "a = 1\n").unwrap();
        let time = std::fs::metadata(&file).unwrap().modified().unwrap();
        _ = wait_until_settled(&file);
        let hash = || hash(&around(folder.path(), store.path()));
        let first = hash();
        assert_eq!(hash(), first, "nothing changed");
        std::fs::write(&file, "a = 2\n").unwrap();
        if cfg!(unix) {
            let opened = std::fs::File::options().write(true).open(&file).unwrap();
            opened.set_modified(time).unwrap();
        }
        assert_ne!(hash(), first, "the same length and time, other content");
        std::fs::write(&file, "a = 1\n").unwrap();
        assert_eq!(hash(), first, "the old content");
        std::fs::rename(&file, folder.path().join("b.tf")).unwrap();
        assert_ne!(hash(), first, "another name");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_read_every_time() {
        let folder = tempfile::tempdir().unwrap();
        let store = tempfile::tempdir().unwrap();
        let (file, link) = (folder.path().join("a.txt"), folder.path().join("a.sh"));
        std::fs::write(&file, "echo a\n").unwrap();
        std::os::unix::fs::symlink("a.txt", &link).unwrap();
        let hash = || hash(&around(folder.path(), store.path()));
        let first = hash();
        std::fs::write(&file, "echo b\n").unwrap();
        let second = hash();
        assert_ne!(second, first, "the file behind the link changed");
        std::fs::remove_file(&link).unwrap();
        std::os::unix::fs::symlink("b.txt", &link).unwrap();
        assert_ne!(hash(), second, "the link leads nowhere");
    }
}
