use std::collections::{BTreeMap, HashMap};
use std::io::{ErrorKind, Read as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::{Context as _, Result};
use rayon::prelude::*;
use sha2::{Digest as _, Sha256};
use twox_hash::XxHash3_128;

use super::Hashed;
use super::cache::{Cache, Content, Found};
use super::config::Step;
use crate::cache::{FileState, ResultCache};
use crate::output::hex;

pub(super) type Kind = &'static [&'static str];

const DIGESTS: &str = "digests";
const TOOLS: &str = concat!("tools-", env!("CARGO_PKG_VERSION"));

const TERRAFORM: Kind = &[".tf", ".tofu", ".tf.json", ".tofu.json", ".tfvars", ".hcl"];
const PROTO: Kind = &[".proto", "buf.yaml", "buf.mod", "buf.work.yaml"];
const SHELL: Kind = &[".sh", ".bash", ".ksh", ".dash", ".bats"];
const C: Kind = &[
    ".c", ".h", ".cc", ".hh", ".cpp", ".hpp", ".cxx", ".hxx", ".c++", ".h++", ".inl", ".ipp",
    ".tpp",
];
const SCRIPTS: Kind = &[
    ".js", ".cjs", ".mjs", ".jsx", ".ts", ".cts", ".mts", ".tsx", ".vue", ".svelte", ".astro",
];
const JVM: Kind = &[".java", ".kt", ".kts"];
const PYTHON: Kind = &[".py", ".pyi", ".ipynb"];
const PAGES: Kind = &[".md", ".mdx", ".markdown", ".html", ".htm"];
const SETTINGS_OF_PYTHON: Kind = &[".toml"];

const READ_TOGETHER: [(Kind, &[Kind]); 14] = [
    (TERRAFORM, &[TERRAFORM]),
    (PROTO, &[PROTO]),
    (SHELL, &[SHELL]),
    (C, &[C]),
    (
        &[".rs"],
        &[&[".rs", "Cargo.toml", "Cargo.lock", "clippy.toml"]],
    ),
    (&[".go"], &[&[".go", "go.mod", "go.sum", "go.work"]]),
    (SCRIPTS, &[SCRIPTS, &[".json", ".jsonc"]]),
    (JVM, &[JVM, &[".gradle", ".xml", ".properties", ".toml"]]),
    (&[".rb", ".rake", ".gemspec"], &[&[".yml", ".yaml"]]),
    (&[".php"], &[&[".php", ".toml", "composer.json"]]),
    (&[".dart"], &[&[".dart", ".yaml"]]),
    (&[".swift"], &[&[".yml", ".yaml"]]),
    (PYTHON, &[SETTINGS_OF_PYTHON]),
    (PAGES, &[PAGES, NAMES_OF_ALL]),
];

const CHECKED_ONE_BY_ONE: [&str; 4] = [".py", ".pyi", ".ipynb", ".json"];
const NAMES_OF_PYTHON: Kind = &[".py", ".pyi"];
const NAMES_OF_ALL: Kind = &[""];
const ONLY_NAMES: [Kind; 2] = [NAMES_OF_PYTHON, NAMES_OF_ALL];
const SETTINGS_OF_PRETTIER: Kind = &[
    ".json",
    ".json5",
    ".yaml",
    ".yml",
    ".toml",
    "prettierrc",
    "index.js",
    "index.cjs",
    "index.mjs",
    "prettier.js",
    "prettier.cjs",
    "prettier.mjs",
    "config.js",
    "config.cjs",
    "config.mjs",
    "config.ts",
];
pub(super) const SCHEMAS: Kind = &[".json", ".yaml", ".yml"];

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
    files: Option<Arc<Found>>,
    together: HashMap<Vec<Kind>, String>,
    folders: HashMap<PathBuf, String>,
}

