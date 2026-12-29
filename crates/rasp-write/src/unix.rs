use std::fs::{File, Metadata, OpenOptions, TryLockError};
use std::io;
use std::os::unix::fs::{MetadataExt as _, fchown};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use nix::sys::resource::{Resource, getrlimit};
use tempfile::{NamedTempFile, TempPath};

use crate::swap::{Exchange, kept, old_name};
use crate::{parent, permit};

const OWN: u32 = 0o600;

pub(crate) fn carry_attributes(options: &mut OpenOptions, target: &Path, metadata: &Metadata) {
    let mode = if has_access_list(target) {
        OWN
    } else {
        first_mode(metadata.mode())
    };
    permit(options, mode);
}

#[cfg(target_os = "linux")]
fn has_access_list(target: &Path) -> bool {
    xattr::get(target, "system.posix_acl_access").is_ok_and(|list| list.is_some())
}

#[cfg(not(target_os = "linux"))]
const fn has_access_list(_: &Path) -> bool {
    false
}

const fn first_mode(mode: u32) -> u32 {
    let everyone = (mode >> 3) & mode & 0o7;
    (mode & 0o700) | OWN | (everyone << 3) | everyone
}

#[cfg(not(target_vendor = "apple"))]
pub(crate) fn sync(file: &File) -> io::Result<()> {
    file.sync_data()
}

#[cfg(target_vendor = "apple")]
pub(crate) fn sync(file: &File) -> io::Result<()> {
    use nix::fcntl::{FcntlArg, fcntl};
    fcntl(file, FcntlArg::F_BARRIERFSYNC)
        .map(drop)
        .or_else(|_| file.sync_data())
}

const fn group_has_no_say(mode: u32) -> bool {
    const SET_GROUP: u32 = 0o2000;
    (mode >> 3) & 0o7 == mode & 0o7 && mode & SET_GROUP == 0
}

