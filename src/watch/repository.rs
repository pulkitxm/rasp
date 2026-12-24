use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::hooks::git;

const STALE_LOCK: Duration = Duration::from_secs(60);
const MOST_NAMED: usize = 200;

fn top(path: &Path) -> Option<&Path> {
    path.ancestors().find(|folder| folder.join(".git").exists())
}

fn git_dir(top: &Path) -> PathBuf {
    let dir = top.join(".git");
    std::fs::read_to_string(&dir)
        .ok()
        .and_then(|text| Some(top.join(text.strip_prefix("gitdir:")?.trim())))
        .unwrap_or(dir)
}

pub(super) fn is_busy(root: &Path) -> bool {
    top(root).is_some_and(|top| {
        std::fs::metadata(git_dir(top).join("index.lock"))
            .and_then(|lock| lock.modified())
            .is_ok_and(|since| since.elapsed().is_ok_and(|age| age < STALE_LOCK))
    })
}

pub(super) fn as_git_has_them(files: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
    let mut by_repository: BTreeMap<&Path, Vec<&PathBuf>> = BTreeMap::new();
    for file in files {
        if let Some(top) = file.parent().and_then(top) {
            by_repository.entry(top).or_default().push(file);
        }
    }
    let mut same = BTreeSet::new();
    for (top, files) in by_repository {
        for files in files.chunks(MOST_NAMED) {
            let mut args: Vec<OsString> = ["ls-files", "-z", "-m", "-o", "--"]
                .iter()
                .map(OsString::from)
                .collect();
            args.extend(
                files
                    .iter()
                    .filter_map(|file| file.strip_prefix(top).ok())
                    .map(|file| file.as_os_str().to_owned()),
            );
            let Ok(listed) = git::output(top, &args) else {
                continue;
            };
            let edited: BTreeSet<PathBuf> = listed
                .split(|byte| *byte == 0)
                .filter(|name| !name.is_empty())
                .map(|name| top.join(git::name(name)))
                .collect();
            same.extend(
                files
                    .iter()
                    .filter(|file| !edited.contains(**file))
                    .map(|file| (*file).clone()),
            );
        }
    }
    same
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_files_that_differ_from_the_index_are_edits() {
        let folder = tempfile::tempdir().unwrap();
        let top = folder.path().canonicalize().unwrap();
        assert!(as_git_has_them(&BTreeSet::from([top.join("a")])).is_empty());
        for name in ["a", "b [1]", "c"] {
            std::fs::write(top.join(name), "1\n").unwrap();
        }
        for args in [&["init", "-q"][..], &["add", "a", "b [1]"]] {
            drop(git::output(&top, args).unwrap());
        }
        std::fs::write(top.join("a"), "2\n").unwrap();
        let files = ["a", "b [1]", "c"].map(|name| top.join(name));
        assert_eq!(
            as_git_has_them(&BTreeSet::from(files)),
            BTreeSet::from([top.join("b [1]")])
        );
        assert!(!is_busy(&top));
        std::fs::write(top.join(".git/index.lock"), "").unwrap();
        assert!(is_busy(&top));
    }
}