fn digest_in_pieces(path: &Path) -> std::io::Result<String> {
    const PIECE: usize = 256 * 1024;
    let mut file = std::fs::File::open(path)?;
    let mut piece = vec![0; PIECE];
    let mut hasher = XxHash3_128::new();
    loop {
        match file.read(&mut piece) {
            Ok(0) => return Ok(format!("{:032x}", hasher.finish_128())),
            Ok(length) => hasher.write(piece.get(..length).unwrap_or_default()),
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}

type Digests = BTreeMap<String, String>;

#[derive(Debug, Default)]
struct KeptTools {
    before: Digests,
    used: Digests,
    is_new: bool,
}

#[derive(Debug)]
pub(super) struct Around {
    top: PathBuf,
    results: ResultCache,
    cache: PathBuf,
    tools: Option<Mutex<KeptTools>>,
    seen: Mutex<Seen>,
}

impl Around {
    pub(super) fn new(root: &Path) -> Self {
        let repository = root.ancestors().find(|dir| dir.join(".git").exists());
        let cache = Cache::new(root).dir;
        let tools = (!crate::cache::disabled()).then(|| {
            let text = crate::cache::read_shared(&cache.join(TOOLS)).unwrap_or_default();
            Mutex::new(KeptTools {
                before: serde_json::from_str(&text).unwrap_or_default(),
                ..KeptTools::default()
            })
        });
        Self {
            top: repository.unwrap_or(root).to_path_buf(),
            results: ResultCache::open(root, DIGESTS, 0),
            cache,
            tools,
            seen: Mutex::default(),
        }
    }

    fn seen<T>(&self, look: impl FnOnce(&mut Seen) -> T) -> T {
        look(&mut self.seen.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub(super) fn starts_at(&self, folder: &Path) -> bool {
        self.top == folder
    }

    pub(super) fn forget(&self) {
        self.seen(|seen| *seen = Seen::default());
    }

    fn files(&self) -> Result<Arc<Found>> {
        self.seen(|seen| {
            if let Some(files) = &seen.files {
                return Ok(Arc::clone(files));
            }
            let files = Arc::new(super::cache::all_inputs(&self.top)?);
            seen.files = Some(Arc::clone(&files));
            Ok(files)
        })
    }

    fn tools<T>(&self, look: impl FnOnce(&mut KeptTools) -> T) -> Option<T> {
        let tools = self.tools.as_ref()?;
        Some(look(
            &mut tools.lock().unwrap_or_else(PoisonError::into_inner),
        ))
    }

    pub(super) fn keep_tools(&self) {
        _ = self.tools(|tools| {
            if tools.is_new
                && self.cache.join("runs").is_dir()
                && let Ok(text) = serde_json::to_vec(&tools.used)
            {
                let file = self.cache.join(TOOLS);
                tools.is_new = crate::cache::write_shared(&self.cache, &file, &text).is_err();
            }
        });
    }

    pub(super) fn digest_of_a_tool(&self, path: &Path) -> std::io::Result<String> {
        let stamp = crate::cache::fingerprint(path);
        let name = stamp.map(|stamp| format!("{stamp:016x} {}", path.display()));
        let kept = name.as_ref().and_then(|name| {
            self.tools(|tools| {
                let digest = tools.before.get(name)?.clone();
                drop(tools.used.insert(name.clone(), digest.clone()));
                Some(digest)
            })
        });
        if let Some(digest) = kept.flatten() {
            return Ok(digest);
        }
        let digest = digest_in_pieces(path)?;
        if let Some(name) = name {
            _ = self.tools(|tools| {
                drop(tools.used.insert(name, digest.clone()));
                tools.is_new = true;
            });
        }
        Ok(digest)
    }

    fn digest(&self, path: &Path, name: &str) -> std::io::Result<String> {
        let meta = path.symlink_metadata()?;
        let is_kept = self.results.enabled() && meta.is_file();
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
        let files = self.files()?;
        let wanted = |(name, _): &&(String, PathBuf)| kinds.iter().any(|kind| is_of(name, kind));
        let digested = |(name, path): &'_ (String, PathBuf)| {
            let digest = readable(path, self.digest(path, name), name);
            digest.map(|read| read.map(|(_, digest)| (name.clone(), digest)))
        };
        let read: Vec<(String, String)> = if rasp_write::has_workers() {
            let files = files.files.par_iter().filter(wanted);
            files
                .filter_map(|file| digested(file).transpose())
                .collect::<Result<_>>()?
        } else {
            let files = files.files.iter().filter(wanted);
            files
                .filter_map(|file| digested(file).transpose())
                .collect::<Result<_>>()?
        };
        drop(self.results.save());
        let hash = hash_of(&read);
        drop(self.seen(|seen| seen.together.insert(kinds, hash.clone())));
        Ok(hash)
    }

    fn hashed(&self, kinds: &[Kind]) -> Hashed {
        let ends = kinds.iter().copied().flatten();
        Hashed {
            dir: self.top.clone(),
            inputs: ends.map(|end| format!("**/*{end}")).collect(),
            outputs: Vec::new(),
            takes_ignored: false,
        }
    }

    pub(super) fn beside(&self, kinds: &[Kind], hashes: &mut super::Hashes) -> Result<Vec<String>> {
        let mut parts = Vec::new();
        for kind in kinds.iter().filter(|kind| ONLY_NAMES.contains(kind)) {
            let files = self.files()?;
            let names = files.files.iter().map(|(name, _)| name);
            let names = names.filter(|name| is_of(name, kind));
            parts.push(names.fold(String::new(), |all, name| all + name + "\n"));
        }
        let Some((wanted, kinds)) = self.wanted(kinds) else {
            return Ok(parts);
        };
        if let Some(known) = hashes.get(&wanted) {
            parts.push(known.hash.clone());
            return Ok(parts);
        }
        let mut content = Content::of_kinds(&*self.files()?, |name| {
            kinds.iter().any(|kind| is_of(name, kind))
        });
        content.hash = self.together(kinds)?;
        parts.push(content.hash.clone());
        drop(hashes.insert(wanted, Arc::new(content)));
        Ok(parts)
    }

    pub(super) fn wanted(&self, kinds: &[Kind]) -> Option<(Hashed, Vec<Kind>)> {
        let kinds: Vec<Kind> = kinds
            .iter()
            .copied()
            .filter(|kind| !ONLY_NAMES.contains(kind))
            .collect();
        (!kinds.is_empty()).then(|| (self.hashed(&kinds), kinds))
    }

    pub(super) fn settings_in(&self, folder: &Path) -> Result<String> {
        if let Some(known) = self.seen(|seen| seen.folders.get(folder).cloned()) {
            return Ok(known);
        }
        let files = super::cache::files_in(folder)?;
        let files = files.into_iter().filter(|path| may_hold_settings(path));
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
            .map(|read| read.map(|(name, digest)| (name.to_owned(), digest)))
            .collect::<Result<Vec<_>>>()?;
        Ok(hash_of(&read))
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

fn hash_of(read: &[(String, String)]) -> String {
    let mut hasher = Sha256::new();
    for (name, digest) in read {
        hasher.update(name.as_bytes());
        hasher.update([0]);
        hasher.update(digest.as_bytes());
        hasher.update([0]);
    }
    hex(&hasher.finalize())
}

pub(super) fn may_hold_settings_of(path: &Path, step: Step, files: &[String]) -> bool {
    !reads_settings_alone(step, files) || may_hold_settings(path)
}

pub(super) fn reads_settings_alone(step: Step, files: &[String]) -> bool {
    step == Step::Fmt || step == Step::Lint && kinds_beside(files).is_some()
}

pub(super) fn kinds_beside(files: &[String]) -> Option<Vec<Kind>> {
    let known = [TERRAFORM, PROTO, &CHECKED_ONE_BY_ONE];
    if !files
        .iter()
        .all(|file| known.iter().any(|kind| is_of(file, kind)))
    {
        return None;
    }
    let kinds = [
        (TERRAFORM, TERRAFORM),
        (PROTO, PROTO),
        (NAMES_OF_PYTHON, NAMES_OF_PYTHON),
        (PYTHON, SETTINGS_OF_PYTHON),
    ];
    let has_any = |(kind, _): &(Kind, Kind)| files.iter().any(|file| is_of(file, kind));
    Some(
        kinds
            .into_iter()
            .filter(has_any)
            .map(|(_, read)| read)
            .collect(),
    )
}

pub(super) fn settings_of_formatters(files: &[String]) -> Vec<Kind> {
    let has_any = |kind: Kind| files.iter().any(|file| is_of(file, kind));
    let mut kinds = Vec::new();
    if has_any(PYTHON) {
        kinds.push(SETTINGS_OF_PYTHON);
    }
    if has_any(SCRIPTS) || has_any(&["package.json"]) {
        kinds.push(SETTINGS_OF_PRETTIER);
    }
    kinds
}

pub(super) fn kinds_read_together(files: &[String]) -> Vec<Kind> {
    let mut kinds: Vec<Kind> = READ_TOGETHER
        .iter()
        .filter(|(kind, _)| files.iter().any(|file| is_of(file, kind)))
        .flat_map(|(_, read)| *read)
        .copied()
        .collect();
    kinds.sort_unstable();
    kinds.dedup();
    kinds
}

pub(super) fn named_in(config: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let parsed = rasp_write::own_text(config).and_then(|text| text.parse::<toml::Table>().ok());
    if let Some((table, root)) = parsed.zip(config.parent()) {
        for (_, value) in table.iter().filter(|(name, _)| *name != "tasks") {
            named(value, root, &mut found);
        }
    }
    found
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

    use super::{Around, C, PROTO, SHELL, TERRAFORM, hash_of};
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
        around.together(vec![TERRAFORM, PROTO, SHELL, C]).unwrap()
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
        let unread = hash_of(&[("a.sh".to_owned(), "kept".to_owned())]);
        assert_eq!(later, unread, "the file was read again");
        std::fs::write(&file, "echo b\n").unwrap();
        assert_ne!(hash(&around(folder.path(), store.path())), unread);
    }

    #[test]
    fn the_tools_of_the_last_run_are_kept_in_one_file_and_nowhere_else() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        let cache = root.join(".rasp/cache");
        std::fs::create_dir_all(cache.join("runs")).unwrap();
        let tool = |name: &str| {
            let path = root.join(name);
            std::fs::write(&path, name).unwrap();
            _ = wait_until_settled(&path);
            path
        };
        let [brewer, grinder, kettle] = ["brewer", "grinder", "kettle"].map(tool);
        let digests = |tools: &[&Path]| {
            let around = Around::new(root);
            let digests = tools.iter().map(|tool| around.digest_of_a_tool(tool));
            let digests: Vec<String> = digests.map(Result::unwrap).collect();
            around.keep_tools();
            digests
        };
        let kept = || std::fs::read_to_string(cache.join(super::TOOLS)).unwrap();
        let first = digests(&[&brewer, &grinder]);
        let marked = kept().replace(&first[0], "kept");
        std::fs::write(cache.join(super::TOOLS), marked).unwrap();
        assert_eq!(digests(&[&brewer]), ["kept"], "it was read again");
        assert!(kept().contains("grinder"), "nothing new, nothing written");
        drop(digests(&[&brewer, &kettle]));
        assert!(kept().contains("brewer") && kept().contains("kettle"));
        assert!(!kept().contains("grinder"), "only what the run used");
        let names = |folder: &Path| {
            let entries = std::fs::read_dir(folder).unwrap();
            let mut names: Vec<_> = entries.map(|entry| entry.unwrap().file_name()).collect();
            names.sort();
            names
        };
        assert_eq!(names(&root.join(".rasp")), ["cache"]);
        assert_eq!(names(&cache), ["runs", super::TOOLS]);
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
        let (terraform, shell) = (TERRAFORM, SHELL);
        let first = around.together(vec![shell]).unwrap();
        write("b.sh");
        write("b.tf");
        write("rasp.toml");
        let a = &["a.sh".to_owned(), "a.tf".to_owned()];
        let names = |around: &Around| {
            let files = around.files().unwrap();
            let names = files.files.iter().map(|(name, _)| name.clone());
            names
                .filter(|name| {
                    [TERRAFORM, SHELL]
                        .iter()
                        .any(|kind| super::is_of(name, kind))
                })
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