pub(crate) fn copy_attributes(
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
pub(crate) const fn copy_whole(_: &Path, _: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn copy_whole(target: &Path, staged: &Path) -> io::Result<()> {
    std::fs::copy(target, staged).map(drop)
}

pub(crate) type Identity = (u64, u64);

#[derive(Debug)]
pub(crate) struct Seen(Metadata);

impl Seen {
    pub(crate) fn identity(&self) -> Identity {
        (self.0.dev(), self.0.ino())
    }

    pub(crate) fn has_other_names(&self) -> bool {
        self.0.nlink() > 1
    }

    pub(crate) fn at(path: &Path) -> io::Result<Self> {
        std::fs::symlink_metadata(path).map(Self)
    }

    pub(crate) fn behind(path: &Path) -> io::Result<Self> {
        std::fs::metadata(path).map(Self)
    }

    pub(crate) fn of(file: &File) -> io::Result<Self> {
        file.metadata().map(Self)
    }

    pub(crate) const fn metadata(&self) -> &Metadata {
        &self.0
    }

    pub(crate) fn same_rights(&self, other: &Self) -> bool {
        let rights = |file: &Metadata| (file.mode(), file.uid(), file.gid());
        rights(&self.0) == rights(&other.0)
    }

    pub(crate) fn same_file(&self, other: &Self) -> bool {
        self.identity() == other.identity() && self.same_rights(other)
    }

    pub(crate) fn same_state(&self, other: &Self) -> bool {
        let times = |file: &Metadata| {
            (
                (file.mtime(), file.mtime_nsec()),
                (file.ctime(), file.ctime_nsec()),
            )
        };
        self.0.len() == other.0.len() && times(&self.0) == times(&other.0)
    }
}

#[derive(Debug)]
pub(crate) struct Rights {
    metadata: Metadata,
    capability: Option<Vec<u8>>,
}

impl Rights {
    pub(crate) fn of(file: &File, seen: Seen) -> Self {
        Self {
            metadata: seen.0,
            capability: capability(file),
        }
    }

    fn are_lost_in_a_write(&self) -> bool {
        const AS_ANOTHER: u32 = 0o6000;
        self.metadata.mode() & AS_ANOTHER != 0 || self.capability.is_some()
    }

    pub(crate) fn try_on(&self, target: &Path, copy: &NamedTempFile) -> io::Result<()> {
        if self.are_lost_in_a_write() {
            copy_attributes(target, &self.metadata, copy.as_file(), copy.path())?;
        }
        Ok(())
    }

    pub(crate) fn keep(&self, file: &File) -> io::Result<()> {
        if !self.are_lost_in_a_write() {
            return Ok(());
        }
        file.set_permissions(self.metadata.permissions())?;
        if let Some(capability) = &self.capability {
            give_capability(file, capability)?;
        }
        if file.metadata()?.mode() == self.metadata.mode() {
            Ok(())
        } else {
            Err(io::Error::other("its permissions could not be kept"))
        }
    }
}

#[cfg(target_os = "linux")]
const CAPABILITY: &str = "security.capability";

#[cfg(target_os = "linux")]
fn capability(file: &File) -> Option<Vec<u8>> {
    xattr::FileExt::get_xattr(file, CAPABILITY).ok().flatten()
}

#[cfg(target_os = "linux")]
fn give_capability(file: &File, capability: &[u8]) -> io::Result<()> {
    xattr::FileExt::set_xattr(file, CAPABILITY, capability)
}

#[cfg(not(target_os = "linux"))]
const fn capability(_: &File) -> Option<Vec<u8>> {
    None
}

#[cfg(not(target_os = "linux"))]
const fn give_capability(_: &File, _: &[u8]) -> io::Result<()> {
    Ok(())
}

pub(crate) fn open_to_rewrite(path: &Path) -> io::Result<File> {
    OpenOptions::new().read(true).write(true).open(path)
}

pub(crate) fn patient<T>(act: impl Fn() -> io::Result<T>) -> io::Result<T> {
    act()
}

pub(crate) fn once_let_go<T>(_: &Path, mut open: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    open()
}

pub(crate) fn once_in_place<T>(_: &Path, mut look: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    look()
}

pub(crate) fn canonicalize(path: &Path) -> io::Result<PathBuf> {
    std::fs::canonicalize(path)
}

pub(crate) fn refusals() -> impl Iterator<Item = io::Error> {
    use nix::errno::Errno;
    [Errno::EMFILE, Errno::ENFILE]
        .into_iter()
        .map(io::Error::from)
}

pub(crate) fn within_limit(size: usize) -> io::Result<()> {
    let (limit, _) = getrlimit(Resource::RLIMIT_FSIZE)?;
    if u64::try_from(size).is_ok_and(|size| size <= limit) {
        Ok(())
    } else {
        Err(nix::errno::Errno::EFBIG.into())
    }
}

pub(crate) const fn is_in_use(_: &io::Error) -> bool {
    false
}

pub(crate) const fn hold(file: File) -> Option<File> {
    Some(file)
}

pub(crate) fn lock(file: &File) {
    static GIVEN_UP: AtomicBool = AtomicBool::new(false);
    let mut wait = Duration::from_micros(50);
    while !GIVEN_UP.load(Ordering::Relaxed)
        && matches!(file.try_lock(), Err(TryLockError::WouldBlock))
    {
        if wait > Duration::from_millis(200) {
            GIVEN_UP.store(true, Ordering::Relaxed);
        }
        std::thread::sleep(wait);
        wait *= 2;
    }
}

pub(crate) fn open_alone(path: &Path) -> io::Result<File> {
    File::open(path)
}

pub(crate) fn same_owner(wanted: &Metadata, created: &Metadata) -> bool {
    (created.uid(), created.gid()) == (wanted.uid(), wanted.gid())
}

#[cfg(any(target_os = "linux", target_os = "android", target_vendor = "apple"))]
pub(crate) fn exchange(staged: &mut TempPath, target: &Path, old: &Path) -> io::Result<Exchange> {
    std::fs::rename(&*staged, old)?;
    staged.disable_cleanup(true);
    *staged = TempPath::try_from_path(old)?;
    trade(staged, target)
}

#[cfg(any(target_os = "linux", target_os = "android", target_vendor = "apple"))]
pub(crate) fn trade(staged: &mut TempPath, target: &Path) -> io::Result<Exchange> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    use rustix::io::Errno;

    match renameat_with(CWD, &**staged, CWD, target, RenameFlags::EXCHANGE) {
        Ok(()) => Ok(Exchange::Done),
        Err(Errno::NOENT) if staged.exists() => Ok(Exchange::Gone),
        Err(Errno::INVAL | Errno::NOSYS | Errno::OPNOTSUPP | Errno::PERM) => {
            Ok(Exchange::Unsupported)
        }
        Err(error) if error == Errno::NOTSUP => Ok(Exchange::Unsupported),
        Err(error) => Err(error.into()),
    }
}

#[cfg(not(any(target_os = "linux", target_os = "android", target_vendor = "apple")))]
pub(crate) fn exchange(_: &mut TempPath, _: &Path, _: &Path) -> io::Result<Exchange> {
    Ok(Exchange::Unsupported)
}

#[cfg(not(any(target_os = "linux", target_os = "android", target_vendor = "apple")))]
pub(crate) fn trade(_: &mut TempPath, _: &Path) -> io::Result<Exchange> {
    Ok(Exchange::Unsupported)
}

#[cfg(any(target_os = "linux", target_os = "android", target_vendor = "apple"))]
pub(crate) fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    use rustix::io::Errno;

    match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        Err(error)
            if [
                Errno::INVAL,
                Errno::NOSYS,
                Errno::OPNOTSUPP,
                Errno::NOTSUP,
                Errno::PERM,
            ]
            .contains(&error) =>
        {
            move_by_link(from, to, &|| {})
        }
        moved => moved.map_err(io::Error::from),
    }
}

