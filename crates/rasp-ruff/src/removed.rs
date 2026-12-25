use std::io;
use std::path::Path;

use ignore::Error;

fn path_of(err: &Error) -> Option<&Path> {
    match err {
        Error::WithPath { path, .. } => Some(path),
        Error::WithDepth { err, .. } | Error::WithLineNumber { err, .. } => path_of(err),
        _ => None,
    }
}

pub(crate) fn was_removed(err: &Error) -> bool {
    let missing = |err: &io::Error| err.kind() == io::ErrorKind::NotFound;
    err.depth().is_some_and(|depth| depth > 0)
        && err.io_error().is_some_and(missing)
        && path_of(err).is_some_and(|path| path.symlink_metadata().is_err_and(|err| missing(&err)))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use ignore::{WalkBuilder, WalkState};

    use super::was_removed;

    #[test]
    fn only_a_folder_removed_during_the_walk_was_removed() {
        let dir = tempfile::tempdir().unwrap();
        let folders = ["one", "two"].map(|name| dir.path().join(name));
        for folder in &folders {
            std::fs::create_dir_all(folder).unwrap();
        }
        let errors = Mutex::new(Vec::new());
        WalkBuilder::new(dir.path())
            .threads(1)
            .build_parallel()
            .run(|| {
                Box::new(|entry| {
                    match entry {
                        Err(err) => errors.lock().unwrap().push(err),
                        Ok(entry) if entry.depth() == 1 => folders
                            .iter()
                            .filter(|folder| *folder != entry.path())
                            .for_each(|folder| std::fs::remove_dir(folder).unwrap()),
                        Ok(_) => (),
                    }
                    WalkState::Continue
                })
            });
        let errors = errors.into_inner().unwrap();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors.iter().all(was_removed), "{errors:?}");
        for folder in &folders {
            std::fs::create_dir_all(folder).unwrap();
        }
        assert!(!errors.iter().any(was_removed), "it is there again");
        let missing = WalkBuilder::new(dir.path().join("missing")).build();
        assert!(!missing.filter_map(Result::err).any(|err| was_removed(&err)));
    }
}
