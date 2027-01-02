mod address_space;
mod filled;
mod free;
mod held;
mod inside;
mod leftover;
mod linked;
#[cfg(any(windows, test))]
mod locked;
mod names;
mod output;
mod own;
mod pause;
mod preview;
mod processor;
mod reads;
mod room;
mod script;
mod spare;
mod still;
mod swap;
mod tally;
mod turns;
mod unread;
mod watched;
mod workers;
mod writers;

#[cfg(unix)]
#[path = "unix.rs"]
mod platform;

#[cfg(windows)]
#[path = "windows.rs"]
mod platform;

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs::{File, Metadata, OpenOptions};
use std::io::{self, ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{
    Mutex, OnceLock, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard, TryLockError,
};
use std::time::{Duration, Instant};

use tempfile::{NamedTempFile, TempPath};

pub mod stack;

pub use crate::address_space::{
    Stacks, Work, all_threads_fit, claim_stack, expect, has_space_for, has_space_for_a_file,
    has_space_to_read, has_space_to_work, is_lack_of_space, is_short_of_space, take_lack_of_space,
    threads_that_fit,
};
pub use crate::filled::{is_explained, is_our_own_change, kept_its_names, take_away};
pub use crate::free::{
    may_pass, once_a_file_is_free, once_a_program_can_start, once_let_go, refusal, refusal_in_text,
    refusal_in_walk,
};
pub use crate::held::{
    held, hold, is_held, is_holding, is_named, names_of, read, read_disk, read_disk_to_string,
    read_to_string,
};
pub use crate::inside::{
    note_followed, refuse_outside, refuse_to_read_outside, stay_in_the_project,
};
pub use crate::leftover::left_texts;
use crate::linked::{Linked, Written};
pub use crate::names::{
    Fix, Twins, disputes, is_linked, names_of_linked, refuse, update_all, update_linked,
    update_unless_linked, update_unless_linked_and,
};
pub use crate::output::{Output, stderr, stdout};
pub use crate::own::{Taken, changing, create_folders, note_own_changes, note_taken};
use crate::pause::Point;
pub use crate::pause::pause_at;
use crate::platform::Seen;
pub use crate::preview::{Previewed, is_previewing, preview, previewed};
pub use crate::processor::processor_time;
pub use crate::reads::{READS_FILE, note_read, notes_reads, reads_in};
use crate::room::Rooms;
pub use crate::script::{ScriptKind, is_stream};
pub use crate::spare::{both, can_start, is_refused};
pub use crate::still::while_names_stay;
use crate::swap::{CHANGED, Swap, Swapped};
pub use crate::tally::{Tally, fixed_so_far, note_fixed, take_fixed, tally};
use crate::turns::Turn;
pub use crate::turns::updated_files;
pub use crate::unread::{
    canonicalize, exists, folder_if_allowed, has_entry, is_absent, is_closed, is_file, is_there,
    list, may_exist, metadata, name, named, on_unread, own_file, own_folder, own_text, own_utf8,
    symlink_metadata,
};
pub use crate::watched::watched_time;
pub use crate::workers::{has_workers, other_threads_have_workers, start_workers};
pub use crate::writers::{Unsaved, Writers, has_too_many_open_files};

pub const HELD: &str = "another program is still writing it, so it was left alone";
pub const KEPT: &str = "a text that rasp took out is in";

pub type Guard = fn(at: &Path, target: &Path) -> io::Result<()>;

static GUARD: OnceLock<Guard> = OnceLock::new();

const PREFIX: &str = ".rasp-";
const SUFFIX: &str = ".tmp";
const RANDOM: usize = 6;
const FORGOTTEN: Duration = Duration::from_mins(10);

const TRIES: usize = 4;
const CREATED: &str =
    "the file was created while rasp was running, so it was left alone; run rasp again";
const DELETED: &str = "the file was deleted while rasp was running";

static WRITING: RwLock<()> = RwLock::new(());

fn writing() -> RwLockReadGuard<'static, ()> {
    WRITING.read().unwrap_or_else(PoisonError::into_inner)
}

pub fn ask_before_each_replacement(guard: Guard) {
    _ = GUARD.set(guard);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Layout,
    Content,
}

#[derive(Debug, Clone, Copy)]
pub struct Attempt<'a> {
    pub path: &'a Path,
    pub before: &'a str,
    pub after: Option<&'a str>,
    pub change: Change,
    pub is_real: bool,
}

