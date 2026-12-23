use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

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
static NAMED_READ: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
static SEEN: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static FILES_READ: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);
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
    insert(&NAMED_READ, own);
    add_files_read(files.iter().map(|path| plain(path)));
}

fn add_files_read(files: impl IntoIterator<Item = PathBuf>) {
    FILES_READ
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_default()
        .extend(files);
}

pub(crate) fn note_what_ruff_passed_over() {
    let read = FILES_READ
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    let Some(read) = read else {
        return;
    };
    let seen = std::mem::take(&mut *SEEN.lock().unwrap_or_else(PoisonError::into_inner));
    for file in seen {
        if !read.contains(dunce::simplified(&file))
            && file.is_file()
            && !file
                .canonicalize()
                .is_ok_and(|real| read.contains(dunce::simplified(&real)))
            && !crate::skipped::is_excluded(&file)
        {
            crate::skipped::asked(&file, crate::skipped::LEFT_OUT_BY_RUFF);
        }
    }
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
    let mut folders: HashMap<PathBuf, PathBuf> = HashMap::new();
    let mut own = Vec::new();
    let mut files = Vec::new();
    let real = |path: &Path| plain(&path.canonicalize().unwrap_or_else(|_| path.to_path_buf()));
    for (named, path) in crate::python::take_read() {
        if named {
            let path = real(&path);
            own.push(path.clone());
            files.push(path);
        } else if let (Some(folder), Some(name)) = (path.parent(), path.file_name()) {
            if !folders.contains_key(folder) {
                drop(folders.insert(folder.to_path_buf(), real(folder)));
            }
            let Some(folder) = folders.get(folder) else {
                continue;
            };
            files.push(folder.join(name));
        }
    }
    insert(&READ, folders.into_values());
    insert(&NAMED_READ, own);
    add_files_read(files);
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

pub(crate) fn python_file(targets: &HashSet<&Path>, file: &Path) {
    let Some(parent) = file.parent() else {
        return;
    };
    let see = || {
        SEEN.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(file.to_path_buf());
    };
    if targets.contains(file) || !parent.iter().any(|name| is_left_out_by_ruff(Some(name))) {
        see();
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
    } else {
        see();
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
    SEEN.lock().unwrap_or_else(PoisonError::into_inner).clear();
    *FILES_READ.lock().unwrap_or_else(PoisonError::into_inner) = None;
    PYTHON
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
    for folders in [&FOLDERS, &READ, &NAMED_READ] {
        folders
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Whole,
    AllButPython,
    OnlyPython,
    SomeFiles,
}

fn parts(root: &Path) -> BTreeMap<String, Part> {
    let copy = |folders: &Mutex<BTreeSet<PathBuf>>| {
        folders
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    };
    let cache = crate::cache::base_dir(root).and_then(|dir| {
        dir.ancestors()
            .skip(1)
            .find_map(|dir| dir.canonicalize().ok())
    });
    let of_lint = OF_LINT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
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
    let python = PYTHON
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let beside = python
        .into_iter()
        .filter(|(_, parents)| parents.iter().any(|dir| !holds_a_file_read(&real(dir))))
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
                && crate::fmt::has_formatter(&crate::engine::relative(folder, &path)));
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
            || crate::fmt::has_formatter(&crate::engine::relative(folder, &path))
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

pub(crate) const FILE: &str = "RASP_LEFT_OUT_FILE";

pub(crate) fn all(root: &Path) -> Vec<String> {
    parts(root).into_keys().collect()
}

pub(crate) fn tell(root: &Path) {
    if let Some(file) = std::env::var_os(FILE)
        && let Ok(folders) = serde_json::to_vec(&all(root))
    {
        drop(std::fs::write(file, folders));
    }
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
