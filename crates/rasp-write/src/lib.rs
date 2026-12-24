mod room;
mod swap;
mod writers;

use std::collections::BTreeSet;
use std::fs::{File, Metadata, OpenOptions};
use std::io::{self, ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::Duration;

use tempfile::NamedTempFile;

use crate::room::Rooms;
use crate::swap::{CHANGED, Swap, Swapped};
pub use crate::writers::{Unsaved, Writers};

const PREFIX: &str = ".rasp-";
const SUFFIX: &str = ".tmp";
const FORGOTTEN: Duration = Duration::from_mins(10);

const TRIES: usize = 4;
const DELETED: &str = "the file was deleted while rasp was running";

static WRITING: RwLock<()> = RwLock::new(());

fn writing() -> RwLockReadGuard<'static, ()> {
    WRITING.read().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug)]
pub struct Blocked {
    _writing: RwLockWriteGuard<'static, ()>,
}

impl Blocked {
    pub fn replace(&self, path: &Path, contents: impl AsRef<[u8]>) -> io::Result<()> {
        let rooms = Rooms::default();
        if let Ok(target) = std::fs::canonicalize(path) {
            rooms.avoid(parent(&target));
        }
        put_locked(&rooms, path, None, contents.as_ref())
    }
}

pub fn wait_and_block() -> Blocked {
    let writing = WRITING.write().unwrap_or_else(PoisonError::into_inner);
    room::abandon();
    Blocked { _writing: writing }
}

enum Target {
    New,
    Special(File),
    Plain(PathBuf, Metadata),
}

fn target(path: &Path) -> io::Result<Target> {
    let target = match std::fs::canonicalize(path) {
        Ok(target) => target,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Target::New),
        Err(error) if std::fs::symlink_metadata(path)?.is_symlink() => return Err(error),
        Err(_) => path.to_path_buf(),
    };
    let file = OpenOptions::new().write(true).open(&target)?;
    let metadata = file.metadata()?;
    Ok(if metadata.is_file() {
        Target::Plain(target, metadata)
    } else {
        Target::Special(file)
    })
}

pub fn replace(path: &Path, contents: impl AsRef<[u8]>) -> io::Result<()> {
    put(&Rooms::default(), path, None, contents.as_ref())
}

pub fn changed() -> io::Error {
    io::Error::other(CHANGED)
}

pub fn update(path: &Path, read: impl AsRef<[u8]>, contents: impl AsRef<[u8]>) -> io::Result<()> {
    let read = Some(read.as_ref());
    put(&Rooms::default(), path, read, contents.as_ref())
}

fn put(rooms: &Rooms, path: &Path, read: Option<&[u8]>, contents: &[u8]) -> io::Result<()> {
    let _writing = writing();
    let write = || put_locked(rooms, path, read, contents);
    if read.is_some() {
        platform::while_held(write)
    } else {
        write()
    }
}

fn put_locked(rooms: &Rooms, path: &Path, read: Option<&[u8]>, contents: &[u8]) -> io::Result<()> {
    for tries in 1..=TRIES {
        let (target, before) = match target(path)? {
            Target::New if read.is_some() => {
                return Err(io::Error::new(ErrorKind::NotFound, DELETED));
            }
            Target::New => return create(path, contents),
            Target::Special(mut file) => return file.write_all(contents),
            Target::Plain(target, before) => (target, before),
        };
        if let Some(read) = read
            && std::fs::read(&target)? != read
        {
            return already(&target, contents, changed());
        }
        let swap = Swap {
            target: &target,
            before: &before,
            read,
            contents,
            last_try: tries == TRIES,
        };
        match swap.run(rooms) {
            Ok(Swapped::Done) => return Ok(()),
            Ok(Swapped::Touched) => {}
            Err(error) => return already(&target, contents, error),
        }
    }
    Err(changed())
}

fn already(target: &Path, contents: &[u8], error: io::Error) -> io::Result<()> {
    match std::fs::read(target) {
        Ok(now) if now == contents => Ok(()),
        _ => Err(error),
    }
}

fn create(path: &Path, contents: &[u8]) -> io::Result<()> {
    let mut path = path.to_path_buf();
    while let Ok(target) = std::fs::read_link(&path) {
        path = parent(&path).join(target);
    }
    clear(parent(&path));
    let mut staged = beside(parent(&path), |options| permit(options, 0o666))?;
    staged.write_all(contents)?;
    settle(staged.as_file())?;
    staged.persist(&path).map(drop).map_err(|error| error.error)
}

fn settle(file: &File) -> io::Result<()> {
    match platform::sync(file) {
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::InvalidInput | ErrorKind::Unsupported
            ) =>
        {
            Ok(())
        }
        synced => synced,
    }
}

fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|directory| !directory.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

pub fn is_staged(name: &str) -> bool {
    name.strip_prefix(PREFIX)
        .and_then(|name| name.strip_suffix(SUFFIX))
        .is_some_and(|name| name.len() == 6 && name.bytes().all(|b| b.is_ascii_alphanumeric()))
}