#[cfg(not(any(target_os = "linux", target_os = "android", target_vendor = "apple")))]
pub(crate) fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    move_by_link(from, to, &|| {})
}

fn move_by_link(from: &Path, to: &Path, pause: &dyn Fn()) -> io::Result<()> {
    if std::fs::symlink_metadata(to).is_ok() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    let out = old_name(parent(to))?;
    std::fs::rename(from, &out)?;
    pause();
    let Err(error) = link_new(&out, to) else {
        return Ok(());
    };
    match link_new(&out, from) {
        Ok(()) => Err(error),
        Err(_) => Err(kept(&out, &error.to_string())),
    }
}

fn link_new(from: &Path, to: &Path) -> io::Result<()> {
    match std::fs::hard_link(from, to) {
        Ok(()) => std::fs::remove_file(from),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Err(error),
        Err(_) if std::fs::symlink_metadata(to).is_ok() => Err(io::ErrorKind::AlreadyExists.into()),
        Err(_) => std::fs::rename(from, to),
    }
}

pub(crate) fn discard(old: &Path) -> io::Result<()> {
    std::fs::remove_file(old)
}

pub(crate) fn link_to(target: &Path, link: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::ErrorKind;
    use std::path::Path;

    use super::{first_mode, group_has_no_say, move_by_link};

    fn save_beside(path: &Path, text: &str) {
        let other = path.with_extension("editor");
        fs::write(&other, text).unwrap();
        fs::rename(&other, path).unwrap();
    }

    #[test]
    fn a_save_during_a_move_by_link_stays() {
        let folder = tempfile::tempdir().unwrap();
        let (from, to) = (folder.path().join("a.txt"), folder.path().join("b.txt"));
        fs::write(&from, "old").unwrap();
        move_by_link(&from, &to, &|| save_beside(&from, "typed")).unwrap();
        assert_eq!(fs::read_to_string(&from).unwrap(), "typed");
        assert_eq!(fs::read_to_string(&to).unwrap(), "old");
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 2);
    }

    #[test]
    fn a_move_by_link_never_replaces_a_text() {
        let folder = tempfile::tempdir().unwrap();
        let (from, to) = (folder.path().join("a.txt"), folder.path().join("b.txt"));
        fs::write(&from, "old").unwrap();
        let error = move_by_link(&from, &to, &|| save_beside(&to, "typed")).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(&from).unwrap(), "old");
        assert_eq!(fs::read_to_string(&to).unwrap(), "typed");
        let error = move_by_link(&from, &to, &|| {}).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::AlreadyExists);
        fs::remove_file(&to).unwrap();
        let both = || {
            save_beside(&from, "second");
            save_beside(&to, "typed");
        };
        let error = move_by_link(&from, &to, &both).unwrap_err().to_string();
        assert!(error.contains(".old"), "{error}");
        assert_eq!(fs::read_to_string(&from).unwrap(), "second");
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 3);
    }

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
