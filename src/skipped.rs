use std::collections::BTreeSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

const MIB: u64 = 1024 * 1024;
const MAX_MIB: u64 = 10;
pub(crate) const MAX_BYTES: u64 = MAX_MIB * MIB;

static REPORTED: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

pub(crate) fn report(path: &Path, reason: &dyn std::fmt::Display) {
    let first = REPORTED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(path.to_path_buf());
    if first {
        drop(writeln!(
            std::io::stderr().lock(),
            "warning: skipped {}: {reason}",
            shown(path)
        ));
    }
}

pub(crate) fn walk_error(error: &ignore::Error) {
    walk_error_at(error.depth().unwrap_or_default(), error);
}

fn walk_error_at(depth: usize, error: &ignore::Error) {
    match error {
        ignore::Error::WithPath { path, err }
            if depth > 0 && err.io_error().is_some_and(|err| was_removed(path, err)) => {}
        ignore::Error::WithPath { path, err } => report(path, &reason(err)),
        ignore::Error::WithDepth { err, .. } | ignore::Error::WithLineNumber { err, .. } => {
            walk_error_at(depth, err);
        }
        ignore::Error::Partial(errors) => errors.iter().for_each(|err| walk_error_at(depth, err)),
        ignore::Error::Loop { child, .. } => report(child, &"it is a symlink loop"),
        other => drop(writeln!(std::io::stderr().lock(), "warning: {other}")),
    }
}

pub(crate) fn was_removed(path: &Path, error: &std::io::Error) -> bool {
    let missing = |error: &std::io::Error| error.kind() == std::io::ErrorKind::NotFound;
    missing(error) && path.symlink_metadata().is_err_and(|error| missing(&error))
}

pub(crate) fn unless_removed(path: &Path, error: &std::io::Error) {
    if !was_removed(path, error) {
        report(path, error);
    }
}

pub(crate) fn read_error(path: &Path, error: &std::io::Error) {
    if error.kind() != std::io::ErrorKind::NotFound {
        report(path, error);
    }
}

pub(crate) fn too_large(path: &Path, len: u64) -> bool {
    let large = len > MAX_BYTES;
    if large {
        report(
            path,
            &format!("{} MiB is over the {MAX_MIB} MiB limit", len.div_ceil(MIB)),
        );
    }
    large
}

fn reason(error: &ignore::Error) -> String {
    match error {
        ignore::Error::Io(error) => error.to_string(),
        ignore::Error::WithDepth { err, .. }
        | ignore::Error::WithLineNumber { err, .. }
        | ignore::Error::WithPath { err, .. } => reason(err),
        other => other.to_string(),
    }
}

pub(crate) fn shown(path: &Path) -> String {
    let relative = std::env::current_dir().ok().and_then(|cwd| {
        let canonical = cwd.canonicalize().ok();
        [Some(cwd), canonical]
            .into_iter()
            .flatten()
            .find_map(|base| path.strip_prefix(base).ok().map(Path::to_path_buf))
    });
    let shown = relative
        .as_deref()
        .unwrap_or_else(|| dunce::simplified(path));
    let text = crate::slash::path(shown);
    if text.is_empty() {
        ".".to_owned()
    } else {
        text.trim_start_matches("./").to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_walk_error_names_the_innermost_reason() {
        let error = ignore::Error::WithDepth {
            depth: 1,
            err: Box::new(ignore::Error::Io(std::io::Error::from(
                std::io::ErrorKind::PermissionDenied,
            ))),
        };
        assert_eq!(reason(&error), "permission denied");
    }

    fn is_reported(path: &Path) -> bool {
        REPORTED.lock().unwrap().contains(path)
    }

    fn walk_that_removes_what_comes_next(dir: &Path, at_once: bool) -> Vec<ignore::Error> {
        let folders = ["one", "two"].map(|name| dir.join(name));
        for folder in &folders {
            std::fs::create_dir_all(folder).unwrap();
        }
        let errors = Mutex::new(Vec::new());
        let visit = |entry: Result<ignore::DirEntry, ignore::Error>| match entry {
            Err(error) => errors.lock().unwrap().push(error),
            Ok(entry) if entry.depth() == 1 => folders
                .iter()
                .filter(|folder| *folder != entry.path())
                .for_each(|folder| std::fs::remove_dir(folder).unwrap()),
            Ok(_) => {}
        };
        let mut walk = ignore::WalkBuilder::new(dir);
        _ = walk.threads(1).sort_by_file_name(Ord::cmp);
        if at_once {
            walk.build_parallel().run(|| {
                Box::new(|entry| {
                    visit(entry);
                    ignore::WalkState::Continue
                })
            });
        } else {
            walk.build().for_each(visit);
        }
        errors.into_inner().unwrap()
    }

    #[test]
    fn a_folder_removed_during_a_walk_is_passed_over() {
        for at_once in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let errors = walk_that_removes_what_comes_next(dir.path(), at_once);
            assert_eq!(errors.len(), 1, "{errors:?}");
            errors.iter().for_each(walk_error);
            for folder in ["one", "two"] {
                assert!(!is_reported(&dir.path().join(folder)), "{errors:?}");
            }
        }
    }

    #[test]
    fn a_missing_start_is_named() {
        let dir = tempfile::tempdir().unwrap();
        for at_once in [false, true] {
            let missing = dir.path().join(format!("missing-{at_once}"));
            let walk = ignore::WalkBuilder::new(&missing);
            if at_once {
                walk.build_parallel().run(|| {
                    Box::new(|entry| {
                        walk_error(&entry.unwrap_err());
                        ignore::WalkState::Continue
                    })
                });
            } else {
                walk.build()
                    .for_each(|entry| walk_error(&entry.unwrap_err()));
            }
            assert!(is_reported(&missing));
        }
    }

    #[test]
    fn what_is_still_there_was_not_removed() {
        let dir = tempfile::tempdir().unwrap();
        let missing = std::io::ErrorKind::NotFound.into();
        let refused = std::io::ErrorKind::PermissionDenied.into();
        assert!(!was_removed(dir.path(), &missing));
        assert!(!was_removed(&dir.path().join("gone"), &refused));
        assert!(was_removed(&dir.path().join("gone"), &missing));
    }

    #[test]
    fn sizes_over_the_limit_are_reported_in_mebibytes() {
        assert!(!too_large(Path::new("small.js"), MAX_BYTES));
        assert!(too_large(Path::new("big.js"), MAX_BYTES + 1));
    }
}
