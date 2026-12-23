use std::fs::File;
use std::io::{self, ErrorKind, Read as _, Write as _};
use std::path::Path;

use tempfile::{NamedTempFile, TempPath};

use crate::pause::Point;
use crate::platform::Seen;
use crate::room::{Room, Rooms};
use crate::{beside, clear, deleted, parent, platform, settle};

const KEPT: usize = 99;
const PART: usize = 64 * 1024;

pub(crate) const CHANGED: &str =
    "the file changed while rasp was running, so it was left alone; run rasp again";

pub(crate) struct Swap<'a> {
    pub(crate) target: &'a Path,
    pub(crate) before: &'a Seen,
    pub(crate) read: Option<&'a [u8]>,
    pub(crate) contents: &'a [u8],
    pub(crate) last_try: bool,
    pub(crate) pause: &'a dyn Fn(Point),
    pub(crate) exchange: fn(&mut TempPath, &Path) -> io::Result<bool>,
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
        platform::same_owner(self.before.metadata(), &created).then_some(staged)
    }

    fn stage(&self, folder: &Path) -> io::Result<NamedTempFile> {
        let staged = beside(folder, |options| {
            platform::carry_attributes(options, self.before.metadata());
        })?;
        platform::copy_whole(self.target, staged.path())?;
        staged.as_file().set_len(0)?;
        staged.as_file().write_all(self.contents)?;
        platform::copy_attributes(
            self.target,
            self.before.metadata(),
            staged.as_file(),
            staged.path(),
        )?;
        Ok(staged)
    }

    fn take_place(&self, mut staged: TempPath) -> io::Result<Moved> {
        if let Some(touched) = self.look_again()? {
            return Ok(touched);
        }
        (self.pause)(Point::Checked);
        match (self.exchange)(&mut staged, self.target) {
            Ok(true) => {}
            Ok(false) => return self.move_over(staged),
            Err(_) if is_gone(self.target) => return self.gone(),
            Err(error) => return Ok(Moved::Refused(error)),
        }
        staged.disable_cleanup(true);
        (self.pause)(Point::Swapped);
        if self.read.is_none() || self.is_untouched(&staged) {
            staged.disable_cleanup(false);
            return Ok(Moved::Done);
        }
        self.give_back(staged)
    }

    fn look_again(&self) -> io::Result<Option<Moved>> {
        let now = match Seen::at(self.target) {
            Err(error) if error.kind() == ErrorKind::NotFound => return self.gone().map(Some),
            now => now?,
        };
        if now.same_file(self.before) && now.same_state(self.before) {
            Ok(None)
        } else if !self.last_try {
            Ok(Some(Moved::Touched))
        } else if self.read.is_none() || self.is_untouched(self.target) {
            Ok(None)
        } else {
            Err(io::Error::other(CHANGED))
        }
    }

    fn gone(&self) -> io::Result<Moved> {
        if self.read.is_none() && !self.last_try {
            Ok(Moved::Touched)
        } else {
            Err(deleted())
        }
    }

    fn move_over(&self, mut staged: TempPath) -> io::Result<Moved> {
        if let Some(touched) = self.look_again()? {
            return Ok(touched);
        }
        if self.read.is_some() && !self.is_untouched(self.target) {
            return Err(io::Error::other(CHANGED));
        }
        match std::fs::rename(&staged, self.target) {
            Ok(()) => {
                staged.disable_cleanup(true);
                Ok(Moved::Done)
            }
            Err(_) if is_gone(self.target) => self.gone(),
            Err(error) => Ok(Moved::Refused(error)),
        }
    }

    fn is_untouched(&self, path: &Path) -> bool {
        let look = || -> io::Result<bool> {
            let file = platform::open_alone(path)?;
            let opened = Seen::of(&file)?;
            Ok(opened.same_file(self.before)
                && self.read.is_some_and(|read| holds(&file, read))
                && Seen::of(&file)?.same_state(&opened))
        };
        look().unwrap_or(false)
    }

    fn give_back(&self, mut edit: TempPath) -> io::Result<Moved> {
        match platform::trade(&mut edit, self.target) {
            Ok(true) => {}
            Err(_) if is_gone(self.target) => {
                edit.disable_cleanup(false);
                return Err(deleted());
            }
            Ok(false) => return Err(self.keep(edit, CHANGED)),
            Err(error) => return Err(self.keep(edit, &error.to_string())),
        }
        edit.disable_cleanup(true);
        (self.pause)(Point::Returned);
        if platform::open_alone(&edit).is_ok_and(|file| holds(&file, self.contents)) {
            edit.disable_cleanup(false);
            return Ok(Moved::Touched);
        }
        drop(platform::trade(&mut edit, self.target));
        edit.disable_cleanup(true);
        Err(self.keep(edit, CHANGED))
    }

    fn keep(&self, edit: TempPath, why: &str) -> io::Error {
        let mut name = self.target.file_name().unwrap_or_default().to_owned();
        name.push(".rasp-kept");
        let own = parent(&edit).to_path_buf();
        let mut edit = edit;
        for folder in [parent(self.target), &own] {
            for number in 1..=KEPT {
                let mut name = name.clone();
                if number > 1 {
                    name.push(format!("-{number}"));
                }
                let place = folder.join(name);
                match edit.persist_noclobber(&place) {
                    Ok(()) => return kept(&place, why),
                    Err(refused) => {
                        edit = refused.path;
                        edit.disable_cleanup(true);
                        if refused.error.kind() != ErrorKind::AlreadyExists {
                            break;
                        }
                    }
                }
            }
        }
        kept(&edit, why)
    }
}

