pub(crate) mod by;
pub(crate) mod no_linter;

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use rustc_hash::FxHashSet;

use crate::canonical::Canonical;
use crate::style::plural;

const SHOWN: usize = 3;

static FOLDERS: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
static READ: Mutex<Read> = Mutex::new(Read {
    folders: BTreeSet::new(),
    unresolved: Vec::new(),
});
static NAMED_READ: LazyLock<Mutex<FxHashSet<PathBuf>>> = LazyLock::new(Mutex::default);
static PYTHON: Mutex<BTreeMap<PathBuf, BTreeSet<PathBuf>>> = Mutex::new(BTreeMap::new());
static OF_LINT: Mutex<Option<BTreeSet<PathBuf>>> = Mutex::new(None);

#[derive(Default)]
struct Read {
    folders: BTreeSet<PathBuf>,
    unresolved: Vec<PathBuf>,
}

impl Read {
    fn folders(&mut self) -> &mut BTreeSet<PathBuf> {
        let unresolved = std::mem::take(&mut self.unresolved);
        self.folders
            .extend(unresolved.iter().map(|folder| canonical(folder)));
        &mut self.folders
    }
}

fn read() -> MutexGuard<'static, Read> {
    READ.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn add(folder: &Path) {
    if folder.file_name().is_some_and(|name| name != ".git") {
        _ = FOLDERS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(folder.to_path_buf());
    }
}

#[cfg(unix)]
pub(crate) fn folders() -> Vec<PathBuf> {
    FOLDERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .cloned()
        .collect()
}

pub(crate) fn read_by_ruff(files: &[PathBuf], named: &[OsString]) {
    let cwd = std::env::current_dir().unwrap_or_default();
    let last_parts: FxHashSet<&OsStr> = named
        .iter()
        .filter_map(|arg| Path::new(arg).file_name())
        .collect();
    let mut known = Canonical::default();
    let mut canonical = |path: &Path| canonical_by(&mut known, path);
    let named: FxHashSet<PathBuf> = named.iter().map(|arg| canonical(&cwd.join(arg))).collect();
    let mut own = Vec::new();
    let mut folders = Vec::new();
    let mut last = None;
    for path in files {
        if path
            .file_name()
            .is_some_and(|name| last_parts.contains(name))
        {
            let real = canonical(path);
            let is_named = named.contains(&real);
            own.push(real);
            if is_named {
                continue;
            }
        }
        if let Some(folder) = path.parent()
            && last.replace(folder) != Some(folder)
        {
            folders.push(plain(folder));
        }
    }
    read().folders.extend(folders);
    insert_named(own);
}

fn canonical(path: &Path) -> PathBuf {
    plain(&path.canonicalize().unwrap_or_else(|_| path.to_path_buf()))
}

fn canonical_by(known: &mut Canonical, path: &Path) -> PathBuf {
    plain(&known.path(path).unwrap_or_else(|_| path.to_path_buf()))
}

fn plain(path: &Path) -> PathBuf {
    dunce::simplified(path).to_path_buf()
}

fn insert(places: &Mutex<BTreeSet<PathBuf>>, new: impl IntoIterator<Item = PathBuf>) {
    places
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .extend(new);
}

fn insert_named(files: impl IntoIterator<Item = PathBuf>) {
    NAMED_READ
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .extend(files);
}

pub(crate) fn was_read(file: &Path) -> bool {
    NAMED_READ
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .contains(dunce::simplified(file))
}

pub(crate) fn any_was_read() -> bool {
    let read = read();
    let any = !(read.folders.is_empty() && read.unresolved.is_empty());
    drop(read);
    any || !NAMED_READ
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_empty()
}

pub(crate) fn holds_read(folder: &Path) -> bool {
    let folder = dunce::simplified(folder);
    read()
        .folders()
        .range(folder.to_path_buf()..)
        .next()
        .is_some_and(|next| next.starts_with(folder))
}

pub(crate) fn linted_by_ruff() {
    let [folders, files] = crate::python::places_read();
    read().unresolved.extend(folders);
    let mut known = Canonical::default();
    insert_named(files.iter().map(|file| canonical_by(&mut known, file)));
}

