use std::fs::File;
use std::io::{self, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::Path;

use tempfile::{NamedTempFile, TempPath};

use crate::pause::Point;
use crate::platform::{self, Rights, Seen};
use crate::room::Rooms;
use crate::swap::{CHANGED, keep};
use crate::{clear, leftover, parent, permit, settle, staged_in};

const OTHER_PROGRAM: &str =
    "another program wrote to the file at the same moment, so look at what it holds now";

pub(crate) struct Linked<'a> {
    target: &'a Path,
    file: File,
    rights: Rights,
    old: Vec<u8>,
}

#[derive(Debug)]
pub(crate) enum Written {
    Done,
    Touched,
}

impl<'a> Linked<'a> {
    pub(crate) fn open(target: &'a Path, before: &Seen) -> io::Result<Option<Self>> {
        let file = platform::open_to_rewrite(target)?;
        platform::lock(&file);
        let found = Seen::of(&file)?;
        if !found.same_file(before) {
            return Ok(None);
        }
        Ok(Some(Self {
            target,
            rights: Rights::of(&file, found),
            old: contents(&file)?,
            file,
        }))
    }

    pub(crate) fn old(&self) -> &[u8] {
        &self.old
    }

    pub(crate) fn write(
        &self,
        rooms: &Rooms,
        new: &[u8],
        pause: &dyn Fn(Point),
    ) -> io::Result<Written> {
        platform::within_limit(self.old.len().max(new.len())).map_err(|error| {
            let why = "the shell that started rasp allows no file of this size";
            io::Error::new(error.kind(), format!("{why}: {error}"))
        })?;
        let copy = self.copy(rooms).map_err(|error| {
            let why = "it has more than one name, and no copy of its old text could be made first";
            io::Error::new(error.kind(), format!("{why}: {error}"))
        })?;
        pause(Point::Checked);
        if contents(&self.file)? != self.old {
            return Ok(Written::Touched);
        }
        let copy = copy.into_temp_path();
        if let Err(error) = self
            .overwrite(new)
            .and_then(|()| self.rights.keep(&self.file))
        {
            return Err(self.undo(new, copy, &error));
        }
        pause(Point::Swapped);
        match contents(&self.file) {
            Ok(found) if found == new => Ok(Written::Done),
            Ok(_) => Err(keep(self.target, copy, OTHER_PROGRAM)),
            Err(error) => Err(keep(self.target, copy, &error.to_string())),
        }
    }

    fn copy(&self, rooms: &Rooms) -> io::Result<NamedTempFile> {
        let folder = parent(self.target);
        let desk = rooms.near(folder).and_then(|room| room.desk());
        if let Some(copy) = desk.and_then(|desk| self.copy_in(&desk).ok()) {
            return Ok(copy);
        }
        clear(folder);
        self.copy_in(folder)
    }

    fn copy_in(&self, folder: &Path) -> io::Result<NamedTempFile> {
        let ending = leftover::copy_ending(self.target);
        let mut copy = staged_in(folder, &ending, |options| permit(options, 0o600))?;
        self.rights.try_on(self.target, &copy)?;
        copy.write_all(&self.old)?;
        settle(copy.as_file())?;
        Ok(copy)
    }

    fn overwrite(&self, new: &[u8]) -> io::Result<()> {
        let mut file = &self.file;
        if let Some((over, beyond)) = new.split_at_checked(self.old.len()) {
            _ = file.seek(SeekFrom::Start(self.old.len() as u64))?;
            file.write_all(beyond)?;
            settle(file)?;
            file.rewind()?;
            file.write_all(over)?;
        } else {
            file.rewind()?;
            file.write_all(new)?;
            file.set_len(new.len() as u64)?;
        }
        settle(file)
    }

    fn undo(&self, new: &[u8], copy: TempPath, error: &io::Error) -> io::Error {
        match contents(&self.file) {
            Ok(found) if is_part(&found, &self.old, new) => {}
            Ok(_) => return keep(self.target, copy, &format!("{error}, and {OTHER_PROGRAM}")),
            Err(_) => return keep(self.target, copy, &error.to_string()),
        }
        match self.restore() {
            Ok(()) => io::Error::new(error.kind(), error.to_string()),
            Err(_) => keep(self.target, copy, &error.to_string()),
        }
    }

    fn restore(&self) -> io::Result<()> {
        let mut file = &self.file;
        if file.metadata()?.len() > self.old.len() as u64 {
            file.set_len(self.old.len() as u64)?;
        }
        if contents(file)? != self.old {
            file.rewind()?;
            file.write_all(&self.old)?;
        }
        settle(file)?;
        self.rights.keep(file)?;
        if contents(file)? == self.old {
            Ok(())
        } else {
            Err(io::Error::other(CHANGED))
        }
    }
}

