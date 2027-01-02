use std::ffi::{OsStr, OsString};
use std::fs::{File, Metadata};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use twox_hash::XxHash3_64;

pub(super) const CLOCK_TICK: i64 = if cfg!(target_vendor = "apple") {
    0
} else {
    16_000_000
};
const RACY_WINDOW: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Stamp {
    pub(super) size: u64,
    pub(super) modified: i64,
    pub(super) changed: i64,
    pub(super) file: u128,
}

fn has_settled(latest: i64, by: SystemTime) -> bool {
    let window = i64::try_from(RACY_WINDOW.as_nanos()).unwrap_or(i64::MAX);
    latest != i64::MAX && nanos(by).saturating_sub(latest) >= window
}

impl Stamp {
    pub(crate) const UNKNOWN: Self = Self {
        size: u64::MAX,
        modified: i64::MIN,
        changed: i64::MIN,
        file: u128::MAX,
    };

    fn settled(self) -> Self {
        let latest = self.modified.max(self.changed);
        if has_settled(latest, SystemTime::now()) {
            self
        } else {
            Self::UNKNOWN
        }
    }

    pub(crate) fn is_older_than(self, since: SystemTime) -> bool {
        self.known() && has_settled(self.modified.max(self.changed), since)
    }

    const fn last_change(self) -> i64 {
        if cfg!(unix) || self.changed > self.modified {
            self.changed
        } else {
            self.modified
        }
    }

    pub(crate) const fn size(self) -> u64 {
        self.size
    }

    pub(crate) const fn device(self) -> u128 {
        self.file >> 64
    }