const fn is_left_out_name(name: &[u8]) -> bool {
    matches!(
        name,
        b".bzr"
            | b".direnv"
            | b".eggs"
            | b".git-rewrite"
            | b".hg"
            | b".ipynb_checkpoints"
            | b".mypy_cache"
            | b".nox"
            | b".pants.d"
            | b".pyenv"
            | b".pytest_cache"
            | b".pytype"
            | b".ruff_cache"
            | b".svn"
            | b".tox"
            | b".venv"
            | b".vscode"
            | b"__pypackages__"
            | b"_build"
            | b"buck-out"
            | b"dist"
            | b"node_modules"
            | b"site-packages"
            | b"venv"
    )
}

fn is_left_out_by_ruff(name: Option<&OsStr>) -> bool {
    name.is_some_and(|name| is_left_out_name(name.as_encoded_bytes()))
}

pub(crate) fn is_hidden_from_ruff(folder: &Path) -> bool {
    let is_hidden = |name: &OsStr| name.as_encoded_bytes().starts_with(b".");
    crate::engine::is_installed(folder)
        || (folder.file_name().is_some_and(is_hidden) && is_left_out_by_ruff(folder.file_name()))
}

fn is_separator(byte: u8) -> bool {
    std::path::is_separator(char::from(byte))
}

#[derive(Default)]
pub(crate) struct LastFolder {
    path: PathBuf,
    is_left_out: bool,
}

impl LastFolder {
    pub(crate) fn is_below_a_left_out_name(&mut self, file: &Path) -> bool {
        if !self.holds(file) {
            let Some(parent) = file.parent() else {
                return false;
            };
            self.is_left_out = parent
                .as_os_str()
                .as_encoded_bytes()
                .split(|byte| is_separator(*byte))
                .any(is_left_out_name);
            parent.clone_into(&mut self.path);
        }
        self.is_left_out
    }

    fn holds(&self, file: &Path) -> bool {
        file.as_os_str()
            .as_encoded_bytes()
            .strip_prefix(self.path.as_os_str().as_encoded_bytes())
            .and_then(<[u8]>::split_first)
            .is_some_and(|(first, name)| {
                is_separator(*first) && !name.iter().copied().any(is_separator)
            })
    }
}

pub(crate) fn python_file(is_target: impl Fn(&Path) -> bool, file: &Path) {
    let Some(parent) = file.parent() else {
        return;
    };
    if is_target(file) {
        return;
    }
    let folder = parent
        .ancestors()
        .take_while(|dir| !is_target(dir))
        .filter(|dir| is_left_out_by_ruff(dir.file_name()))
        .last();
    if let Some(folder) = folder {
        let mut python = PYTHON.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(parents) = python.get_mut(folder) {
            if !parents.contains(parent) {
                _ = parents.insert(parent.to_path_buf());
            }
        } else {
            let parents = BTreeSet::from([parent.to_path_buf()]);
            drop(python.insert(folder.to_path_buf(), parents));
        }
    }
}

pub(crate) fn were_named(targets: &[PathBuf]) {
    let mut folders = FOLDERS.lock().unwrap_or_else(PoisonError::into_inner);
    if !folders.is_empty() {
        for target in targets {
            _ = folders.remove(target);
        }
    }
}

pub(crate) fn of_lint(mut folders: BTreeSet<PathBuf>, targets: &[PathBuf]) {
    for target in targets {
        _ = folders.remove(target);
    }
    *OF_LINT.lock().unwrap_or_else(PoisonError::into_inner) = Some(folders);
}

pub(crate) fn start_afresh() {
    by::start_afresh();
    no_linter::set(BTreeMap::new());
    *OF_LINT.lock().unwrap_or_else(PoisonError::into_inner) = None;
    PYTHON
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
    NAMED_READ
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
    FOLDERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
    *read() = Read::default();
}

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct State {
    folders: BTreeSet<PathBuf>,
    of_lint: Option<BTreeSet<PathBuf>>,
    python: BTreeMap<PathBuf, BTreeSet<PathBuf>>,
    read: BTreeSet<PathBuf>,
    #[serde(default)]
    no_linter: BTreeMap<String, usize>,
}