fn clear(folder: &Path) {
    static CLEARED: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
    let mut cleared = CLEARED.lock().unwrap_or_else(PoisonError::into_inner);
    if !cleared.insert(folder.to_path_buf()) {
        return;
    }
    drop(cleared);
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_name().to_str().is_some_and(is_staged))
        .for_each(|entry| forget(&entry.path()));
}

pub fn forget(staged: &Path) {
    let old =
        std::fs::symlink_metadata(staged).is_ok_and(|found| found.is_file() && is_old(&found));
    if old {
        drop(std::fs::remove_file(staged));
    }
}

pub fn sweep(folder: &Path) {
    room::sweep(folder);
}

fn is_old(metadata: &Metadata) -> bool {
    let age = metadata
        .modified()
        .ok()
        .and_then(|time| time.elapsed().ok());
    age.is_some_and(|age| age > FORGOTTEN)
}

fn beside(directory: &Path, prepare: impl Fn(&mut OpenOptions)) -> io::Result<NamedTempFile> {
    tempfile::Builder::new()
        .prefix(PREFIX)
        .suffix(SUFFIX)
        .make_in(directory, |path| {
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            prepare(&mut options);
            options.open(path)
        })
}

#[cfg(unix)]
fn permit(options: &mut OpenOptions, mode: u32) {
    std::os::unix::fs::OpenOptionsExt::mode(options, mode);
}

#[cfg(not(unix))]
const fn permit(_: &mut OpenOptions, _: u32) {}

#[cfg(unix)]
mod platform {
    use std::os::unix::fs::{MetadataExt as _, fchown};

    use super::{File, Metadata, OpenOptions, Path, io, permit};

    pub(super) fn carry_attributes(options: &mut OpenOptions, metadata: &Metadata) {
        permit(options, first_mode(metadata.mode()));
    }

    const fn first_mode(mode: u32) -> u32 {
        let everyone = (mode >> 3) & mode & 0o7;
        (mode & 0o700) | 0o600 | (everyone << 3) | everyone
    }

    #[cfg(not(target_vendor = "apple"))]
    pub(super) fn sync(file: &File) -> io::Result<()> {
        file.sync_data()
    }

    #[cfg(target_vendor = "apple")]
    pub(super) fn sync(file: &File) -> io::Result<()> {
        use nix::fcntl::{FcntlArg, fcntl};
        fcntl(file, FcntlArg::F_BARRIERFSYNC)
            .map(drop)
            .or_else(|_| file.sync_data())
    }

    const fn group_has_no_say(mode: u32) -> bool {
        const SET_GROUP: u32 = 0o2000;
        (mode >> 3) & 0o7 == mode & 0o7 && mode & SET_GROUP == 0
    }

    pub(super) fn copy_attributes(
        target: &Path,
        metadata: &Metadata,
        staged: &File,
        staged_path: &Path,
    ) -> io::Result<()> {
        let created = staged.metadata()?;
        if (created.uid(), created.gid()) != (metadata.uid(), metadata.gid()) {
            fchown(staged, Some(metadata.uid()), Some(metadata.gid())).or_else(|error| {
                let own = created.uid() == metadata.uid();
                if own && group_has_no_say(metadata.mode()) {
                    Ok(())
                } else {
                    Err(error)
                }
            })?;
        }
        copy_extended(target, staged_path)?;
        staged
            .set_permissions(metadata.permissions())
            .or_else(|error| {
                let is_right = staged.metadata()?.mode() == metadata.mode();
                is_right.then_some(()).ok_or(error)
            })
    }

    #[cfg(target_os = "linux")]
    fn copy_extended(target: &Path, staged: &Path) -> io::Result<()> {
        let wanted: Vec<_> = match xattr::list(target) {
            Ok(names) => names.collect(),
            Err(error) if error.kind() == io::ErrorKind::Unsupported => return Ok(()),
            Err(error) => return Err(error),
        };
        for name in xattr::list(staged)?.filter(|name| !wanted.contains(name)) {
            xattr::remove(staged, name)?;
        }
        for name in wanted {
            let value = xattr::get(target, &name)?.unwrap_or_default();
            if xattr::get(staged, &name)?.as_ref() != Some(&value) {
                xattr::set(staged, &name, &value)?;
            }
        }
        Ok(())
    }

    #[cfg(not(target_os = "linux"))]
    const fn copy_extended(_: &Path, _: &Path) -> io::Result<()> {
        Ok(())
    }

    #[cfg(target_os = "linux")]
    pub(super) const fn copy_whole(_: &Path, _: &Path) -> io::Result<()> {
        Ok(())
    }

    #[cfg(not(target_os = "linux"))]
    pub(super) fn copy_whole(target: &Path, staged: &Path) -> io::Result<()> {
        std::fs::copy(target, staged).map(drop)
    }

