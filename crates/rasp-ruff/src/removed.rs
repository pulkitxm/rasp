use std::io;
use std::path::Path;

use rasp_grep::ignore::Error;

fn path_of(err: &Error) -> Option<&Path> {
    match err {
        Error::WithPath { path, .. } => Some(path),
        Error::WithDepth { err, .. } | Error::WithLineNumber { err, .. } => path_of(err),
        _ => None,
    }
}

#[must_use]
pub fn was_removed(err: &Error) -> bool {
    let missing = |err: &io::Error| err.kind() == io::ErrorKind::NotFound;
    err.depth().is_some_and(|depth| depth > 0)
        && err.io_error().is_some_and(missing)
        && path_of(err).is_some_and(|path| path.symlink_metadata().is_err_and(|err| missing(&err)))
}