pub type Keeps = fn(&Attempt<'_>) -> Option<&'static str>;

static KEEPS: OnceLock<Keeps> = OnceLock::new();

pub fn keep_with(keeps: Keeps) {
    _ = KEEPS.set(keeps);
}

pub fn why_kept(attempt: &Attempt<'_>) -> Option<&'static str> {
    KEEPS.get().and_then(|keeps| keeps(attempt))
}

pub fn why_unfixable(path: &Path, text: &str) -> Option<&'static str> {
    why_kept(&Attempt {
        path,
        before: text,
        after: None,
        change: Change::Content,
        is_real: false,
    })
}

pub fn wait_and_block() -> RwLockWriteGuard<'static, ()> {
    let blocked = WRITING.write().unwrap_or_else(PoisonError::into_inner);
    room::abandon();
    blocked
}

enum Found {
    Special(File),
    Plain(Seen, Option<File>),
}

fn resolve(path: &Path) -> io::Result<Option<PathBuf>> {
    match std::fs::canonicalize(path) {
        Ok(target) => Ok(Some(target)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) if std::fs::symlink_metadata(path)?.is_symlink() => Err(error),
        Err(_) => Ok(Some(path.to_path_buf())),
    }
}

fn turn_at(path: &Path) -> io::Result<Option<Turn>> {
    let mut turn = Turn::take(whole(path));
    for _ in 0..TRIES {
        let Some(target) = resolve(path)? else {
            return Ok(None);
        };
        if target == turn.path() {
            break;
        }
        drop(turn);
        turn = Turn::take(target);
    }
    Ok(Some(turn))
}

fn look(target: &Path, is_fix: bool) -> io::Result<Found> {
    if is_fix && !std::fs::symlink_metadata(target)?.is_file() {
        return Err(io::Error::other(CHANGED));
    }
    let open = || OpenOptions::new().read(is_fix).write(true).open(target);
    let file = match open() {
        Err(error) if platform::is_in_use(&error) => {
            let seen = Seen::behind(target)?;
            if seen.has_other_names() {
                return Ok(Found::Plain(seen, None));
            }
            platform::patient(open)
        }
        opened => opened,
    }?;
    let seen = Seen::of(&file)?;
    Ok(if seen.metadata().is_file() {
        Found::Plain(seen, platform::hold(file))
    } else {
        Found::Special(file)
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Names {
    KeepTheirFile,
    Leave,
    LoseTheirFile,
}

#[derive(Debug, Clone, Copy)]
struct Manner {
    merges: bool,
    names: Names,
}

const EVERY_NAME: Manner = Manner {
    merges: true,
    names: Names::KeepTheirFile,
};

#[derive(Debug, PartialEq, Eq)]
enum Put {
    Done,
    Left,
}

pub fn block_within(patience: Duration) -> Option<RwLockWriteGuard<'static, ()>> {
    let blocked = lock_within(&WRITING, patience)?;
    room::abandon();
    Some(blocked)
}

pub fn lock_within(lock: &RwLock<()>, patience: Duration) -> Option<RwLockWriteGuard<'_, ()>> {
    let asked = Instant::now();
    loop {
        match lock.try_write() {
            Ok(locked) => return Some(locked),
            Err(TryLockError::Poisoned(locked)) => return Some(locked.into_inner()),
            Err(TryLockError::WouldBlock) if asked.elapsed() >= patience => return None,
            Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(1)),
        }
    }
}

pub fn undivided<T>(work: impl FnOnce() -> T) -> T {
    let _writing = writing();
    work()
}

pub fn replace(path: &Path, contents: impl AsRef<[u8]>) -> io::Result<()> {
    replace_and(path, contents, || {})
}

pub fn replace_and(
    path: &Path,
    contents: impl AsRef<[u8]>,
    written: impl FnOnce(),
) -> io::Result<()> {
    undivided(|| {
        _ = put_now(&Rooms::default(), path, None, contents.as_ref(), EVERY_NAME)?;
        written();
        Ok(())
    })
}

pub fn put_while_blocked(
    _blocked: &RwLockWriteGuard<'static, ()>,
    path: &Path,
    read: Option<&[u8]>,
    contents: impl AsRef<[u8]>,
) -> io::Result<()> {
    if read.is_none() {
        held::leave_disk()?;
        stay_in_the_project(path)?;
        return create(path, contents.as_ref(), place_new);
    }
    let manner = Manner {
        merges: false,
        ..EVERY_NAME
    };
    put_now(&Rooms::default(), path, read, contents.as_ref(), manner).map(drop)
}