    pub(super) fn same_state(one: &Metadata, other: &Metadata) -> bool {
        (one.ctime(), one.ctime_nsec()) == (other.ctime(), other.ctime_nsec())
    }

    pub(super) fn hold(target: &Path) -> Option<File> {
        File::open(target).ok()
    }

    pub(super) fn same_file(one: &Metadata, other: &Metadata) -> bool {
        let marks = |file: &Metadata| (file.dev(), file.ino(), file.mode(), file.uid(), file.gid());
        marks(one) == marks(other)
    }

    pub(super) fn same_owner(wanted: &Metadata, created: &Metadata) -> bool {
        (created.uid(), created.gid()) == (wanted.uid(), wanted.gid())
    }

    pub(super) fn move_over(staged: &Path, target: &Path) -> io::Result<()> {
        std::fs::rename(staged, target)
    }

    pub(super) fn while_held(write: impl Fn() -> io::Result<()>) -> io::Result<()> {
        write()
    }

    #[cfg(test)]
    mod tests {
        use super::{first_mode, group_has_no_say};

        #[test]
        fn a_staged_file_starts_with_the_mode_it_needs_and_opens_to_nobody_else() {
            for (mode, first) in [
                (0o100_644, 0o644),
                (0o755, 0o755),
                (0o600, 0o600),
                (0o444, 0o644),
                (0o640, 0o600),
                (0o604, 0o600),
                (0o664, 0o644),
                (0o6755, 0o755),
            ] {
                assert_eq!(first_mode(mode), first, "{mode:o}");
            }
        }

        #[test]
        fn only_a_group_with_the_rights_of_everyone_can_change() {
            for mode in [0o644, 0o755, 0o600, 0o100_644] {
                assert!(group_has_no_say(mode), "{mode:o}");
            }
            for mode in [0o640, 0o664, 0o604, 0o750, 0o2755] {
                assert!(!group_has_no_say(mode), "{mode:o}");
            }
        }
    }
}

#[cfg(windows)]
mod platform {
    use std::os::windows::fs::{MetadataExt as _, OpenOptionsExt as _};

    use super::{Duration, ErrorKind, File, Metadata, OpenOptions, Path, io};

    const DELETE: u32 = 0x1_0000;
    const SHARING_VIOLATION: i32 = 32;
    const PAUSES: [u64; 6] = [10, 20, 40, 80, 160, 320];

    const HIDDEN: u32 = 0x2;
    const SYSTEM: u32 = 0x4;
    const ARCHIVE: u32 = 0x20;
    const NOT_CONTENT_INDEXED: u32 = 0x2000;

    pub(super) fn carry_attributes(options: &mut OpenOptions, metadata: &Metadata) {
        options.attributes(
            metadata.file_attributes() & (HIDDEN | SYSTEM | ARCHIVE | NOT_CONTENT_INDEXED),
        );
    }

    pub(super) fn sync(file: &File) -> io::Result<()> {
        file.sync_data()
    }

    pub(super) fn copy_attributes(_: &Path, _: &Metadata, _: &File, _: &Path) -> io::Result<()> {
        Ok(())
    }

    pub(super) const fn copy_whole(_: &Path, _: &Path) -> io::Result<()> {
        Ok(())
    }

    pub(super) const fn same_state(_: &Metadata, _: &Metadata) -> bool {
        true
    }

    pub(super) const fn hold(_: &Path) -> Option<File> {
        None
    }

    pub(super) fn same_file(one: &Metadata, other: &Metadata) -> bool {
        one.file_attributes() == other.file_attributes()
    }

    pub(super) const fn same_owner(_: &Metadata, _: &Metadata) -> bool {
        true
    }

    pub(super) fn move_over(staged: &Path, target: &Path) -> io::Result<()> {
        let (Some(from), Some(to)) = (staged.to_str(), target.to_str()) else {
            return Err(ErrorKind::InvalidInput.into());
        };
        if let Err(error) = OpenOptions::new().access_mode(DELETE).open(target)
            && is_held(&error)
        {
            return Err(error);
        }
        let replaced = winsafe::ReplaceFile(to, from, None, winsafe::co::REPLACEFILE::default());
        let Err(refused) = replaced else {
            return Ok(());
        };
        if target.try_exists().unwrap_or(false) {
            return Err(io::Error::from_raw_os_error(refused.raw().cast_signed()));
        }
        std::fs::rename(staged, target)
    }

    fn is_held(error: &io::Error) -> bool {
        error.raw_os_error() == Some(SHARING_VIOLATION)
    }

    pub(super) fn while_held(write: impl Fn() -> io::Result<()>) -> io::Result<()> {
        for pause in PAUSES {
            match write() {
                Err(error) if is_held(&error) => {
                    std::thread::sleep(Duration::from_millis(pause));
                }
                written => return written,
            }
        }
        write()
    }
}
