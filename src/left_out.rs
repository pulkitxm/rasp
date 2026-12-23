use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::style::plural;

const NAMED: usize = 3;

static FOLDERS: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
static READ: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
static OF_LINT: Mutex<Option<BTreeSet<PathBuf>>> = Mutex::new(None);

pub(crate) fn add(folder: &Path) {
    if folder.file_name().is_some_and(|name| name != ".git") {
        _ = FOLDERS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(folder.to_path_buf());
    }
}

pub(crate) fn except(read: &[PathBuf]) {
    let mut last = None;
    let folders = read.iter().filter_map(|path| {
        let folder = path.parent()?;
        (last.replace(folder) != Some(folder)).then(|| folder.to_path_buf())
    });
    READ.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .extend(folders);
}

pub(crate) fn of_lint(folders: BTreeSet<PathBuf>) {
    *OF_LINT.lock().unwrap_or_else(PoisonError::into_inner) = Some(folders);
}

pub(crate) fn start_afresh() {
    *OF_LINT.lock().unwrap_or_else(PoisonError::into_inner) = None;
    FOLDERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
}

pub(crate) fn folders(root: &Path) -> Vec<String> {
    let cache = crate::cache::base_dir(root)
        .and_then(|dir| dir.ancestors().find_map(|dir| dir.canonicalize().ok()));
    let of_lint = OF_LINT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let found = of_lint.unwrap_or_else(|| {
        FOLDERS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    });
    let read = READ.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let holds_read = |folder: &Path| {
        read.range(folder.to_path_buf()..)
            .next()
            .is_some_and(|next| next.starts_with(folder))
    };
    let folders: BTreeSet<String> = found
        .iter()
        .filter(|folder| !holds_read(folder))
        .filter(|folder| !crate::skipped::is_excluded(folder))
        .filter(|folder| {
            !cache
                .as_ref()
                .is_some_and(|cache| cache.starts_with(folder))
        })
        .map(|folder| crate::engine::relative(root, folder))
        .collect();
    folders.into_iter().collect()
}

pub(crate) fn line(root: &Path) -> Option<String> {
    describe(&folders(root))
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
