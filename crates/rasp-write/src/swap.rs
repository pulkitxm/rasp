use std::fs::Metadata;
use std::io::{self, ErrorKind, Write as _};
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use tempfile::{NamedTempFile, TempPath};

use crate::room::{Room, Rooms};
use crate::{beside, clear, create, parent, platform, settle};

pub(crate) const CHANGED: &str =
    "the file changed while rasp was running, so it was left alone; run rasp again";

pub(crate) struct Swap<'a> {
    pub(crate) target: &'a Path,
    pub(crate) before: &'a Metadata,
    pub(crate) read: Option<&'a [u8]>,
    pub(crate) contents: &'a [u8],
    pub(crate) last_try: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Swapped {
    Done,
    Touched,
}

enum Moved {
    Done,
    Touched,
    Refused(io::Error),
}

impl Swap<'_> {
    pub(crate) fn run(&self, rooms: &Rooms) -> io::Result<Swapped> {
        let folder = parent(self.target);
        let room = rooms.near(folder);
        if let Some(staged) = room.as_ref().and_then(|room| self.stage_in(room)) {
            settle(staged.as_file())?;
            match self.take_place(staged.into_temp_path())? {
                Moved::Done => return Ok(Swapped::Done),
                Moved::Touched => return Ok(Swapped::Touched),
                Moved::Refused(_) => rooms.avoid(folder),
            }
        }
        drop(room);
        self.beside(folder).map_err(|error| {
            if error.kind() == ErrorKind::PermissionDenied {
                let error = format!("it cannot be replaced in one step: {error}");
                io::Error::new(ErrorKind::PermissionDenied, error)
            } else {
                error
            }
        })
    }

    fn beside(&self, folder: &Path) -> io::Result<Swapped> {
        clear(folder);
        let staged = self.stage(folder)?;
        settle(staged.as_file())?;
        match self.take_place(staged.into_temp_path())? {
            Moved::Done => Ok(Swapped::Done),
            Moved::Touched => Ok(Swapped::Touched),
            Moved::Refused(error) => Err(error),
        }
    }

    fn stage_in(&self, room: &Room) -> Option<NamedTempFile> {
        let staged = self.stage(&room.desk()?).ok()?;
        let created = staged.as_file().metadata().ok()?;
        platform::same_owner(self.before, &created).then_some(staged)
    }

    fn stage(&self, folder: &Path) -> io::Result<NamedTempFile> {
        let staged = beside(folder, |options| {
            platform::carry_attributes(options, self.before);
        })?;
        platform::copy_whole(self.target, staged.path())?;
        staged.as_file().set_len(0)?;
        staged.as_file().write_all(self.contents)?;
        platform::copy_attributes(self.target, self.before, staged.as_file(), staged.path())?;
        Ok(staged)
    }

    fn take_place(&self, mut staged: TempPath) -> io::Result<Moved> {
        static MOVING: Mutex<()> = Mutex::new(());
        let old = platform::hold(self.target);
        let moving = MOVING.lock().unwrap_or_else(PoisonError::into_inner);
        let now = match std::fs::metadata(self.target) {
            Err(_) if self.read.is_none() && !self.last_try => return Ok(Moved::Touched),
            now => now?,
        };
        if !self.is_same(&now) {
            if !self.last_try {
                return Ok(Moved::Touched);
            }
            if !self.is_equal(&now)? {
                return Err(io::Error::other(CHANGED));
            }
        }
        let moved = platform::move_over(&staged, self.target);
        drop(moving);
        drop(old);
        match moved {
            Ok(()) => {
                staged.disable_cleanup(true);
                Ok(Moved::Done)
            }
            Err(error) if self.target.exists() => Ok(Moved::Refused(error)),
            Err(error) => self.restore(&error).map(|()| Moved::Done),
        }
    }

    fn is_same(&self, now: &Metadata) -> bool {
        self.is_alike(now) && platform::same_state(now, self.before)
    }

    fn is_alike(&self, now: &Metadata) -> bool {
        now.len() == self.before.len()
            && now.modified().ok() == self.before.modified().ok()
            && platform::same_file(now, self.before)
    }

    fn is_equal(&self, now: &Metadata) -> io::Result<bool> {
        let Some(read) = self.read else {
            return Ok(true);
        };
        Ok(self.is_alike(now) && std::fs::read(self.target)? == read)
    }

    fn restore(&self, error: &io::Error) -> io::Result<()> {
        let Err(again) = create(self.target, self.contents) else {
            return Ok(());
        };
        let mut place = self.target.as_os_str().to_owned();
        place.push(".rasp-kept");
        std::fs::write(&place, self.contents)?;
        let place = place.display();
        Err(io::Error::new(
            again.kind(),
            format!("{error}, then {again}; the new text is in {place}"),
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    #[cfg(unix)]
    use std::time::{Duration, SystemTime};

    use super::{Swap, Swapped};
    use crate::room::Rooms;

    const OLD: &str = "the original text";

    fn file() -> (tempfile::TempDir, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.txt");
        fs::write(&path, OLD).unwrap();
        (folder, path)
    }

    fn swap(path: &PathBuf, last_try: bool, meanwhile: impl Fn()) -> std::io::Result<Swapped> {
        let before = fs::metadata(path).unwrap();
        meanwhile();
        let swap = Swap {
            target: path,
            before: &before,
            read: Some(OLD.as_bytes()),
            contents: b"new",
            last_try,
        };
        swap.run(&Rooms::default())
    }

    #[test]
    fn a_text_that_was_saved_during_the_flush_is_not_replaced() {
        for last_try in [false, true] {
            let (folder, path) = file();
            let swapped = swap(&path, last_try, || fs::write(&path, "an edit").unwrap());
            assert!(swapped.is_err() || swapped.unwrap() == Swapped::Touched);
            assert_eq!(fs::read_to_string(&path).unwrap(), "an edit");
            assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
        }
    }

    #[cfg(unix)]
    #[test]
    fn an_edit_that_hides_behind_the_same_size_and_time_is_noticed() {
        for last_try in [false, true] {
            let (_folder, path) = file();
            let time = SystemTime::now() - Duration::from_mins(5);
            let set_time = || {
                let file = fs::OpenOptions::new().write(true).open(&path).unwrap();
                file.set_modified(time).unwrap();
            };
            set_time();
            let edit = OLD.to_uppercase();
            let swapped = swap(&path, last_try, || {
                fs::write(&path, &edit).unwrap();
                set_time();
            });
            assert!(swapped.is_err() || swapped.unwrap() == Swapped::Touched);
            assert_eq!(fs::read_to_string(&path).unwrap(), edit);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_file_that_only_got_another_name_is_replaced_in_the_last_try() {
        let (folder, path) = file();
        let link = || fs::hard_link(&path, folder.path().join("b.txt")).unwrap();
        assert_eq!(swap(&path, true, link).unwrap(), Swapped::Done);
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
    }

    #[test]
    fn the_last_writer_wins_when_the_old_text_does_not_matter() {
        let (_folder, path) = file();
        let before = fs::metadata(&path).unwrap();
        fs::write(&path, "the report of another run").unwrap();
        let swap = |last_try| {
            let swap = Swap {
                target: &path,
                before: &before,
                read: None,
                contents: b"new",
                last_try,
            };
            swap.run(&Rooms::default()).unwrap()
        };
        assert_eq!(swap(false), Swapped::Touched);
        assert_eq!(swap(true), Swapped::Done);
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
    }

    #[test]
    fn a_file_that_was_deleted_during_the_flush_stays_deleted() {
        let (_folder, path) = file();
        assert!(swap(&path, true, || fs::remove_file(&path).unwrap()).is_err());
        assert!(!path.exists());
    }
}
