use std::fs::{File, Metadata, OpenOptions};
use std::io;
use std::os::windows::fs::{MetadataExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};

use tempfile::{NamedTempFile, TempPath};
use winapi_util::file::{Information, information};

pub(crate) use crate::locked::is_locked as is_in_use;
use crate::locked::{
    BUSY, Limit, WAITS, beside_own_replacements, between_own_replacements, is_busy, moving,
    replacing,
};
use crate::swap::Exchange;

const FILE_READ_ONLY: u32 = 0x1;
const HIDDEN: u32 = 0x2;
const SYSTEM: u32 = 0x4;
const ARCHIVE: u32 = 0x20;
const NOT_CONTENT_INDEXED: u32 = 0x2000;

const READ_ATTRIBUTES: u32 = 0x80;
const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const BACKUP_SEMANTICS: u32 = 0x0200_0000;
const SHARE_READ_AND_DELETE: u32 = 0x1 | 0x4;

const INVALID_FUNCTION: i32 = 1;
const ACCESS_DENIED: i32 = 5;
const NOT_SUPPORTED: i32 = 50;
const UNABLE_TO_MOVE_REPLACEMENT_2: i32 = 1177;

pub(crate) fn carry_attributes(options: &mut OpenOptions, _: &Path, metadata: &Metadata) {
    _ = options
        .attributes(metadata.file_attributes() & (HIDDEN | SYSTEM | ARCHIVE | NOT_CONTENT_INDEXED));
}

pub(crate) fn sync(file: &File) -> io::Result<()> {
    file.sync_data()
}

pub(crate) fn copy_attributes(_: &Path, _: &Metadata, _: &File, _: &Path) -> io::Result<()> {
    Ok(())
}

pub(crate) const fn copy_whole(_: &Path, _: &Path) -> io::Result<()> {
    Ok(())
}

pub(crate) struct Seen {
    metadata: Metadata,
    found: Information,
}

pub(crate) type Identity = (u64, u64);

impl Seen {
    pub(crate) fn identity(&self) -> Identity {
        (self.found.volume_serial_number(), self.found.file_index())
    }

    pub(crate) fn has_other_names(&self) -> bool {
        self.found.number_of_links() > 1
    }

    pub(crate) fn at(path: &Path) -> io::Result<Self> {
        let file = OpenOptions::new()
            .access_mode(READ_ATTRIBUTES)
            .custom_flags(OPEN_REPARSE_POINT | BACKUP_SEMANTICS)
            .open(path)?;
        Self::of(&file)
    }

    pub(crate) fn behind(path: &Path) -> io::Result<Self> {
        let file = OpenOptions::new()
            .access_mode(READ_ATTRIBUTES)
            .custom_flags(BACKUP_SEMANTICS)
            .open(path)?;
        Self::of(&file)
    }

    pub(crate) fn of(file: &File) -> io::Result<Self> {
        Ok(Self {
            metadata: file.metadata()?,
            found: information(file)?,
        })
    }

    pub(crate) const fn metadata(&self) -> &Metadata {
        &self.metadata
    }

    pub(crate) fn same_rights(&self, other: &Self) -> bool {
        let rights = |file: &Metadata| file.file_attributes() & (FILE_READ_ONLY | HIDDEN | SYSTEM);
        rights(&self.metadata) == rights(&other.metadata)
    }

    pub(crate) fn same_file(&self, other: &Self) -> bool {
        self.identity() == other.identity() && self.same_rights(other)
    }

    pub(crate) fn same_state(&self, other: &Self) -> bool {
        let state = |found: &Information| {
            (
                found.file_size(),
                found.last_write_time(),
                found.number_of_links(),
            )
        };
        state(&self.found) == state(&other.found)
    }
}

fn is_busy_or_denied(code: i32) -> bool {
    is_busy(code) || code == ACCESS_DENIED
}

fn insist<T>(busy: impl Fn(i32) -> bool, act: impl Fn() -> io::Result<T>) -> io::Result<T> {
    for wait in WAITS {
        match act() {
            Err(error) if error.raw_os_error().is_some_and(&busy) => std::thread::sleep(wait),
            done => return done,
        }
    }
    act()
}

pub(crate) fn patient<T>(act: impl Fn() -> io::Result<T>) -> io::Result<T> {
    insist(is_busy, act)
}

static LIMIT: Limit = Limit::of_a_run();

pub(crate) fn once_let_go<T>(path: &Path, open: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    LIMIT.wait(path, open)
}

pub(crate) fn once_in_place<T>(path: &Path, look: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    beside_own_replacements(path, look)
}

pub(crate) fn canonicalize(path: &Path) -> io::Result<PathBuf> {
    once_in_place(path, || {
        between_own_replacements(|| std::fs::canonicalize(path))
    })
}

