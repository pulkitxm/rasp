use std::fs::DirEntry;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::free::{innermost, once_a_file_is_free};

pub type Unread = fn(path: &Path, error: &io::Error);

static UNREAD: OnceLock<Unread> = OnceLock::new();

const TRIES: usize = 4;
const MARK: &[u8] = b"\xef\xbb\xbf";

pub fn on_unread(name: Unread) {
    _ = UNREAD.set(name);
}

pub fn is_absent(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::NotFound
            | ErrorKind::NotADirectory
            | ErrorKind::IsADirectory
            | ErrorKind::InvalidFilename
            | ErrorKind::InvalidInput
    )
}

pub fn is_closed(folder: &Path) -> bool {
    let inside = std::fs::symlink_metadata(folder.join("."));
    inside.is_err_and(|error| error.kind() == ErrorKind::PermissionDenied)
}

fn homes() -> impl Iterator<Item = PathBuf> {
    let named = ["XDG_CONFIG_HOME", "RUSTUP_HOME", "CARGO_HOME"];
    let named = named.into_iter().filter_map(std::env::var_os);
    std::env::home_dir()
        .into_iter()
        .chain(named.map(PathBuf::from))
        .filter(|home| home.is_absolute())
}

fn is_out_of_reach(path: &Path, error: &io::Error) -> bool {
    is_absent(error)
        || error.kind() == ErrorKind::PermissionDenied
            && homes().any(|home| path.starts_with(&home) && is_closed(&home))
}

pub fn name(path: &Path, error: &io::Error) {
    if !is_out_of_reach(path, error)
        && let Some(name) = UNREAD.get()
    {
        name(path, innermost(error));
    }
}

pub fn named<T>(path: &Path, read: io::Result<T>) -> Option<T> {
    read.inspect_err(|error| name(path, error)).ok()
}

pub(crate) fn although_replaced<T>(mut read: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for _ in 1..TRIES {
        match read() {
            Err(error) if error.kind() == ErrorKind::StaleNetworkFileHandle => {}
            done => return done,
        }
    }
    read()
}

pub fn own_file(path: &Path) -> Option<Vec<u8>> {
    match crate::platform::patient(|| crate::read(path)) {
        Err(error) if error.kind() == ErrorKind::PermissionDenied && path.is_dir() => None,
        read => named(path, read),
    }
}

pub fn own_text(path: &Path) -> Option<String> {
    let bytes = own_file(path)?;
    let bytes = bytes.strip_prefix(MARK).unwrap_or(&bytes);
    Some(String::from_utf8_lossy(bytes).into_owned())
}

pub fn own_utf8(path: &Path) -> Option<String> {
    String::from_utf8(own_file(path)?).ok()
}

pub fn list(folder: &Path) -> io::Result<Vec<DirEntry>> {
    although_replaced(|| once_a_file_is_free(|| std::fs::read_dir(folder)?.collect()))
}

pub fn own_folder(folder: &Path) -> Vec<DirEntry> {
    named(folder, list(folder)).unwrap_or_default()
}

pub fn is_there(path: &Path) -> bool {
    std::fs::metadata(path).map_or_else(
        |error| !is_out_of_reach(path, &error),
        |meta| meta.is_file(),
    )
}

pub fn may_exist(path: &Path) -> bool {
    std::fs::metadata(path).map_or_else(|error| !is_out_of_reach(path, &error), |_| true)
}

pub fn walk(walk: &ignore::WalkBuilder) -> (Vec<ignore::DirEntry>, Vec<ignore::Error>) {
    let mut found = Vec::new();
    let mut errors = Vec::new();
    drop(once_a_file_is_free(|| {
        found.clear();
        errors.clear();
        for entry in walk.build() {
            match entry {
                Ok(entry) => {
                    errors.extend(unread_rules(&entry));
                    found.push(entry);
                }
                Err(error) => errors.push(error),
            }
        }
        let refused = errors.iter().find_map(crate::refusal_in_walk);
        refused.map_or(Ok(()), Err)
    }));
    (found, errors)
}

fn unread_rules(entry: &ignore::DirEntry) -> Option<ignore::Error> {
    let rules = [".gitignore", ".ignore", ".raspignore"];
    if !rules.iter().any(|name| entry.file_name() == *name) {
        return None;
    }
    let path = entry.path().to_path_buf();
    let error = std::fs::File::open(&path).err()?;
    let err = Box::new(ignore::Error::Io(error));
    Some(ignore::Error::WithPath { path, err })
}

pub fn own_walk(builder: &ignore::WalkBuilder) -> Vec<ignore::DirEntry> {
    let (found, errors) = walk(builder);
    for error in &errors {
        name_in_walk(Path::new("."), error);
    }
    found
}

pub fn name_in_walk(path: &Path, error: &ignore::Error) {
    match error {
        ignore::Error::Partial(errors) => {
            for error in errors {
                name_in_walk(path, error);
            }
        }
        ignore::Error::WithPath { path, err } => name_in_walk(path, err),
        ignore::Error::WithDepth { err, .. } | ignore::Error::WithLineNumber { err, .. } => {
            name_in_walk(path, err);
        }
        ignore::Error::Io(error) => name(path, error),
        _ => {}
    }
}

pub fn folder_if_allowed(folder: &Path) -> Vec<DirEntry> {
    match list(folder) {
        Err(error) if error.kind() == ErrorKind::PermissionDenied => Vec::new(),
        listed => named(folder, listed).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Error, ErrorKind};
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, PoisonError};

    static NAMED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

    fn is_named(path: &Path) -> bool {
        let named = NAMED.lock().unwrap_or_else(PoisonError::into_inner);
        named.iter().any(|known| known == path)
    }

    #[test]
    fn what_is_there_and_cannot_be_read_is_named() {
        super::on_unread(|path, _| {
            let mut named = NAMED.lock().unwrap_or_else(PoisonError::into_inner);
            named.push(path.to_path_buf());
        });
        let fails =
            |kind: ErrorKind| super::named::<()>(Path::new(&kind.to_string()), Err(kind.into()));
        for kind in [ErrorKind::PermissionDenied, ErrorKind::Other] {
            assert_eq!(fails(kind), None);
            assert!(is_named(Path::new(&kind.to_string())), "{kind}");
        }
        for kind in [ErrorKind::NotFound, ErrorKind::NotADirectory] {
            assert_eq!(fails(kind), None);
            assert!(!is_named(Path::new(&kind.to_string())), "{kind}");
        }
        let folder = tempfile::tempdir().unwrap();
        for absent in [folder.path().join("gone"), folder.path().to_path_buf()] {
            assert_eq!(super::own_file(&absent), None);
            assert!(!is_named(&absent), "{absent:?}");
        }
        assert!(super::own_folder(&folder.path().join("gone")).is_empty());
    }

    #[test]
    fn a_file_replaced_at_that_moment_is_read_again() {
        let mut tries = 0;
        let read = super::although_replaced(|| {
            tries += 1;
            if tries < 3 {
                Err(Error::from(ErrorKind::StaleNetworkFileHandle))
            } else {
                Ok("text")
            }
        });
        assert_eq!(read.unwrap(), "text");
    }
}
