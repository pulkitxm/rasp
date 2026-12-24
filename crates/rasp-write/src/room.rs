use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError, Weak};

const ROOMS: &str = "rasp-staged";
const LOCK: &str = "lock";

const TRIES: usize = 3;

type Open = HashMap<PathBuf, (PathBuf, Weak<Room>)>;

static OPEN: LazyLock<Mutex<Open>> = LazyLock::new(Mutex::default);

fn open() -> MutexGuard<'static, Open> {
    OPEN.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn abandon() {
    for (room, _) in open().values() {
        discard(room, None);
    }
}

fn near(folder: &Path) -> Option<Arc<Room>> {
    let git = git_folder(folder).filter(|git| same_device(git, folder))?;
    let mut open = open();
    if let Some(room) = open.get(&git).and_then(|(_, room)| room.upgrade()) {
        return Some(room);
    }
    let room = Arc::new((0..TRIES).find_map(|_| Room::open(&git).ok())?);
    drop(open.insert(git, (room.path.clone(), Arc::downgrade(&room))));
    drop(open);
    Some(room)
}

#[derive(Default)]
pub(crate) struct Rooms(Mutex<HashMap<PathBuf, Option<Arc<Room>>>>);

impl Rooms {
    pub(crate) fn near(&self, folder: &Path) -> Option<Arc<Room>> {
        let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(room) = known.get(folder) {
            return room.clone();
        }
        let room = near(folder);
        _ = known.insert(folder.to_path_buf(), room.clone());
        drop(known);
        room
    }

    pub(crate) fn avoid(&self, folder: &Path) {
        let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        _ = known.insert(folder.to_path_buf(), None);
    }
}

fn git_folder(folder: &Path) -> Option<PathBuf> {
    let entry = folder
        .ancestors()
        .map(|folder| folder.join(".git"))
        .find(|entry| entry.exists())?;
    let git = if entry.is_dir() {
        entry
    } else {
        let text = std::fs::read_to_string(&entry).ok()?;
        let target = text.strip_prefix("gitdir:")?.trim();
        entry.parent()?.join(target)
    };
    git.join("HEAD").is_file().then_some(git)
}

#[cfg(unix)]
fn same_device(one: &Path, other: &Path) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    let device = |path: &Path| std::fs::metadata(path).map(|found| found.dev());
    device(one)
        .ok()
        .zip(device(other).ok())
        .is_some_and(|(one, other)| one == other)
}

#[cfg(not(unix))]
const fn same_device(_: &Path, _: &Path) -> bool {
    true
}

pub(crate) struct Room {
    path: PathBuf,
    lock: Option<File>,
}

impl Room {
    pub(crate) fn desk(&self) -> Option<PathBuf> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        thread_local! {
            static DESK: String = NEXT.fetch_add(1, Ordering::Relaxed).to_string();
        }
        let desk = DESK.with(|desk| self.path.join(desk));
        match std::fs::create_dir(&desk) {
            Err(error) if error.kind() != io::ErrorKind::AlreadyExists => None,
            _ => Some(desk),
        }
    }

    fn open(git: &Path) -> io::Result<Self> {
        let rooms = git.join(ROOMS);
        std::fs::create_dir_all(&rooms)?;
        clear(&rooms);
        let path = tempfile::Builder::new().prefix("").tempdir_in(&rooms)?;
        let name = path.path().join(LOCK);
        let lock = File::create_new(&name)?;
        lock.lock()?;
        if !name.exists() {
            return Err(io::ErrorKind::NotFound.into());
        }
        Ok(Self {
            path: path.keep(),
            lock: Some(lock),
        })
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        discard(&self.path, self.lock.take());
        open().retain(|_, (path, _)| *path != self.path);
    }
}

pub(crate) fn sweep(folder: &Path) {
    let rooms = git_folder(folder).map(|git| git.join(ROOMS));
    if let Some(rooms) = rooms.filter(|rooms| rooms.is_dir()) {
        clear(&rooms);
        drop(std::fs::remove_dir(rooms));
    }
}

fn clear(rooms: &Path) {
    let is_folder = std::fs::symlink_metadata(rooms).is_ok_and(|found| found.is_dir());
    let Ok(found) = std::fs::read_dir(rooms) else {
        return;
    };
    if !is_folder {
        return;
    }
    let rooms = found
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()));
    for room in rooms.map(|entry| entry.path()) {
        match OpenOptions::new().write(true).open(room.join(LOCK)) {
            Ok(lock) if lock.try_lock().is_ok() => discard(&room, Some(lock)),
            Err(error)
                if error.kind() == io::ErrorKind::NotFound
                    && std::fs::metadata(&room).is_ok_and(|found| crate::is_old(&found)) =>
            {
                discard(&room, None);
            }
            _ => {}
        }
    }
}

fn discard(room: &Path, lock: Option<File>) {
    if empty(room) {
        drop(std::fs::remove_file(room.join(LOCK)));
    }
    drop(lock);
    drop(std::fs::remove_dir(room));
    if let Some(rooms) = room.parent() {
        drop(std::fs::remove_dir(rooms));
    }
}

fn empty(folder: &Path) -> bool {
    let mut kept = 0;
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let (name, path) = (entry.file_name(), entry.path());
        let removed = if name == LOCK {
            continue;
        } else if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            empty(&path) && is_removed(std::fs::remove_dir(path))
        } else {
            name.to_str().is_some_and(|name| {
                if crate::leftover::is_leftover(name) {
                    crate::leftover::settle(&path)
                } else {
                    crate::is_draft(name) && is_removed(std::fs::remove_file(&path))
                }
            })
        };
        kept += usize::from(!removed);
    }
    kept == 0
}

fn is_removed(removed: io::Result<()>) -> bool {
    removed.map_or_else(|error| error.kind() == io::ErrorKind::NotFound, |()| true)
}