impl State {
    pub(crate) fn now() -> Self {
        let state = Self {
            folders: copy(&FOLDERS),
            of_lint: copy(&OF_LINT),
            python: copy(&PYTHON),
            read: BTreeSet::new(),
            no_linter: no_linter::counts(),
        };
        let nothing = state.folders.is_empty()
            && state.of_lint.as_ref().is_none_or(BTreeSet::is_empty)
            && state.python.is_empty();
        if nothing {
            return state;
        }
        Self {
            read: read().folders().clone(),
            ..state
        }
    }

    pub(crate) fn restore(self) {
        insert(&FOLDERS, self.folders);
        no_linter::set(self.no_linter);
        read().folders.extend(self.read);
        *OF_LINT.lock().unwrap_or_else(PoisonError::into_inner) = self.of_lint;
        PYTHON
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(self.python);
    }
}

fn copy<T: Clone>(kept: &Mutex<T>) -> T {
    kept.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Whole,
    AllButPython,
    OnlyPython,
    SomeFiles,
}

fn parts(root: &Path) -> BTreeMap<String, Part> {
    let cache = crate::cache::base_dir(root).and_then(|dir| {
        dir.ancestors()
            .skip(1)
            .find_map(|dir| dir.canonicalize().ok())
    });
    let of_lint = copy(&OF_LINT);
    let found = of_lint.unwrap_or_else(|| copy(&FOLDERS));
    let mut native = Vec::new();
    for folder in &found {
        if !holds_read(folder) {
            native.push((folder.clone(), Part::Whole));
            continue;
        }
        let (part, inside) = beside_the_python_read(folder);
        native.extend(part.map(|part| (folder.clone(), part)));
        native.extend(inside.into_iter().map(|folder| (folder, Part::Whole)));
    }
    let real = |dir: &Path| dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let python = copy(&PYTHON);
    let beside = python
        .into_iter()
        .filter(|(_, parents)| !parents.iter().any(|dir| holds_a_file_read(&real(dir))))
        .map(|(folder, _)| real(&folder))
        .filter(|folder| !folder.ancestors().any(|dir| found.contains(dir)))
        .map(|folder| (folder, Part::OnlyPython));
    native
        .into_iter()
        .chain(beside)
        .filter(|(folder, _)| !crate::skipped::is_excluded(folder))
        .filter(|(folder, _)| {
            !cache
                .as_ref()
                .is_some_and(|cache| holds_only(folder, cache))
        })
        .map(|(folder, part)| (crate::engine::relative(root, &folder), part))
        .collect()
}

fn holds_a_file_read(folder: &Path) -> bool {
    read().folders().contains(dunce::simplified(folder))
}

fn beside_the_python_read(folder: &Path) -> (Option<Part>, BTreeSet<PathBuf>) {
    let inside = Arc::new(Mutex::new(BTreeSet::new()));
    let kept = Arc::clone(&inside);
    let mut more = false;
    let mut python = false;
    for path in crate::tools::paths(&[folder.to_path_buf()], |builder| {
        _ = builder.hidden(false).filter_entry(move |entry| {
            if entry.file_name() == ".git" {
                return false;
            }
            let leaves = entry.depth() > 0
                && entry.file_type().is_some_and(|kind| kind.is_dir())
                && is_left_out_by_ruff(Some(entry.file_name()))
                && !holds_read(entry.path());
            if leaves && holds_code(entry.path()) {
                insert(&kept, [entry.path().to_path_buf()]);
            }
            !leaves
        });
    }) {
        if crate::python::is_python(&path) {
            python = python
                || !(path.parent().is_some_and(holds_a_file_read) || was_read(&path))
                    && path.is_file();
            continue;
        }
        more = more
            || (path.is_file()
                && crate::fmt::has_formatter(&path, &crate::engine::relative(folder, &path)));
    }
    let inside = std::mem::take(&mut *inside.lock().unwrap_or_else(PoisonError::into_inner));
    let part = match (more, python) {
        (_, true) => Some(Part::SomeFiles),
        (true, false) => Some(Part::AllButPython),
        (false, false) => None,
    };
    (part, inside)
}

