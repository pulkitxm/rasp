use std::fs::{File, Metadata, OpenOptions};
use std::io::{self, ErrorKind, Write as _};
use std::path::Path;
use std::sync::{OnceLock, PoisonError, RwLock, RwLockWriteGuard};

use tempfile::{NamedTempFile, TempPath};

pub const HELD: &str = "another program is still writing it, so it was left alone";
pub const KEPT: &str = "what it held for a moment is now in";

static WRITING: RwLock<()> = RwLock::new(());
static GUARD: OnceLock<Guard> = OnceLock::new();

pub type Guard = fn(at: &Path, target: &Path) -> io::Result<()>;

pub fn ask_before_each_replacement(guard: Guard) {
    _ = GUARD.set(guard);
}

pub fn wait_and_block() -> RwLockWriteGuard<'static, ()> {
    WRITING.write().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug, Clone, Copy)]
struct Read<'a> {
    text: &'a [u8],
    guard: Option<Guard>,
}

pub fn replace(path: &Path, contents: impl AsRef<[u8]>) -> io::Result<()> {
    write(path, None, contents.as_ref())
}

pub fn replace_unchanged(
    path: &Path,
    read: impl AsRef<[u8]>,
    contents: impl AsRef<[u8]>,
) -> io::Result<()> {
    let read = Read {
        text: read.as_ref(),
        guard: GUARD.get().copied(),
    };
    write(path, Some(read), contents.as_ref())
}

pub fn put_back(path: &Path, read: impl AsRef<[u8]>, contents: impl AsRef<[u8]>) -> io::Result<()> {
    let read = Read {
        text: read.as_ref(),
        guard: None,
    };
    write(path, Some(read), contents.as_ref())
}

fn holds(path: &Path, read: &[u8], contents: &[u8]) -> io::Result<bool> {
    let now = std::fs::read(path)?;
    if now == contents {
        return Ok(true);
    }
    if now == read {
        return Ok(false);
    }
    Err(changed())
}

fn changed() -> io::Error {
    io::Error::other(
        "the file changed while rasp was running, so it was left alone; run rasp again",
    )
}

fn write(path: &Path, read: Option<Read<'_>>, contents: &[u8]) -> io::Result<()> {
    let _writing = WRITING.read().unwrap_or_else(PoisonError::into_inner);
    if let Some(read) = read
        && holds(path, read.text, contents)?
    {
        return Ok(());
    }
    let target = match std::fs::canonicalize(path) {
        Ok(target) => target,
        Err(error) if error.kind() == ErrorKind::NotFound => return create(path, contents),
        Err(error) if std::fs::symlink_metadata(path)?.is_symlink() => return Err(error),
        Err(_) => path.to_path_buf(),
    };
    let file = OpenOptions::new().write(true).open(&target)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return (&file).write_all(contents);
    }
    drop(file);
    swap(&target, &metadata, read, contents).map_err(|error| {
        if error.kind() == ErrorKind::PermissionDenied {
            io::Error::new(
                error.kind(),
                format!("it cannot be replaced in one step: {error}"),
            )
        } else {
            error
        }
    })
}

fn create(path: &Path, contents: &[u8]) -> io::Result<()> {
    let mut path = path.to_path_buf();
    while let Ok(target) = std::fs::read_link(&path) {
        path = parent(&path).join(target);
    }
    let mut staged = beside(parent(&path), |options| permit(options, 0o666))?;
    staged.write_all(contents)?;
    settle(staged.as_file())?;
    staged.persist(&path).map(drop).map_err(|error| error.error)
}

fn swap(
    target: &Path,
    metadata: &Metadata,
    read: Option<Read<'_>>,
    contents: &[u8],
) -> io::Result<()> {
    let staged = beside(parent(target), |options| {
        platform::carry_attributes(options, metadata);
    })?;
    platform::copy_attributes(target, metadata, staged.as_file(), staged.path())?;
    staged.as_file().set_len(0)?;
    staged.as_file().write_all(contents)?;
    settle(staged.as_file())?;
    let staged = staged.into_temp_path();
    let Some(read) = read else {
        return platform::rename(staged, target);
    };
    if let Some(guard) = read.guard {
        guard(target, target)?;
    }
    if holds(target, read.text, contents)? {
        return Ok(());
    }
    exchange(staged, target, read, contents)
}

