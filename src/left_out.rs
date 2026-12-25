use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use crate::style::plural;

const SHOWN: usize = 3;

const RUFF_LEAVES_OUT: [&str; 24] = [
    ".bzr",
    ".direnv",
    ".eggs",
    ".git-rewrite",
    ".hg",
    ".ipynb_checkpoints",
    ".mypy_cache",
    ".nox",
    ".pants.d",
    ".pyenv",
    ".pytest_cache",
    ".pytype",
    ".ruff_cache",
    ".svn",
    ".tox",
    ".venv",
    ".vscode",
    "__pypackages__",
    "_build",
    "buck-out",
    "dist",
    "node_modules",
    "site-packages",
    "venv",
];

static FOLDERS: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
static READ: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
static NAMED_READ: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Mutex::default);
static PYTHON: Mutex<BTreeMap<PathBuf, BTreeSet<PathBuf>>> = Mutex::new(BTreeMap::new());
static OF_LINT: Mutex<Option<BTreeSet<PathBuf>>> = Mutex::new(None);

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
    let last_parts: HashSet<&OsStr> = named
        .iter()
        .filter_map(|arg| Path::new(arg).file_name())
        .collect();
    let named: HashSet<PathBuf> = named.iter().map(|arg| canonical(&cwd.join(arg))).collect();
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
    insert(&READ, folders);
    insert_named(own);
}

fn canonical(path: &Path) -> PathBuf {
    plain(&path.canonicalize().unwrap_or_else(|_| path.to_path_buf()))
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

pub(crate) fn holds_read(folder: &Path) -> bool {
    let folder = dunce::simplified(folder);
    READ.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .range(folder.to_path_buf()..)
        .next()
        .is_some_and(|next| next.starts_with(folder))
}

pub(crate) fn linted_by_ruff() {
    let real = |place: PathBuf| canonical(&place);
    let [folders, files] = crate::python::places_read();
    insert(&READ, folders.into_iter().map(real));
    insert_named(files.into_iter().map(real));
}

fn is_left_out_by_ruff(name: Option<&OsStr>) -> bool {
    name.and_then(OsStr::to_str)
        .is_some_and(|name| RUFF_LEAVES_OUT.contains(&name))
}

pub(crate) fn is_hidden_from_ruff(folder: &Path) -> bool {
    let is_hidden = |name: &OsStr| name.as_encoded_bytes().starts_with(b".");
    crate::engine::is_installed(folder)
        || (folder.file_name().is_some_and(is_hidden) && is_left_out_by_ruff(folder.file_name()))
}

pub(crate) fn is_below_a_left_out_name(file: &Path) -> bool {
    file.parent()
        .is_some_and(|parent| parent.iter().any(|name| is_left_out_by_ruff(Some(name))))
}

pub(crate) fn python_file(targets: &HashSet<&Path>, file: &Path) {
    let Some(parent) = file.parent() else {
        return;
    };
    if !is_below_a_left_out_name(file) || targets.contains(file) {
        return;
    }
    let folder = parent
        .ancestors()
        .take_while(|dir| !targets.contains(dir))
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
    *OF_LINT.lock().unwrap_or_else(PoisonError::into_inner) = None;
    PYTHON
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
    NAMED_READ
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
    for folders in [&FOLDERS, &READ] {
        folders
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
}

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct State {
    folders: BTreeSet<PathBuf>,
    of_lint: Option<BTreeSet<PathBuf>>,
    python: BTreeMap<PathBuf, BTreeSet<PathBuf>>,
    read: BTreeSet<PathBuf>,
}

impl State {
    pub(crate) fn now() -> Self {
        let state = Self {
            folders: copy(&FOLDERS),
            of_lint: copy(&OF_LINT),
            python: copy(&PYTHON),
            read: BTreeSet::new(),
        };
        let nothing = state.folders.is_empty()
            && state.of_lint.as_ref().is_none_or(BTreeSet::is_empty)
            && state.python.is_empty();
        if nothing {
            return state;
        }
        Self {
            read: copy(&READ),
            ..state
        }
    }

    pub(crate) fn restore(self) {
        insert(&FOLDERS, self.folders);
        insert(&READ, self.read);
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
    READ.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .contains(dunce::simplified(folder))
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
    use super::describe;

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