    pub(crate) fn known(self) -> bool {
        self != Self::UNKNOWN
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct FileState {
    pub(crate) len: u64,
    pub(crate) stamp: Stamp,
}

impl FileState {
    pub(crate) fn of(path: &Path, meta: &Metadata) -> Self {
        Self {
            len: meta.len(),
            stamp: stamp(path, meta).map_or(Stamp::UNKNOWN, Stamp::settled),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Mark(Option<Stamp>);

impl Mark {
    pub(super) fn of(path: &Path, meta: &Metadata) -> Self {
        Self(stamp(path, meta))
    }

    pub(super) const fn is_known(self) -> bool {
        self.0.is_some()
    }

    pub(crate) fn is_from_before(self, time: SystemTime) -> bool {
        self.is_known() && !was_after(self, nanos(time).saturating_sub(CLOCK_TICK))
    }

    #[cfg(all(test, unix))]
    pub(crate) fn changed_later(self, by: i64) -> Self {
        Self(self.0.map(|stamp| Stamp {
            changed: stamp.changed + by,
            ..stamp
        }))
    }

    pub(crate) fn modified(self) -> Option<SystemTime> {
        let nanos = u64::try_from(self.0?.modified).ok()?;
        UNIX_EPOCH.checked_add(Duration::from_nanos(nanos))
    }

    pub(super) fn is_of_the_same_file(self, other: Self) -> bool {
        self.0
            .zip(other.0)
            .is_some_and(|(one, other)| one.file == other.file)
    }

    pub(super) fn was_made_with(self, other: Self) -> bool {
        self.is_of_the_same_file(other)
            && self
                .0
                .zip(other.0)
                .is_some_and(|(one, other)| cfg!(unix) || one.changed == other.changed)
    }
}

pub(crate) fn mark(path: &Path) -> Mark {
    Mark(
        std::fs::metadata(path)
            .ok()
            .and_then(|meta| stamp(path, &meta)),
    )
}

pub(crate) fn link_mark(path: &Path) -> Mark {
    Mark(
        path.symlink_metadata()
            .ok()
            .and_then(|meta| stamp(path, &meta)),
    )
}

pub(crate) fn marks(path: &Path) -> (Mark, Option<Mark>) {
    path.symlink_metadata().map_or((Mark(None), None), |meta| {
        let behind = meta.is_symlink().then(|| mark(path));
        (Mark(stamp(path, &meta)), behind)
    })
}

pub(super) fn was_after(mark: Mark, time: i64) -> bool {
    mark.0.is_some_and(|stamp| {
        let changed = stamp.last_change();
        let tick = if changed % 1_000_000_000 == 0 {
            2_000_000_000
        } else if changed % 10_000_000 == 0 {
            10_000_000
        } else {
            0
        };
        changed.saturating_add(tick) >= time
    })
}

pub(super) fn was_moved_after(folder: Mark, time: i64) -> bool {
    cfg!(unix)
        && was_after(folder, time)
        && folder
            .0
            .is_some_and(|stamp| stamp.changed != stamp.modified)
}

#[cfg(target_os = "linux")]
pub(super) fn earliest_change_from_now() -> i64 {
    use nix::time::{ClockId, clock_gettime};
    clock_gettime(ClockId::CLOCK_REALTIME_COARSE).map_or(i64::MIN, |now| {
        now.tv_sec()
            .saturating_mul(1_000_000_000)
            .saturating_add(now.tv_nsec())
    })
}

#[cfg(not(target_os = "linux"))]
pub(super) fn earliest_change_from_now() -> i64 {
    nanos(SystemTime::now()).saturating_sub(CLOCK_TICK)
}

pub(crate) fn changed_since(path: &Path, time: SystemTime) -> bool {
    std::fs::metadata(path)
        .ok()
        .and_then(|meta| stamp(path, &meta))
        .is_none_or(|stamp| is_after(stamp.modified.max(stamp.changed), nanos(time)))
}

pub(crate) fn changed_after(path: &Path, other: &Path) -> bool {
    let last = |path: &Path| {
        let meta = std::fs::metadata(path).ok()?;
        let stamp = stamp(path, &meta)?;
        Some(stamp.modified.max(stamp.changed))
    };
    last(path).is_some_and(|changed| last(other).is_some_and(|other| changed > other))
}

const fn is_after(changed: i64, time: i64) -> bool {
    let tick = if changed % 1_000_000_000 == 0 {
        2_000_000_000
    } else {
        50_000_000
    };
    changed.saturating_add(tick) >= time
}

pub(super) fn nanos(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH).map_or_else(
        |before| i64::try_from(before.duration().as_nanos()).map_or(i64::MIN, |nanos| -nanos),
        |after| i64::try_from(after.as_nanos()).unwrap_or(i64::MAX),
    )
}

#[cfg(unix)]
fn joined(seconds: i64, nanos: i64) -> Option<i64> {
    seconds.checked_mul(1_000_000_000)?.checked_add(nanos)
}

#[cfg(unix)]
fn stamp(_path: &Path, meta: &Metadata) -> Option<Stamp> {
    use std::os::unix::fs::MetadataExt as _;
    Some(Stamp {
        size: meta.len(),
        modified: joined(meta.mtime(), meta.mtime_nsec())?,
        changed: joined(meta.ctime(), meta.ctime_nsec())?,
        file: (u128::from(meta.dev()) << 64) | u128::from(meta.ino()),
    })
}

#[cfg(windows)]
fn stamp(path: &Path, meta: &Metadata) -> Option<Stamp> {
    use std::os::windows::fs::MetadataExt as _;
    let handle = if meta.is_file() {
        winapi_util::Handle::from_path(path)
    } else {
        winapi_util::Handle::from_path_any(path)
    };
    let handle = handle.ok()?;
    let info = winapi_util::file::information(&handle).ok()?;
    Some(Stamp {
        size: meta.len(),
        modified: nanos(meta.modified().ok()?),
        changed: i64::try_from(meta.creation_time()).ok()?,
        file: (u128::from(info.volume_serial_number()) << 64) | u128::from(info.file_index()),
    })
}

#[cfg(not(any(unix, windows)))]
fn stamp(_path: &Path, _meta: &Metadata) -> Option<Stamp> {
    None
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    variant_size_differences,
    reason = "few exist at a time, so a box would only cost time"
)]
pub(crate) enum Seen {
    Nothing,
    Folder,
    File(Stamp),
    Names(u64),
    Unclear,
}

impl Seen {
    pub(crate) fn now(path: &Path) -> Self {
        match std::fs::metadata(path) {
            Ok(meta) if meta.is_dir() => Self::Folder,
            Ok(meta) => Self::File(FileState::of(path, &meta).stamp),
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) =>
            {
                if path.symlink_metadata().is_ok() {
                    Self::Unclear
                } else {
                    Self::Nothing
                }
            }
            Err(_) => Self::Unclear,
        }
    }
}

pub(crate) fn names(folder: &Path) -> Seen {
    let found: std::io::Result<Vec<OsString>> = std::fs::read_dir(folder)
        .and_then(|entries| entries.map(|entry| Ok(entry?.file_name())).collect());
    let Ok(mut found) = found else {
        return Seen::Unclear;
    };
    found.sort_unstable();
    let mut joined = Vec::new();
    for name in &found {
        joined.extend_from_slice(name.as_encoded_bytes());
        joined.push(0);
    }
    Seen::Names(XxHash3_64::oneshot(&joined))
}

#[cfg(target_os = "linux")]
pub(crate) fn keeps_folder_times(folder: &Path) -> bool {
    use nix::sys::statfs;
    const XFS: statfs::FsType = statfs::FsType(0x5846_5342);
    const LOCAL: [statfs::FsType; 6] = [
        statfs::BTRFS_SUPER_MAGIC,
        statfs::EXT4_SUPER_MAGIC,
        statfs::F2FS_SUPER_MAGIC,
        statfs::OVERLAYFS_SUPER_MAGIC,
        statfs::TMPFS_MAGIC,
        XFS,
    ];
    statfs::statfs(folder).is_ok_and(|found| LOCAL.contains(&found.filesystem_type()))
}

#[cfg(target_vendor = "apple")]
pub(crate) fn keeps_folder_times(folder: &Path) -> bool {
    nix::sys::statfs::statfs(folder)
        .is_ok_and(|found| matches!(found.filesystem_type_name(), "apfs" | "hfs"))
}

#[cfg(not(any(target_os = "linux", target_vendor = "apple")))]
pub(crate) const fn keeps_folder_times(_folder: &Path) -> bool {
    false
}

#[cfg(unix)]
pub(crate) fn look_into(
    path: &Path,
    wanted: &'static [&'static str],
) -> std::io::Result<(Stamp, Vec<(&'static str, Stamp)>)> {
    let folder = File::open(path)?;
    let own = FileState::of(path, &folder.metadata()?).stamp;
    let found = wanted
        .iter()
        .filter_map(|name| Some((*name, probed(&folder, OsStr::new(name))?)))
        .collect();
    Ok((own, found))
}

#[cfg(not(unix))]
pub(crate) fn look_into(
    _path: &Path,
    _wanted: &'static [&'static str],
) -> std::io::Result<(Stamp, Vec<(&'static str, Stamp)>)> {
    Err(std::io::ErrorKind::Unsupported.into())
}

pub(crate) fn unchanged(path: &Path, stamp: &Stamp, names: &[(OsString, Stamp)]) -> bool {
    let Ok(folder) = File::open(path) else {
        return false;
    };
    folder
        .metadata()
        .is_ok_and(|meta| FileState::of(path, &meta).stamp == *stamp)
        && names.iter().all(|(name, stamp)| {
            seen_from_inside(&folder, name).is_some_and(|state| state.stamp == *stamp)
        })
}

const WORTH_OPENING: usize = 3;

pub(crate) fn states(files: &[impl AsRef<Path>]) -> Vec<std::io::Result<FileState>> {
    let folder = files
        .first()
        .filter(|_| cfg!(unix) && files.len() >= WORTH_OPENING)
        .and_then(|file| File::open(file.as_ref().parent()?).ok());
    files
        .iter()
        .map(AsRef::as_ref)
        .map(|path| {
            folder
                .as_ref()
                .and_then(|folder| seen_from_inside(folder, path.file_name()?))
                .map_or_else(
                    || std::fs::metadata(path).map(|meta| FileState::of(path, &meta)),
                    Ok,
                )
        })
        .collect()
}

#[cfg(unix)]
fn probed(folder: &File, name: &OsStr) -> Option<Stamp> {
    use nix::errno::Errno;
    use nix::fcntl::AtFlags;
    match nix::sys::stat::fstatat(folder, name, AtFlags::AT_SYMLINK_NOFOLLOW) {
        Err(Errno::ENOENT) => None,
        Err(_) => Some(Stamp::UNKNOWN),
        Ok(_) => Some(seen_from_inside(folder, name).map_or(Stamp::UNKNOWN, |state| state.stamp)),
    }
}

#[cfg(unix)]
fn seen_from_inside(folder: &File, name: &OsStr) -> Option<FileState> {
    use nix::sys::stat::fstatat;
    let stat = fstatat(folder, name, nix::fcntl::AtFlags::empty()).ok()?;
    let long = |value: i128| i64::try_from(value).ok();
    let dev = u128::from_ne_bytes(i128::from(stat.st_dev).to_ne_bytes()) & u128::from(u64::MAX);
    let len = u64::try_from(stat.st_size).ok()?;
    let whole = |seconds: i128, nanos: i128| joined(long(seconds)?, long(nanos)?);
    let stamp = whole(i128::from(stat.st_mtime), i128::from(stat.st_mtime_nsec))
        .zip(whole(
            i128::from(stat.st_ctime),
            i128::from(stat.st_ctime_nsec),
        ))
        .map_or(Stamp::UNKNOWN, |(modified, changed)| {
            Stamp {
                size: len,
                modified,
                changed,
                file: (dev << 64) | u128::from(stat.st_ino),
            }
            .settled()
        });
    Some(FileState { len, stamp })
}

#[cfg(not(unix))]
const fn seen_from_inside(_folder: &File, _name: &OsStr) -> Option<FileState> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_looks_the_same_from_inside_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        let old = SystemTime::now() - Duration::from_hours(1);
        let files: Vec<_> = ["a", "b c", "\u{e4}"]
            .iter()
            .map(|name| dir.path().join(name))
            .collect();
        for (number, file) in files.iter().enumerate() {
            std::fs::write(file, "x".repeat(number)).unwrap();
            File::options()
                .write(true)
                .open(file)
                .unwrap()
                .set_modified(old)
                .unwrap();
        }
        std::thread::sleep(RACY_WINDOW + Duration::from_millis(100));
        for (file, inside) in files.iter().zip(states(&files)) {
            let inside = inside.unwrap();
            let outside = FileState::of(file, &std::fs::metadata(file).unwrap());
            assert_eq!((inside.len, inside.stamp), (outside.len, outside.stamp));
            assert!(inside.stamp.known());
        }
        let gone = states(&["x", "y", "z"].map(|name| dir.path().join(name)));
        assert!(
            gone.iter()
                .all(|state| state.as_ref().unwrap_err().kind() == std::io::ErrorKind::NotFound)
        );
    }

