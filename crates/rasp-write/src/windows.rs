use std::fs::{File, Metadata, OpenOptions};
use std::io;
use std::os::windows::fs::{MetadataExt as _, OpenOptionsExt as _};
use std::path::Path;
use std::time::Duration;

use tempfile::TempPath;
use winapi_util::file::{Information, information};

const HIDDEN: u32 = 0x2;
const SYSTEM: u32 = 0x4;
const ARCHIVE: u32 = 0x20;
const NOT_CONTENT_INDEXED: u32 = 0x2000;

const READ_ATTRIBUTES: u32 = 0x80;
const SHARE_READ_AND_DELETE: u32 = 0x1 | 0x4;

const ACCESS_DENIED: i32 = 5;
const SHARING_VIOLATION: i32 = 32;
const LOCK_VIOLATION: i32 = 33;
const UNABLE_TO_REMOVE_REPLACED: i32 = 1175;
const UNABLE_TO_MOVE_REPLACEMENT: i32 = 1176;
const UNABLE_TO_MOVE_REPLACEMENT_2: i32 = 1177;
const USER_MAPPED_FILE: i32 = 1224;

const WAITS: [Duration; 5] = [
    Duration::from_millis(10),
    Duration::from_millis(20),
    Duration::from_millis(40),
    Duration::from_millis(80),
    Duration::from_millis(160),
];

pub(crate) fn carry_attributes(options: &mut OpenOptions, metadata: &Metadata) {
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

impl Seen {
    pub(crate) fn at(path: &Path) -> io::Result<Self> {
        let file = OpenOptions::new().access_mode(READ_ATTRIBUTES).open(path)?;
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

    pub(crate) fn same_file(&self, other: &Self) -> bool {
        let marks = |found: &Information| {
            (
                found.volume_serial_number(),
                found.file_index(),
                found.file_attributes(),
            )
        };
        marks(&self.found) == marks(&other.found)
    }

    pub(crate) fn same_state(&self, other: &Self) -> bool {
        let state = |found: &Information| (found.file_size(), found.last_write_time());
        state(&self.found) == state(&other.found)
    }
}

const fn is_busy(code: i32) -> bool {
    matches!(
        code,
        SHARING_VIOLATION
            | LOCK_VIOLATION
            | UNABLE_TO_REMOVE_REPLACED
            | UNABLE_TO_MOVE_REPLACEMENT
            | USER_MAPPED_FILE
    )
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

pub(crate) fn open_alone(path: &Path) -> io::Result<File> {
    patient(|| {
        OpenOptions::new()
            .read(true)
            .share_mode(SHARE_READ_AND_DELETE)
            .open(path)
    })
}

pub(crate) const fn same_owner(_: &Metadata, _: &Metadata) -> bool {
    true
}

pub(crate) fn exchange(staged: &mut TempPath, target: &Path) -> io::Result<bool> {
    let old = staged.with_extension("old");
    let (Some(from), Some(to), Some(kept)) = (staged.to_str(), target.to_str(), old.to_str())
    else {
        return Err(io::ErrorKind::InvalidInput.into());
    };
    insist(
        |code| is_busy(code) || code == ACCESS_DENIED,
        || {
            winsafe::ReplaceFile(to, from, Some(kept), winsafe::co::REPLACEFILE::default())
                .map_err(os_error)
                .or_else(|error| undo(&old, target, error))
        },
    )?;
    staged.disable_cleanup(true);
    *staged = TempPath::try_from_path(old)?;
    Ok(true)
}

fn undo(old: &Path, target: &Path, error: io::Error) -> io::Result<()> {
    if error.raw_os_error() != Some(UNABLE_TO_MOVE_REPLACEMENT_2) {
        return Err(error);
    }
    move_new(old, target).map_err(|_| {
        let old = old.display();
        io::Error::other(format!("{error}; its text is in {old}"))
    })?;
    Err(error)
}

fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    let (Some(from), Some(to)) = (from.to_str(), to.to_str()) else {
        return Err(io::ErrorKind::InvalidInput.into());
    };
    patient(|| winsafe::MoveFile(from, to).map_err(os_error))
}

fn os_error(error: winsafe::co::ERROR) -> io::Error {
    io::Error::from_raw_os_error(error.raw().cast_signed())
}

pub(crate) fn trade(edit: &mut TempPath, target: &Path) -> io::Result<bool> {
    let ours = edit.with_extension("tmp");
    move_new(target, &ours)?;
    if let Err(error) = move_new(edit, target) {
        drop(move_new(&ours, target));
        return Err(error);
    }
    edit.disable_cleanup(true);
    *edit = TempPath::try_from_path(ours)?;
    Ok(true)
}