pub fn replace_without_gap(path: &Path, contents: impl AsRef<[u8]>) -> io::Result<()> {
    held::leave_disk()?;
    create(path, contents.as_ref(), |mut staged, path| {
        platform::patient(|| changing(&[&staged, path], || std::fs::rename(&staged, path)))?;
        staged.disable_cleanup(true);
        Ok(())
    })
}

pub fn update_while_blocked(
    _blocked: &RwLockWriteGuard<'static, ()>,
    path: &Path,
    read: impl AsRef<[u8]>,
    contents: impl AsRef<[u8]>,
) -> io::Result<()> {
    let read = Some(read.as_ref());
    put_now(&Rooms::default(), path, read, contents.as_ref(), EVERY_NAME)
        .map(drop)
        .inspect_err(|_| note_unsaved(path))
}

pub fn replace_this_name(path: &Path, contents: impl AsRef<[u8]>) -> io::Result<()> {
    let manner = Manner {
        names: Names::LoseTheirFile,
        ..EVERY_NAME
    };
    put(&Rooms::default(), path, None, contents.as_ref(), manner).map(drop)
}

pub fn create_new(path: &Path, contents: impl AsRef<[u8]>) -> io::Result<()> {
    held::leave_disk()?;
    stay_in_the_project(path)?;
    let _writing = writing();
    let created = if resolve(path)?.is_some() {
        Err(ErrorKind::AlreadyExists.into())
    } else {
        create(path, contents.as_ref(), place_new)
    };
    created.map_err(|error| {
        if error.kind() == ErrorKind::AlreadyExists {
            io::Error::new(ErrorKind::AlreadyExists, CREATED)
        } else {
            error
        }
    })
}

pub fn update(path: &Path, read: impl AsRef<[u8]>, contents: impl AsRef<[u8]>) -> io::Result<()> {
    update_and(path, read, contents, || {})
}

pub fn update_and(
    path: &Path,
    read: impl AsRef<[u8]>,
    contents: impl AsRef<[u8]>,
    written: impl FnOnce(),
) -> io::Result<()> {
    let (read, contents) = (Some(read.as_ref()), contents.as_ref());
    let mut written = Some(written);
    let mut update = || {
        _ = put_now(&Rooms::default(), path, read, contents, EVERY_NAME)?;
        if let Some(written) = written.take() {
            written();
        }
        Ok(())
    };
    once_a_file_is_free(|| undivided(&mut update)).inspect_err(|_| note_unsaved(path))
}

static UNSAVED: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

fn note_unsaved(path: &Path) {
    let mut unsaved = UNSAVED.lock().unwrap_or_else(PoisonError::into_inner);
    _ = unsaved.insert(path.to_path_buf());
}

pub fn unsaved() -> BTreeSet<PathBuf> {
    std::mem::take(&mut *UNSAVED.lock().unwrap_or_else(PoisonError::into_inner))
}

pub fn remove(path: &Path, read: impl AsRef<[u8]>) -> io::Result<()> {
    held::leave_disk()?;
    stay_in_the_project(parent(path))?;
    let _writing = writing();
    let turn = Turn::take(whole(path));
    let is_read =
        |path: &Path| platform::open_alone(path).map(|file| swap::holds(&file, read.as_ref()));
    swap::take_out(turn.path(), &is_read, &pause::at)
}

pub fn remove_link(path: &Path, target: &Path) -> io::Result<()> {
    held::leave_disk()?;
    let _writing = writing();
    let turn = Turn::take(whole(path));
    let is_read = |path: &Path| std::fs::read_link(path).map(|now| now == target);
    swap::take_out(turn.path(), &is_read, &pause::at)
}

pub fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    held::leave_disk()?;
    stay_in_the_project(parent(from))?;
    stay_in_the_project(parent(to))?;
    let _writing = writing();
    let (from, to) = (whole(from), whole(to));
    match platform::move_new(&from, &to) {
        Err(error) if error.kind() == ErrorKind::CrossesDevices => copy_new(&from, &to, &pause::at),
        moved => moved,
    }
}

