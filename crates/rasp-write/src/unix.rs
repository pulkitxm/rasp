use std::fs::{File, Metadata, OpenOptions, TryLockError};
use std::io;
use std::os::unix::fs::{MetadataExt as _, fchown};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tempfile::TempPath;

use crate::permit;
use crate::swap::Exchange;

pub(crate) fn carry_attributes(options: &mut OpenOptions, metadata: &Metadata) {
    permit(options, first_mode(metadata.mode()));
}

const fn first_mode(mode: u32) -> u32 {
    let everyone = (mode >> 3) & mode & 0o7;
    (mode & 0o700) | 0o600 | (everyone << 3) | everyone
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

#[derive(Debug)]
pub(crate) struct Seen(Metadata);

impl Seen {
    pub(crate) fn at(path: &Path) -> io::Result<Self> {
        std::fs::symlink_metadata(path).map(Self)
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
        let place = |file: &Metadata| (file.dev(), file.ino());
        place(&self.0) == place(&other.0) && self.same_rights(other)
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

pub(crate) fn patient<T>(act: impl Fn() -> io::Result<T>) -> io::Result<T> {
    act()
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
pub(crate) fn exchange(staged: &mut TempPath, target: &Path) -> io::Result<Exchange> {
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
pub(crate) fn exchange(_: &mut TempPath, _: &Path) -> io::Result<Exchange> {
    Ok(Exchange::Unsupported)
}

#[cfg(any(target_os = "linux", target_os = "android", target_vendor = "apple"))]
pub(crate) fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    use rustix::io::Errno;

    match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        Err(error)
            if [Errno::INVAL, Errno::NOSYS, Errno::OPNOTSUPP, Errno::NOTSUP].contains(&error) =>
        {
            link_new(from, to)
        }
        moved => moved.map_err(io::Error::from),
    }
}

#[cfg(not(any(target_os = "linux", target_os = "android", target_vendor = "apple")))]
pub(crate) fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    link_new(from, to)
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

pub(crate) fn trade(edit: &mut TempPath, target: &Path) -> io::Result<Exchange> {
    exchange(edit, target)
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