fn contents(mut file: &File) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.rewind()?;
    _ = file.read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn is_part(found: &[u8], old: &[u8], new: &[u8]) -> bool {
    if found == new {
        return true;
    }
    let Some((start, grown)) = found.split_at_checked(old.len()) else {
        return false;
    };
    let written = start.iter().zip(new).take_while(|(a, b)| a == b).count();
    let beyond = new.get(old.len()..).unwrap_or_default();
    start.get(written..) == old.get(written..) && beyond.starts_with(grown)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::fs;
    use std::path::{Path, PathBuf};

    use tempfile::TempDir;

    use super::{Linked, Written, is_part};
    use crate::pause::Point;
    use crate::platform::Seen;
    use crate::room::Rooms;

    const OLD: &str = "the original text";
    const NEW: &str = "a new text that is longer than the original one";

    fn two_names() -> (TempDir, PathBuf, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let (path, link) = (folder.path().join("a-b.txt"), folder.path().join("c.txt"));
        fs::write(&path, OLD).unwrap();
        fs::hard_link(&path, &link).unwrap();
        (folder, path, link)
    }

    fn write(path: &Path, new: &str, pause: impl Fn(Point)) -> std::io::Result<Written> {
        let before = Seen::at(path).unwrap();
        let linked = Linked::open(path, &before).unwrap().unwrap();
        linked.write(&Rooms::default(), new.as_bytes(), &pause)
    }

    #[cfg(unix)]
    fn at(wanted: Point, act: impl Fn()) -> impl Fn(Point) {
        move |point| {
            if point == wanted {
                act();
            }
        }
    }

    fn texts(folder: &TempDir) -> Vec<(String, String)> {
        let mut texts: Vec<_> = fs::read_dir(folder.path())
            .unwrap()
            .map(|entry| entry.unwrap())
            .map(|entry| {
                let name = entry.file_name().into_string().unwrap();
                (name, fs::read_to_string(entry.path()).unwrap())
            })
            .collect();
        texts.sort();
        texts
    }

    #[test]
    fn a_whole_copy_of_the_old_text_exists_while_the_file_is_written() {
        for new in [NEW, "new", ""] {
            let (folder, path, link) = two_names();
            let seen = RefCell::new(Vec::new());
            let written = write(&path, new, |_| seen.borrow_mut().push(texts(&folder)));
            assert!(matches!(written, Ok(Written::Done)));
            for texts in seen.take() {
                let copy = texts.iter().find(|(name, _)| name.starts_with(".rasp-"));
                let (name, text) = copy.unwrap();
                assert!(name.ends_with("-copy_of_a_b.txt.old"), "{name}");
                assert_eq!(text, OLD);
            }
            assert_eq!(fs::read_to_string(&link).unwrap(), new);
            assert_eq!(texts(&folder).len(), 2);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_text_that_is_saved_right_before_the_write_stays() {
        let (folder, path, link) = two_names();
        let written = write(
            &path,
            NEW,
            at(Point::Checked, || fs::write(&link, "typed").unwrap()),
        );
        assert!(matches!(written, Ok(Written::Touched)));
        assert_eq!(fs::read_to_string(&path).unwrap(), "typed");
        assert_eq!(texts(&folder).len(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn a_text_that_is_saved_right_after_the_write_stays_beside_the_old_one() {
        let (folder, path, link) = two_names();
        let error = write(
            &path,
            NEW,
            at(Point::Swapped, || fs::write(&link, "typed").unwrap()),
        )
        .unwrap_err()
        .to_string();
        assert!(
            error.contains("another program wrote to the file"),
            "{error}"
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), "typed");
        let kept = folder.path().join("a-b.txt.rasp-kept");
        assert!(error.contains(kept.to_str().unwrap()), "{error}");
        assert_eq!(fs::read_to_string(kept).unwrap(), OLD);
        assert_eq!(texts(&folder).len(), 3);
    }

    #[cfg(windows)]
    #[test]
    fn no_other_program_can_save_during_the_write() {
        let (_folder, path, link) = two_names();
        let written = write(&path, NEW, |_| {
            assert!(fs::write(&link, "typed").is_err());
        });
        assert!(matches!(written, Ok(Written::Done)));
    }

    #[test]
    fn a_name_that_belongs_to_another_file_by_now_is_not_written() {
        let (_folder, path, link) = two_names();
        let before = Seen::at(&path).unwrap();
        fs::remove_file(&path).unwrap();
        fs::write(&path, "another file").unwrap();
        fs::hard_link(&path, path.with_extension("too")).unwrap();
        assert!(Linked::open(&path, &before).unwrap().is_none());
        assert_eq!(fs::read_to_string(&link).unwrap(), OLD);
    }

    #[test]
    fn a_write_that_stops_anywhere_is_told_from_an_edit_and_undone() {
        for new in [NEW, "new", "", "the original te"] {
            let (_folder, path, link) = two_names();
            let mixed = |written: usize, grown: usize| {
                let start = &new.as_bytes()[..written];
                let rest = OLD.as_bytes().get(written..).unwrap_or_default();
                let beyond = new.as_bytes().get(OLD.len()..).unwrap_or_default();
                [start, rest, &beyond[..grown]].concat()
            };
            let beyond = new.len().saturating_sub(OLD.len());
            let states = (0..=beyond)
                .map(|grown| mixed(0, grown))
                .chain((0..=new.len().min(OLD.len())).map(|written| mixed(written, beyond)));
            let before = Seen::at(&path).unwrap();
            for state in states {
                assert!(is_part(&state, OLD.as_bytes(), new.as_bytes()));
                fs::write(&path, OLD).unwrap();
                let linked = Linked::open(&path, &before).unwrap().unwrap();
                linked.file.set_len(0).unwrap();
                std::io::Seek::rewind(&mut &linked.file).unwrap();
                std::io::Write::write_all(&mut &linked.file, &state).unwrap();
                linked.restore().unwrap();
                drop(linked);
                assert_eq!(fs::read_to_string(&link).unwrap(), OLD);
            }
        }
        for edit in [
            "typed",
            "",
            "the original text and more",
            "the Original text",
        ] {
            assert!(
                !is_part(edit.as_bytes(), OLD.as_bytes(), NEW.as_bytes()),
                "{edit}"
            );
        }
    }
}