fn kept(place: &Path, why: &str) -> io::Error {
    let place = place.display();
    io::Error::other(format!(
        "{why}; another program saved it at the same moment, and that text is in {place}"
    ))
}

fn is_gone(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_err_and(|error| error.kind() == ErrorKind::NotFound)
}

fn holds(mut file: &File, text: &[u8]) -> bool {
    let mut part = vec![0; PART.min(text.len() + 1)];
    let mut left = text;
    loop {
        match file.read(&mut part) {
            Ok(0) => return left.is_empty(),
            Ok(read) => {
                let Some(rest) = part.get(..read).and_then(|part| left.strip_prefix(part)) else {
                    return false;
                };
                left = rest;
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(_) => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::{self, Write as _};
    use std::path::{Path, PathBuf};
    use std::time::{Duration, SystemTime};

    use tempfile::{TempDir, TempPath};

    use super::{Swap, Swapped};
    use crate::pause::Point;
    use crate::platform::{Seen, exchange};
    use crate::room::Rooms;

    const OLD: &str = "the original text";
    const EDIT: &str = "an edit";

    type Exchange = fn(&mut TempPath, &Path) -> io::Result<bool>;

    fn no_exchange(_: &mut TempPath, _: &Path) -> io::Result<bool> {
        Ok(false)
    }

    fn file() -> (TempDir, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.txt");
        fs::write(&path, OLD).unwrap();
        (folder, path)
    }

    fn names(folder: &TempDir) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    struct Case {
        last_try: bool,
        exchange: Exchange,
    }

    const CASES: [Case; 4] = [
        Case {
            last_try: false,
            exchange,
        },
        Case {
            last_try: true,
            exchange,
        },
        Case {
            last_try: false,
            exchange: no_exchange,
        },
        Case {
            last_try: true,
            exchange: no_exchange,
        },
    ];

    impl Case {
        fn swap(&self, path: &Path, at: impl Fn(Point)) -> io::Result<Swapped> {
            let before = Seen::at(path).unwrap();
            self.swap_since(&before, path, Some(OLD.as_bytes()), at)
        }

        fn swap_since(
            &self,
            before: &Seen,
            path: &Path,
            read: Option<&[u8]>,
            at: impl Fn(Point),
        ) -> io::Result<Swapped> {
            let swap = Swap {
                target: path,
                before,
                read,
                contents: b"new",
                last_try: self.last_try,
                pause: &at,
                exchange: self.exchange,
            };
            swap.run(&Rooms::default())
        }
    }

    fn at(wanted: Point, act: impl Fn()) -> impl Fn(Point) {
        move |point| {
            if point == wanted {
                act();
            }
        }
    }

    fn save_beside(path: &Path, text: &str) {
        let other = path.with_extension("editor");
        fs::write(&other, text).unwrap();
        fs::rename(&other, path).unwrap();
    }

    fn assert_left_alone(swapped: io::Result<Swapped>) {
        match swapped {
            Ok(swapped) => assert_eq!(swapped, Swapped::Touched),
            Err(error) => assert!(error.to_string().contains("changed while"), "{error}"),
        }
    }

    #[test]
    fn a_file_that_nobody_touches_is_replaced() {
        for case in CASES {
            let (folder, path) = file();
            assert_eq!(case.swap(&path, |_| {}).unwrap(), Swapped::Done);
            assert_eq!(fs::read_to_string(&path).unwrap(), "new");
            assert_eq!(names(&folder), ["a.txt"]);
        }
    }

    #[test]
    fn an_edit_between_the_check_and_the_swap_is_kept() {
        let in_place: fn(&Path, &str) = |path, text| fs::write(path, text).unwrap();
        for save in [in_place, save_beside] {
            for case in CASES {
                let (folder, path) = file();
                let swapped = case.swap(&path, at(Point::Checked, || save(&path, EDIT)));
                assert_left_alone(swapped);
                assert_eq!(fs::read_to_string(&path).unwrap(), EDIT);
                assert_eq!(names(&folder), ["a.txt"]);
            }
        }
    }

    #[test]
    fn an_edit_that_hides_behind_the_same_size_and_time_is_kept() {
        for case in CASES {
            let (_folder, path) = file();
            let time = SystemTime::now() - Duration::from_mins(5);
            let set_time = || {
                let file = fs::OpenOptions::new().write(true).open(&path).unwrap();
                file.set_modified(time).unwrap();
            };
            set_time();
            let edit = OLD.to_uppercase();
            let swapped = case.swap(
                &path,
                at(Point::Checked, || {
                    fs::write(&path, &edit).unwrap();
                    set_time();
                }),
            );
            assert_left_alone(swapped);
            assert_eq!(fs::read_to_string(&path).unwrap(), edit);
        }
    }

    #[test]
    fn a_program_that_is_still_writing_ends_up_in_the_file() {
        let (folder, path) = file();
        let editor = std::cell::RefCell::new(None);
        let case = &CASES[0];
        let swapped = case.swap(&path, |point| match point {
            Point::Checked => {
                let mut open = fs::File::create(&path).unwrap();
                open.write_all(b"an ").unwrap();
                *editor.borrow_mut() = Some(open);
            }
            Point::Swapped | Point::Returned => {}
        });
        assert_left_alone(swapped);
        let mut open = editor.take().unwrap();
        open.write_all(b"edit").unwrap();
        drop(open);
        assert_eq!(fs::read_to_string(&path).unwrap(), EDIT);
        assert_eq!(names(&folder), ["a.txt"]);
    }

    #[cfg(windows)]
    #[test]
    fn a_program_that_only_opened_the_file_ends_up_in_it() {
        let (folder, path) = file();
        let editor = std::cell::RefCell::new(None);
        let swapped = CASES[0].swap(
            &path,
            at(Point::Checked, || {
                let open = fs::OpenOptions::new().append(true).open(&path).unwrap();
                *editor.borrow_mut() = Some(open);
            }),
        );
        assert_left_alone(swapped);
        let mut open = editor.take().unwrap();
        open.write_all(b" and more").unwrap();
        drop(open);
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            format!("{OLD} and more")
        );
        assert_eq!(names(&folder), ["a.txt"]);
    }

    #[test]
    fn a_file_that_is_deleted_between_the_check_and_the_swap_stays_deleted() {
        for case in CASES {
            let (folder, path) = file();
            let swapped = case.swap(
                &path,
                at(Point::Checked, || fs::remove_file(&path).unwrap()),
            );
            let error = swapped.unwrap_err();
            assert_eq!(error.to_string(), crate::DELETED);
            assert!(names(&folder).is_empty());
        }
    }

    #[test]
    fn an_edit_of_the_new_text_wins() {
        for case in &CASES[..2] {
            let (folder, path) = file();
            let swapped = case.swap(&path, at(Point::Swapped, || save_beside(&path, EDIT)));
            assert_eq!(swapped.unwrap(), Swapped::Done);
            assert_eq!(fs::read_to_string(&path).unwrap(), EDIT);
            assert_eq!(names(&folder), ["a.txt"]);
        }
    }

    #[test]
    fn the_last_of_two_edits_wins_and_the_first_is_kept_beside_it() {
        for case in &CASES[..2] {
            let (folder, path) = file();
            fs::write(folder.path().join("a.txt.rasp-kept"), "older").unwrap();
            let swapped = case.swap(&path, |point| match point {
                Point::Checked => save_beside(&path, "first"),
                Point::Swapped => save_beside(&path, "second"),
                Point::Returned => {}
            });
            let error = swapped.unwrap_err().to_string();
            assert!(error.contains("a.txt.rasp-kept-2"), "{error}");
            assert_eq!(fs::read_to_string(&path).unwrap(), "second");
            let kept = |name: &str| fs::read_to_string(folder.path().join(name)).unwrap();
            assert_eq!(kept("a.txt.rasp-kept"), "older");
            assert_eq!(kept("a.txt.rasp-kept-2"), "first");
            assert_eq!(names(&folder).len(), 3);
        }
    }

    #[test]
    fn an_edited_file_that_is_deleted_right_after_the_swap_stays_deleted() {
        for case in &CASES[..2] {
            let (folder, path) = file();
            let swapped = case.swap(&path, |point| match point {
                Point::Checked => save_beside(&path, EDIT),
                Point::Swapped => fs::remove_file(&path).unwrap(),
                Point::Returned => {}
            });
            assert_eq!(swapped.unwrap_err().to_string(), crate::DELETED);
            assert!(names(&folder).is_empty());
        }
    }

    #[cfg(unix)]
    #[test]
    fn rights_that_change_between_the_check_and_the_swap_are_kept() {
        use std::os::unix::fs::PermissionsExt as _;
        for case in CASES {
            let (_folder, path) = file();
            let swapped = case.swap(
                &path,
                at(Point::Checked, || {
                    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
                }),
            );
            assert_left_alone(swapped);
            assert_eq!(fs::read_to_string(&path).unwrap(), OLD);
            let mode = fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }
    }

    #[test]
    fn a_text_that_was_saved_during_the_flush_is_not_replaced() {
        for case in CASES {
            let (folder, path) = file();
            let before = Seen::at(&path).unwrap();
            fs::write(&path, EDIT).unwrap();
            assert_left_alone(case.swap_since(&before, &path, Some(OLD.as_bytes()), |_| {}));
            assert_eq!(fs::read_to_string(&path).unwrap(), EDIT);
            assert_eq!(names(&folder), ["a.txt"]);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_file_that_only_got_another_name_is_replaced_in_the_last_try() {
        for case in [&CASES[1], &CASES[3]] {
            let (folder, path) = file();
            let before = Seen::at(&path).unwrap();
            fs::hard_link(&path, folder.path().join("b.txt")).unwrap();
            let swapped = case.swap_since(&before, &path, Some(OLD.as_bytes()), |_| {});
            assert_eq!(swapped.unwrap(), Swapped::Done);
            assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        }
    }

    #[test]
    fn the_last_writer_wins_when_the_old_text_does_not_matter() {
        for case in CASES {
            let (_folder, path) = file();
            let before = Seen::at(&path).unwrap();
            fs::write(&path, "the report of another run").unwrap();
            let swapped = case.swap_since(&before, &path, None, |_| {}).unwrap();
            let (expected, text) = if case.last_try {
                (Swapped::Done, "new")
            } else {
                (Swapped::Touched, "the report of another run")
            };
            assert_eq!(swapped, expected);
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
        }
    }
}