#[cfg(any(target_os = "linux", target_vendor = "apple"))]
fn exchange(
    mut staged: TempPath,
    target: &Path,
    read: Read<'_>,
    contents: &[u8],
) -> io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    use rustix::io::Errno;

    let swap = |staged: &Path| renameat_with(CWD, staged, CWD, target, RenameFlags::EXCHANGE);
    match swap(&staged) {
        Err(Errno::INVAL | Errno::NOSYS | Errno::NOTSUP | Errno::PERM) => {
            return platform::rename(staged, target);
        }
        swapped => swapped?,
    }
    staged.disable_cleanup(true);
    let lost = |error: io::Error| {
        io::Error::other(format!(
            "the file changed while rasp was running, and {KEPT} {}: {error}",
            staged.display()
        ))
    };
    let is_open = |at: &Path| read.guard.map_or(Ok(()), |guard| guard(at, target));
    let is_known = |text: &[u8]| text == read.text || text == contents;
    let mut displaced = std::fs::read(&staged).map_err(lost)?;
    let mut allowed = Ok(());
    if is_known(&displaced) {
        allowed = is_open(&staged);
        displaced = std::fs::read(&staged).map_err(lost)?;
    }
    let is_same = is_known(&displaced);
    if !is_same || allowed.is_err() {
        let mut placed = contents.to_vec();
        loop {
            swap(&staged).map_err(|error| lost(error.into()))?;
            let now = std::fs::read(&staged).map_err(lost)?;
            if now == placed {
                break;
            }
            placed = std::mem::replace(&mut displaced, now);
        }
        if !is_known(&placed) {
            return Err(lost(changed()));
        }
        is_open(&staged).map_err(lost)?;
    }
    staged.disable_cleanup(false);
    allowed?;
    if is_same { Ok(()) } else { Err(changed()) }
}

#[cfg(not(any(target_os = "linux", target_vendor = "apple")))]
fn exchange(staged: TempPath, target: &Path, _: Read<'_>, _: &[u8]) -> io::Result<()> {
    platform::rename(staged, target)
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

fn beside(directory: &Path, prepare: impl Fn(&mut OpenOptions)) -> io::Result<NamedTempFile> {
    tempfile::Builder::new()
        .prefix(".rasp-")
        .suffix(".tmp")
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

    use super::{File, Metadata, OpenOptions, Path, TempPath, io, permit};

    pub(super) fn carry_attributes(options: &mut OpenOptions, _: &Metadata) {
        permit(options, 0o600);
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
        staged.set_permissions(metadata.permissions())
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
    fn copy_extended(target: &Path, staged: &Path) -> io::Result<()> {
        std::fs::copy(target, staged).map(drop)
    }

    pub(super) fn rename(staged: TempPath, target: &Path) -> io::Result<()> {
        staged.persist(target).map_err(|error| error.error)
    }

    #[cfg(test)]
    mod tests {
        use super::group_has_no_say;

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

    use super::{ErrorKind, File, Metadata, OpenOptions, Path, TempPath, io};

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

    pub(super) fn rename(staged: TempPath, target: &Path) -> io::Result<()> {
        let (Some(from), Some(to)) = (staged.to_str(), target.to_str()) else {
            return Err(ErrorKind::InvalidInput.into());
        };
        let replaced = winsafe::ReplaceFile(to, from, None, winsafe::co::REPLACEFILE::default());
        if replaced.is_ok() {
            return Ok(());
        }
        if target.try_exists().unwrap_or(false) {
            return Err(io::Error::other("the file could not be replaced"));
        }
        staged.persist(target).map_err(|mut failed| {
            failed.path.disable_cleanup(true);
            failed.error
        })
    }
}