fn copy_new(from: &Path, to: &Path, pause: &dyn Fn(Point)) -> io::Result<()> {
    let out = swap::old_name(parent(from))?;
    platform::move_new(from, &out)?;
    pause(Point::Checked);
    let copied = copy_to_new(&out, to).and_then(|()| platform::discard(&out));
    let Err(error) = copied else {
        return Ok(());
    };
    match platform::move_new(&out, from) {
        Ok(()) => Err(error),
        Err(_) => Err(swap::kept(&out, &error.to_string())),
    }
}

fn copy_to_new(from: &Path, to: &Path) -> io::Result<()> {
    let found = std::fs::symlink_metadata(from)?;
    if found.is_symlink() {
        return platform::link_to(&std::fs::read_link(from)?, to);
    }
    if !found.is_file() {
        return Err(ErrorKind::CrossesDevices.into());
    }
    let mut copy = beside(parent(to), |options| permit(options, 0o600))?;
    platform::copy_whole(from, copy.path())?;
    copy.as_file().set_len(0)?;
    _ = io::copy(&mut File::open(from)?, copy.as_file_mut())?;
    copy.as_file().set_modified(found.modified()?)?;
    if platform::copy_attributes(from, &found, copy.as_file(), copy.path()).is_err() {
        copy.as_file().set_permissions(found.permissions())?;
    }
    settle(copy.as_file())?;
    place_new(copy.into_temp_path(), to)
}

fn whole(path: &Path) -> PathBuf {
    match (std::fs::canonicalize(parent(path)), path.file_name()) {
        (Ok(folder), Some(name)) => folder.join(name),
        _ => path.to_path_buf(),
    }
}

#[must_use]
pub fn changed() -> io::Error {
    io::Error::other(CHANGED)
}

fn put(
    rooms: &Rooms,
    path: &Path,
    read: Option<&[u8]>,
    contents: &[u8],
    manner: Manner,
) -> io::Result<Put> {
    let _writing = writing();
    put_now(rooms, path, read, contents, manner)
}

fn put_now(
    rooms: &Rooms,
    path: &Path,
    read: Option<&[u8]>,
    contents: &[u8],
    manner: Manner,
) -> io::Result<Put> {
    if let Some(done) = preview::put(path, read, contents, manner)? {
        return Ok(done);
    }
    if is_holding() {
        return held::put(path, read, contents, manner.merges).map(|()| Put::Done);
    }
    if read.is_some() {
        stay_in_the_project(path)?;
    }
    for tries in 1..=TRIES {
        let Some(turn) = turn_at(path)? else {
            return match read {
                Some(_) if tries < TRIES => continue,
                Some(_) => Err(deleted()),
                None => create(path, contents, |staged, path| {
                    changing(&[path], || staged.persist(path)).map_err(|error| error.error)
                })
                .map(|()| Put::Done),
            };
        };
        let (before, held) = match look(turn.path(), read.is_some()) {
            Ok(Found::Plain(before, held)) => (before, held),
            Ok(Found::Special(mut file)) => return file.write_all(contents).map(|()| Put::Done),
            Err(error) if error.kind() == ErrorKind::NotFound => {
                if tries < TRIES {
                    continue;
                }
                return Err(deleted());
            }
            Err(error) => return Err(error),
        };
        if manner.names != Names::LoseTheirFile && before.has_other_names() {
            if manner.names == Names::Leave {
                return Ok(Put::Left);
            }
            drop(held);
            let turn = turn.of_all_names(before.identity());
            if write_linked(rooms, &turn, &before, read, contents, manner.merges)? {
                return Ok(Put::Done);
            }
            continue;
        }
        let (now, new) = match read {
            None => (None, Cow::Borrowed(contents)),
            Some(read) => match join(&turn, now_in(&turn)?, read, contents, manner.merges)? {
                Some((now, new)) => (Some(now), new),
                None => return Ok(Put::Done),
            },
        };
        let swap = Swap {
            target: turn.path(),
            before: &before,
            held: held.as_ref(),
            read: now.as_deref(),
            contents: &new,
            last_try: tries == TRIES,
            pause: &pause::at,
            exchange: platform::exchange,
            guard: read.and_then(|_| GUARD.get().copied()),
        };
        match swap.run(rooms) {
            Ok(Swapped::Done) => {
                if let (Some(read), Some(now)) = (read, now) {
                    turn.saved(read, &now, &new);
                }
                return Ok(Put::Done);
            }
            Ok(Swapped::Touched) => {}
            Ok(Swapped::Displaced(error)) => return Err(error),
            Err(error) => return already(turn.path(), contents, error).map(|()| Put::Done),
        }
    }
    Err(changed())
}

