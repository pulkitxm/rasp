use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::style::plural;

const NAMED: usize = 3;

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
static PYTHON: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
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
    let wanted: HashSet<&OsStr> = named
        .iter()
        .filter_map(|arg| Path::new(arg).file_name())
        .collect();
    let mut last = None;
    let places = files.iter().filter_map(|path| {
        if path.file_name().is_some_and(|name| wanted.contains(name)) {
            return Some(path.canonicalize().unwrap_or_else(|_| path.clone()));
        }
        let folder = path.parent()?;
        (last.replace(folder) != Some(folder)).then(|| folder.to_path_buf())
    });
    READ.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .extend(places);
}

pub(crate) fn was_read(file: &Path) -> bool {
    READ.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .contains(file)
}

pub(crate) fn holds_read(folder: &Path) -> bool {
    READ.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .range(folder.to_path_buf()..)
        .next()
        .is_some_and(|next| next.starts_with(folder))
}

pub(crate) fn linted_by_ruff() {
    let places = crate::python::places_read();
    READ.lock().unwrap_or_else(PoisonError::into_inner).extend(
        places
            .into_iter()
            .map(|place| place.canonicalize().unwrap_or(place)),
    );
}

pub(crate) fn python_file(targets: &[PathBuf], file: &Path) {
    let folder = file
        .ancestors()
        .skip(1)
        .take_while(|dir| !targets.iter().any(|target| target == dir))
        .filter(|dir| {
            dir.file_name()
                .and_then(OsStr::to_str)
                .is_some_and(|name| RUFF_LEAVES_OUT.contains(&name))
        })
        .last();
    if let Some(folder) = folder {
        _ = PYTHON
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(
                folder
                    .canonicalize()
                    .unwrap_or_else(|_| folder.to_path_buf()),
            );
    }
}

pub(crate) fn of_lint(folders: BTreeSet<PathBuf>) {
    *OF_LINT.lock().unwrap_or_else(PoisonError::into_inner) = Some(folders);
}

pub(crate) fn start_afresh() {
    *OF_LINT.lock().unwrap_or_else(PoisonError::into_inner) = None;
    for folders in [&FOLDERS, &READ, &PYTHON] {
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
    let native = found.iter().filter_map(|folder| {
        if !holds_read(folder) {
            return Some((folder, Part::Whole));
        }
        holds_more_than_python(folder).then_some((folder, Part::AllButPython))
    });
    let python = copy(&PYTHON);
    let beside = python
        .iter()
        .filter(|folder| !holds_read(folder))
        .filter(|folder| !folder.ancestors().any(|dir| found.contains(dir)))
        .map(|folder| (folder, Part::OnlyPython));
    native
        .chain(beside)
        .filter(|(folder, _)| !crate::skipped::is_excluded(folder))
        .filter(|(folder, _)| {
            !cache
                .as_ref()
                .is_some_and(|cache| holds_only(folder, cache))
        })
        .map(|(folder, part)| (crate::engine::relative(root, folder), part))
        .collect()
}

fn holds_more_than_python(folder: &Path) -> bool {
    crate::tools::paths(&[folder.to_path_buf()], |_| {}).any(|path| {
        path.is_file()
            && !crate::python::is_python(&path)
            && crate::fmt::has_formatter(&crate::engine::relative(folder, &path))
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

pub(crate) fn folders(root: &Path) -> Vec<String> {
    parts(root)
        .into_iter()
        .filter(|(_, part)| *part == Part::Whole)
        .map(|(folder, _)| folder)
        .collect()
}

#[derive(Debug, serde::Serialize)]
pub(crate) struct Partly {
    path: String,
    unread: &'static str,
}

pub(crate) fn partly(root: &Path) -> Vec<Partly> {
    parts(root)
        .into_iter()
        .filter_map(|(path, part)| {
            let unread = match part {
                Part::Whole => return None,
                Part::AllButPython => "all but Python",
                Part::OnlyPython => "Python",
            };
            Some(Partly { path, unread })
        })
        .collect()
}

pub(crate) fn line(root: &Path) -> Option<String> {
    let folders: Vec<String> = parts(root)
        .into_iter()
        .map(|(folder, part)| match part {
            Part::Whole => folder,
            Part::AllButPython => format!("{folder} (all but its Python files)"),
            Part::OnlyPython => format!("{folder} (only its Python files)"),
        })
        .collect();
    describe(&folders)
}

fn describe(folders: &[String]) -> Option<String> {
    let named = folders.get(..folders.len().min(NAMED))?.join(", ");
    let more = match folders.len().saturating_sub(NAMED) {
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