fn holds_code(folder: &Path) -> bool {
    crate::tools::walk(&[folder.to_path_buf()]).any(|path| {
        crate::python::is_python(&path)
            || crate::fmt::has_formatter(&path, &crate::engine::relative(folder, &path))
    })
}

fn holds_only(folder: &Path, cache: &Path) -> bool {
    let Ok(way) = cache.strip_prefix(folder) else {
        return false;
    };
    let mut dir = folder.to_path_buf();
    for part in way {
        let alone = std::fs::read_dir(&dir).is_ok_and(|entries| {
            entries
                .filter_map(Result::ok)
                .all(|entry| entry.file_name() == part)
        });
        if !alone {
            return false;
        }
        dir.push(part);
    }
    true
}

#[derive(Debug, serde::Serialize)]
pub(crate) struct Partly {
    path: String,
    unread: &'static str,
}

pub(crate) fn wholly_and_partly(root: &Path) -> (Vec<String>, Vec<Partly>) {
    let mut whole = Vec::new();
    let mut partly = Vec::new();
    for (path, part) in parts(root) {
        let unread = match part {
            Part::Whole => {
                whole.push(path);
                continue;
            }
            Part::AllButPython => "all but Python",
            Part::OnlyPython => "Python",
            Part::SomeFiles => "some",
        };
        partly.push(Partly { path, unread });
    }
    (whole, partly)
}

pub(crate) fn line(root: &Path) -> Option<String> {
    let folders: Vec<String> = parts(root)
        .into_iter()
        .map(|(folder, part)| match part {
            Part::Whole => folder,
            Part::AllButPython => format!("{folder} (all but its Python files)"),
            Part::OnlyPython => format!("{folder} (only its Python files)"),
            Part::SomeFiles => format!("{folder} (some of its files)"),
        })
        .collect();
    describe(&folders)
}

fn describe(folders: &[String]) -> Option<String> {
    let named = folders.get(..folders.len().min(SHOWN))?.join(", ");
    let more = match folders.len().saturating_sub(SHOWN) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    (!folders.is_empty()).then(|| {
        format!(
            "Left out {} by default: {named}{more}; name a folder to include it",
            plural(folders.len(), "folder")
        )
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{LastFolder, describe};

    #[test]
    fn the_last_folder_answers_for_its_own_files_only() {
        let mut last = LastFolder::default();
        for (file, wanted) in [
            ("/p/a.py", false),
            ("/p/venv/a.py", true),
            ("/p/venv/b.py", true),
            ("/p/venv/lib/deep/a.py", true),
            ("/p/venv.py", false),
            ("/p/venv2/a.py", false),
            ("/p/my.dist/a.py", false),
            ("/p/dist/a.py", true),
            ("/p/distant/a.py", false),
            ("/p/a.py", false),
            ("/a.py", false),
            ("a.py", false),
            ("dist/a.py", true),
            ("dist", false),
        ] {
            assert_eq!(
                last.is_below_a_left_out_name(Path::new(file)),
                wanted,
                "{file}"
            );
        }
    }

    #[test]
    fn the_line_names_three_folders_and_counts_the_rest() {
        let line = |names: &[&str]| {
            describe(
                &names
                    .iter()
                    .map(|name| (*name).to_owned())
                    .collect::<Vec<_>>(),
            )
        };
        assert_eq!(line(&[]), None);
        assert_eq!(
            line(&["vendor"]).unwrap(),
            "Left out 1 folder by default: vendor; name a folder to include it"
        );
        assert_eq!(
            line(&["a/dist", "b/dist", "c/dist", "vendor", "x/out"]).unwrap(),
            "Left out 5 folders by default: a/dist, b/dist, c/dist and 2 more; name a folder to include it"
        );
    }
}