fn write_linked(
    rooms: &Rooms,
    turn: &Turn,
    before: &Seen,
    read: Option<&[u8]>,
    contents: &[u8],
    merges: bool,
) -> io::Result<bool> {
    let Some(linked) = Linked::open(turn.path(), before)? else {
        return Ok(false);
    };
    let now = linked.old();
    let new = match read {
        None => Cow::Borrowed(contents),
        Some(read) => match join(turn, now.to_vec(), read, contents, merges)? {
            Some((_, new)) => new,
            None => return Ok(true),
        },
    };
    let written = linked.write(rooms, &new, &pause::at)?;
    if let (Some(read), Written::Done) = (read, &written) {
        turn.saved(read, now, &new);
    }
    Ok(matches!(written, Written::Done))
}

fn now_in(turn: &Turn) -> io::Result<Vec<u8>> {
    platform::patient(|| std::fs::read(turn.path())).map_err(|error| {
        if error.kind() == ErrorKind::NotFound {
            deleted()
        } else {
            error
        }
    })
}

type Joined<'a> = (Vec<u8>, Cow<'a, [u8]>);

fn join<'a>(
    turn: &Turn,
    now: Vec<u8>,
    read: &[u8],
    contents: &'a [u8],
    merges: bool,
) -> io::Result<Option<Joined<'a>>> {
    if now == read {
        return Ok(Some((now, Cow::Borrowed(contents))));
    }
    if now == contents {
        return Ok(None);
    }
    match turn.join(read, &now, contents, merges) {
        Some(joined) => joined.map(|new| Some((now, Cow::Owned(new)))),
        None => Err(changed()),
    }
}

fn deleted() -> io::Error {
    io::Error::new(ErrorKind::NotFound, DELETED)
}

fn already(target: &Path, contents: &[u8], error: io::Error) -> io::Result<()> {
    match std::fs::read(target) {
        Ok(now) if now == contents => Ok(()),
        _ => Err(error),
    }
}

fn create(
    path: &Path,
    contents: &[u8],
    place: fn(TempPath, &Path) -> io::Result<()>,
) -> io::Result<()> {
    let mut path = path.to_path_buf();
    while let Ok(target) = std::fs::read_link(&path) {
        path = parent(&path).join(target);
    }
    path = whole(&path);
    clear(parent(&path));
    let mut staged = beside(parent(&path), |options| permit(options, 0o666))?;
    staged.write_all(contents)?;
    settle(staged.as_file())?;
    place(staged.into_temp_path(), &path)
}