    #[test]
    fn a_change_is_never_dated_too_early() {
        let second = 1_000_000_000;
        assert!(is_after(10 * second + 1, 10 * second + 1));
        assert!(is_after(10 * second + 1, 10 * second + 20_000_000));
        assert!(!is_after(10 * second + 1, 11 * second));
        assert!(is_after(10 * second, 11 * second));
        assert!(!is_after(10 * second, 13 * second));
        assert!(changed_since(Path::new("no such file"), SystemTime::now()));
    }

    #[test]
    fn a_coarse_time_leaves_its_whole_step_in_doubt() {
        let second = 1_000_000_000;
        let of = |modified| {
            Mark(Some(Stamp {
                size: 1,
                modified,
                changed: modified,
                file: 1,
            }))
        };
        assert!(was_after(of(10 * second), 12 * second));
        assert!(!was_after(of(10 * second), 12 * second + 1));
        assert!(was_after(
            of(10 * second + 30_000_000),
            10 * second + 40_000_000
        ));
        assert!(!was_after(
            of(10 * second + 30_000_000),
            10 * second + 40_000_001
        ));
        assert!(!was_after(
            of(10 * second + 30_000_100),
            10 * second + 30_000_101
        ));
    }

    #[test]
    fn a_new_file_is_never_dated_before_the_first_look() {
        let dir = tempfile::tempdir().unwrap();
        for number in 0..300 {
            let file = dir.path().join((number % 7).to_string());
            let since = earliest_change_from_now();
            std::fs::write(&file, "x").unwrap();
            assert!(was_after(mark(&file), since), "{number}");
        }
    }

    #[test]
    fn a_file_that_just_changed_has_no_stamp() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("new");
        std::fs::write(&file, "x").unwrap();
        let state = states(&[&file]).remove(0).unwrap();
        assert_eq!(state.len, 1);
        assert!(!state.stamp.known());
    }
}