pub(crate) fn refusals() -> impl Iterator<Item = io::Error> {
    BUSY.into_iter().map(io::Error::from_raw_os_error)
}

pub(crate) const fn within_limit(_: usize) -> io::Result<()> {
    Ok(())
}

pub(crate) fn hold(_: File) -> Option<File> {
    None
}

pub(crate) const fn lock(_: &File) {}

pub(crate) fn open_alone(path: &Path) -> io::Result<File> {
    patient(|| {
        OpenOptions::new()
            .read(true)
            .share_mode(SHARE_READ_AND_DELETE)
            .open(path)
    })
}

pub(crate) struct Rights;

impl Rights {
    pub(crate) fn of(_: &File, _: Seen) -> Self {
        Self
    }

    pub(crate) fn try_on(&self, _: &Path, _: &NamedTempFile) -> io::Result<()> {
        Ok(())
    }

    pub(crate) fn keep(&self, _: &File) -> io::Result<()> {
        Ok(())
    }
}

pub(crate) fn open_to_rewrite(path: &Path) -> io::Result<File> {
    patient(|| {
        OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(SHARE_READ_AND_DELETE)
            .open(path)
    })
}

pub(crate) const fn same_owner(_: &Metadata, _: &Metadata) -> bool {
    true
}

pub(crate) fn discard(old: &Path) -> io::Result<()> {
    insist(is_busy_or_denied, || std::fs::remove_file(old))
}

pub(crate) fn link_to(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::ErrorKind::CrossesDevices.into())
}

pub(crate) fn exchange(staged: &mut TempPath, target: &Path, old: &Path) -> io::Result<Exchange> {
    moving(target, || replace_and_keep(staged, target, old))
}

fn replace_and_keep(staged: &mut TempPath, target: &Path, old: &Path) -> io::Result<Exchange> {
    let (Some(from), Some(to), Some(kept)) = (staged.to_str(), target.to_str(), old.to_str())
    else {
        return Err(io::ErrorKind::InvalidInput.into());
    };
    let replaced = insist(
        |code| is_busy_or_denied(code) || (code == UNABLE_TO_MOVE_REPLACEMENT_2 && !old.exists()),
        || {
            let flags = winsafe::co::REPLACEFILE::default();
            replacing(|| winsafe::ReplaceFile(to, from, Some(kept), flags))
                .map_err(os_error)
                .inspect_err(|error| {
                    if error.raw_os_error() == Some(UNABLE_TO_MOVE_REPLACEMENT_2) {
                        drop(move_new(old, target));
                    }
                })
        },
    );
    match replaced {
        Ok(()) => {
            staged.disable_cleanup(true);
            *staged = TempPath::try_from_path(old)?;
            Ok(Exchange::Done)
        }
        Err(error) if old.exists() => {
            let mut old = TempPath::try_from_path(old)?;
            old.disable_cleanup(true);
            Ok(Exchange::Stuck(old, error))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound && staged.exists() => {
            Ok(Exchange::Gone)
        }
        Err(error) if matches!(error.raw_os_error(), Some(INVALID_FUNCTION | NOT_SUPPORTED)) => {
            Ok(Exchange::Unsupported)
        }
        Err(error) => Err(error),
    }
}

pub(crate) fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    let (Some(from), Some(to)) = (from.to_str(), to.to_str()) else {
        return Err(io::ErrorKind::InvalidInput.into());
    };
    insist(is_busy_or_denied, || {
        let flags = winsafe::co::MOVEFILE::default();
        replacing(|| winsafe::MoveFileEx(from, Some(to), flags)).map_err(os_error)
    })
}

fn os_error(error: winsafe::co::ERROR) -> io::Error {
    io::Error::from_raw_os_error(error.raw().cast_signed())
}

pub(crate) fn trade(edit: &mut TempPath, target: &Path) -> io::Result<Exchange> {
    moving(target, || trade_names(edit, target))
}

fn trade_names(edit: &mut TempPath, target: &Path) -> io::Result<Exchange> {
    let other = if edit.extension().is_some_and(|end| end == "old") {
        edit.with_extension("new")
    } else {
        edit.with_extension("old")
    };
    match move_new(target, &other) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Exchange::Gone),
        moved => moved?,
    }
    if let Err(error) = move_new(edit, target) {
        return match move_new(&other, target) {
            Ok(()) => Err(error),
            Err(again) => Err(io::Error::other(format!(
                "{error}, then {again}; another text is in {}",
                other.display()
            ))),
        };
    }
    *edit = TempPath::try_from_path(other)?;
    Ok(Exchange::Done)
}