fn place_new(mut staged: TempPath, path: &Path) -> io::Result<()> {
    platform::move_new(&staged, path)?;
    staged.disable_cleanup(true);
    Ok(())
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

pub fn is_staged(name: &OsStr) -> bool {
    name.as_encoded_bytes().starts_with(PREFIX.as_bytes())
        && name
            .to_str()
            .is_some_and(|name| is_draft(name) || leftover::is_leftover(name))
}

fn is_draft(name: &str) -> bool {
    name.strip_prefix(PREFIX)
        .and_then(|name| name.strip_suffix(SUFFIX))
        .is_some_and(is_random)
}

fn is_random(name: &str) -> bool {
    name.len() == RANDOM && name.bytes().all(|b| b.is_ascii_alphanumeric())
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
        .filter(|entry| is_staged(&entry.file_name()))
        .for_each(|entry| forget(&entry.path()));
}

pub fn discard(path: &Path) -> io::Result<()> {
    changing(&[path], || platform::discard(path))
}

pub fn forget(staged: &Path) {
    let name = staged.file_name().and_then(|name| name.to_str());
    if name.is_some_and(leftover::is_leftover) {
        leftover::forget(staged);
        return;
    }
    let old =
        std::fs::symlink_metadata(staged).is_ok_and(|found| found.is_file() && is_old(&found));
    if old {
        _ = leftover::settle(staged);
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
    staged_in(directory, SUFFIX, prepare)
}

fn staged_in(
    directory: &Path,
    ending: &str,
    prepare: impl Fn(&mut OpenOptions),
) -> io::Result<NamedTempFile> {
    tempfile::Builder::new()
        .prefix(PREFIX)
        .suffix(ending)
        .make_in(directory, |path| {
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            prepare(&mut options);
            changing(&[path], || options.open(path))
        })
}

#[cfg(unix)]
fn permit(options: &mut OpenOptions, mode: u32) {
    std::os::unix::fs::OpenOptionsExt::mode(options, mode);
}

#[cfg(not(unix))]
const fn permit(_: &mut OpenOptions, _: u32) {}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{copy_new, pause, put_while_blocked, replace_without_gap, wait_and_block};

    #[test]
    fn a_file_whose_name_is_missing_while_it_is_replaced_is_no_deleted_file() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().canonicalize().unwrap();
        let (file, away) = (folder.join("a.txt"), folder.join("away"));
        std::fs::write(&file, "a").unwrap();
        let turn = crate::turns::Turn::take(file.clone());
        std::fs::rename(&file, &away).unwrap();
        std::thread::scope(|scope| {
            let fix = scope.spawn(|| crate::update(&file, "a", "b"));
            std::thread::sleep(std::time::Duration::from_millis(100));
            std::fs::rename(&away, &file).unwrap();
            drop(turn);
            fix.join().unwrap().unwrap();
        });
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "b");
        std::fs::remove_file(&file).unwrap();
        let error = crate::update(&file, "b", "c").unwrap_err();
        assert_eq!(error.to_string(), crate::DELETED);
    }

    #[test]
    fn a_text_goes_back_while_other_writes_wait_unless_someone_typed() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.txt");
        fs::write(&path, "fixed").unwrap();
        let blocked = wait_and_block();
        put_while_blocked(&blocked, &path, Some(b"fixed"), "original").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "original");
        fs::write(&path, "typed").unwrap();
        let error = put_while_blocked(&blocked, &path, Some(b"fixed"), "original").unwrap_err();
        assert!(error.to_string().contains("changed while"), "{error}");
        assert_eq!(fs::read_to_string(&path).unwrap(), "typed");
        assert!(put_while_blocked(&blocked, &path, None, "original").is_err());
        fs::remove_file(&path).unwrap();
        put_while_blocked(&blocked, &path, None, "original").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "original");
        replace_without_gap(&path, "a journal").unwrap();
        drop(blocked);
        assert_eq!(fs::read_to_string(&path).unwrap(), "a journal");
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_save_during_a_move_to_another_disk_stays() {
        let folder = tempfile::tempdir().unwrap();
        let (from, to) = (folder.path().join("a.txt"), folder.path().join("b.txt"));
        fs::write(&from, "old").unwrap();
        copy_new(&from, &to, &|_| fs::write(&from, "typed").unwrap()).unwrap();
        assert_eq!(fs::read_to_string(&from).unwrap(), "typed");
        assert_eq!(fs::read_to_string(&to).unwrap(), "old");
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 2);
    }

    #[test]
    fn a_move_to_another_disk_that_fails_leaves_the_file() {
        let folder = tempfile::tempdir().unwrap();
        let (from, to) = (folder.path().join("a.txt"), folder.path().join("b.txt"));
        fs::write(&from, "old").unwrap();
        fs::write(&to, "taken").unwrap();
        let error = copy_new(&from, &to, &pause::at).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(&from).unwrap(), "old");
        assert_eq!(fs::read_to_string(&to).unwrap(), "taken");
        let error = copy_new(&from, &to, &|_| fs::write(&from, "typed").unwrap()).unwrap_err();
        assert!(error.to_string().contains(".old"), "{error}");
        assert_eq!(fs::read_to_string(&from).unwrap(), "typed");
    }

    #[cfg(unix)]
    #[test]
    fn a_read_only_file_and_a_link_move_to_another_disk() {
        use std::os::unix::fs::{PermissionsExt as _, symlink};

        let folder = tempfile::tempdir().unwrap();
        let (from, to) = (folder.path().join("a.txt"), folder.path().join("b.txt"));
        fs::write(&from, "old").unwrap();
        fs::set_permissions(&from, fs::Permissions::from_mode(0o555)).unwrap();
        copy_new(&from, &to, &pause::at).unwrap();
        let mode = fs::metadata(&to).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o555);
        symlink("nowhere", &from).unwrap();
        let link = folder.path().join("link");
        copy_new(&from, &link, &pause::at).unwrap();
        assert_eq!(fs::read_link(&link).unwrap().to_str(), Some("nowhere"));
        assert!(!from.is_symlink());
    }
}
