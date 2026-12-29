use std::borrow::Cow;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, ErrorKind, Read as _, Seek as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use tempfile::{NamedTempFile, TempPath};

use crate::own::changing;
use crate::pause::Point;
use crate::platform::Seen;
use crate::room::{Room, Rooms};
use crate::still::moving;
use crate::{Guard, beside, clear, deleted, leftover, parent, platform, settle};

const KEPT: usize = 99;
const TRADES: usize = 16;
const PART: usize = 64 * 1024;
const KNOWS_WHO_WRITES: bool = cfg!(any(target_os = "linux", target_os = "android"));

pub(crate) const CHANGED: &str =
    "the file changed while rasp was running, so it was left alone; run rasp again";

pub(crate) type Exchanging = fn(&mut TempPath, &Path, &Path) -> io::Result<Exchange>;

pub(crate) struct Swap<'a> {
    pub(crate) target: &'a Path,
    pub(crate) before: &'a Seen,
    pub(crate) held: Option<&'a File>,
    pub(crate) read: Option<&'a [u8]>,
    pub(crate) contents: &'a [u8],
    pub(crate) last_try: bool,
    pub(crate) pause: &'a dyn Fn(Point),
    pub(crate) exchange: Exchanging,
    pub(crate) guard: Option<Guard>,
}

#[derive(Debug)]
pub(crate) enum Swapped {
    Done,
    Touched,
    Displaced(io::Error),
}

enum Moved {
    Ended(Swapped),
    Refused(io::Error),
}

#[derive(Debug)]
pub(crate) enum Exchange {
    Done,
    Gone,
    Unsupported,
    #[cfg(windows)]
    Stuck(TempPath, io::Error),
}

impl Swap<'_> {
    pub(crate) fn run(&self, rooms: &Rooms) -> io::Result<Swapped> {
        let folder = parent(self.target);
        let room = rooms.near(folder);
        if let Some(staged) = room.as_ref().and_then(|room| self.stage_in(room)) {
            settle(staged.as_file())?;
            match self.take_place(staged)? {
                Moved::Ended(swapped) => return Ok(swapped),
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
        match self.take_place(staged)? {
            Moved::Ended(swapped) => Ok(swapped),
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
            platform::carry_attributes(options, self.target, self.before.metadata());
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

    fn take_place(&self, staged: NamedTempFile) -> io::Result<Moved> {
        let (new, mut staged) = staged.into_parts();
        let new = platform::hold(new);
        for file in self.held.into_iter().chain(new.as_ref()) {
            platform::lock(file);
        }
        self.ask(self.target)?;
        if let Some(swapped) = self.look_again()? {
            return Ok(Moved::Ended(swapped));
        }
        (self.pause)(Point::Checked);
        let old = leftover::name(&staged, self.read, self.contents);
        let from = staged.to_path_buf();
        let exchanged = changing(&[&from, &old, self.target], || {
            moving(|| (self.exchange)(&mut staged, self.target, &old))
        });
        match exchanged {
            Ok(Exchange::Done) => {}
            Ok(Exchange::Gone) => return self.gone().map(Moved::Ended),
            Ok(Exchange::Unsupported) => return self.move_over(staged),
            #[cfg(windows)]
            Ok(Exchange::Stuck(old, error)) => {
                let kept = self.keep(old, &error.to_string());
                return Ok(Moved::Ended(Swapped::Displaced(kept)));
            }
            Err(error) => return Ok(Moved::Refused(error)),
        }
        staged.disable_cleanup(true);
        (self.pause)(Point::Swapped);
        if self.read.is_none() {
            throw_away(&staged);
            return Ok(Moved::Ended(Swapped::Done));
        }
        let mut allowed = Ok(());
        let mut is_untouched = self.is_untouched(&staged);
        if is_untouched && self.guard.is_some() {
            allowed = self.ask(&staged);
            is_untouched = allowed.is_ok() && self.is_untouched(&staged);
        }
        if is_untouched {
            throw_away(&staged);
            return Ok(Moved::Ended(Swapped::Done));
        }
        let swapped = self.give_back(staged);
        if matches!(swapped, Swapped::Touched) {
            allowed?;
        }
        Ok(Moved::Ended(swapped))
    }

    fn ask(&self, at: &Path) -> io::Result<()> {
        let Some(guard) = self.guard else {
            return Ok(());
        };
        guard(
            &std::fs::canonicalize(at).unwrap_or_else(|_| at.to_path_buf()),
            self.target,
        )
    }

    fn is_free(&self, new: &Path) -> bool {
        !KNOWS_WHO_WRITES || self.ask(new).is_ok()
    }

    fn look_again(&self) -> io::Result<Option<Swapped>> {
        let now = match Seen::at(self.target) {
            Err(error) if error.kind() == ErrorKind::NotFound => return self.gone().map(Some),
            now => now?,
        };
        if now.same_file(self.before) && now.same_state(self.before) {
            Ok(None)
        } else if !self.last_try {
            Ok(Some(Swapped::Touched))
        } else if self.read.is_none() || self.is_untouched(self.target) {
            Ok(None)
        } else {
            Err(io::Error::other(CHANGED))
        }
    }

    fn gone(&self) -> io::Result<Swapped> {
        if self.read.is_none() && !self.last_try {
            Ok(Swapped::Touched)
        } else {
            Err(deleted())
        }
    }

    fn move_over(&self, mut staged: TempPath) -> io::Result<Moved> {
        if let Some(swapped) = self.look_again()? {
            return Ok(Moved::Ended(swapped));
        }
        if self.read.is_some() && !self.is_untouched(self.target) {
            return Err(io::Error::other(CHANGED));
        }
        let moved = changing(&[&staged, self.target], || {
            moving(|| std::fs::rename(&staged, self.target))
        });
        match moved {
            Ok(()) => {
                staged.disable_cleanup(true);
                Ok(Moved::Ended(Swapped::Done))
            }
            Err(error) => Ok(Moved::Refused(error)),
        }
    }

    fn is_untouched(&self, path: &Path) -> bool {
        let look = || -> io::Result<bool> {
            let found = Seen::at(path)?;
            if !found.metadata().is_file() {
                return Ok(false);
            }
            let opened;
            let mut file = match self.held {
                Some(held) if found.same_file(self.before) => held,
                _ => {
                    opened = platform::open_alone(path)?;
                    &opened
                }
            };
            file.rewind()?;
            let opened = file.metadata()?;
            let is_equal = Seen::of(file)?.same_rights(self.before)
                && self.read.is_some_and(|read| holds(file, read));
            let read = file.metadata()?;
            Ok(is_equal
                && read.len() == opened.len()
                && read.modified().ok() == opened.modified().ok())
        };
        look().unwrap_or(false)
    }

    fn give_back(&self, mut edit: TempPath) -> Swapped {
        let mut inside = Cow::Borrowed(self.contents);
        for round in 0..TRADES {
            let placed = platform::patient(|| std::fs::read(&edit));
            match moving(|| platform::trade(&mut edit, self.target)) {
                Ok(Exchange::Done) => edit.disable_cleanup(true),
                Ok(Exchange::Gone) => {
                    return Swapped::Displaced(self.keep(edit, crate::DELETED));
                }
                Ok(_) => return Swapped::Displaced(self.keep(edit, CHANGED)),
                Err(error) => {
                    return Swapped::Displaced(self.keep(edit, &format!("{CHANGED} ({error})")));
                }
            }
            (self.pause)(Point::Returned);
            let holds_the_same =
                || platform::open_alone(&edit).is_ok_and(|file| holds(&file, &inside));
            if holds_the_same() {
                let is_ours = round == 0
                    && (self.guard.is_none() || (self.is_free(&edit) && holds_the_same()));
                if !is_ours {
                    break;
                }
                throw_away(&edit);
                return Swapped::Touched;
            }
            let Ok(placed) = placed else {
                break;
            };
            inside = Cow::Owned(placed);
        }
        Swapped::Displaced(self.keep(edit, CHANGED))
    }

    fn keep(&self, edit: TempPath, why: &str) -> io::Error {
        keep(self.target, edit, why)
    }
}

fn throw_away(old: &Path) {
    if changing(&[old], || platform::discard(old)).is_err() {
        busy().push(old.to_path_buf());
    }
}

fn busy() -> MutexGuard<'static, Vec<PathBuf>> {
    static BUSY: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    BUSY.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn tidy() {
    let left = std::mem::take(&mut *busy());
    left.iter().for_each(|old| throw_away(old));
}

pub(crate) fn keep(target: &Path, mut edit: TempPath, why: &str) -> io::Error {
    let mut long = target.file_name().unwrap_or_default().to_owned();
    long.push(".rasp-kept");
    let own = parent(&edit).to_path_buf();
    let places = [parent(target), &own].map(|folder| {
        [long.as_os_str(), OsStr::new("rasp-kept")].map(|name| (folder, name.to_owned()))
    });
    for (folder, name) in places.into_iter().flatten() {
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

pub(crate) fn old_name(folder: &Path) -> io::Result<PathBuf> {
    let spare = beside(folder, |_| {})?;
    Ok(spare.path().with_extension("old"))
}

pub(crate) fn take_out(
    path: &Path,
    is_read: &dyn Fn(&Path) -> io::Result<bool>,
    pause: &dyn Fn(Point),
) -> io::Result<()> {
    if !is_read(path)? {
        return Err(io::Error::other(CHANGED));
    }
    pause(Point::Checked);
    let out = old_name(parent(path))?;
    changing(&[path, &out], || platform::move_new(path, &out))?;
    if is_read(&out).unwrap_or(false) {
        return changing(&[&out], || platform::discard(&out))
            .map_err(|error| kept(&out, &error.to_string()));
    }
    if platform::move_new(&out, path).is_ok() {
        return Err(io::Error::other(CHANGED));
    }
    let mut edit = TempPath::try_from_path(&out)?;
    edit.disable_cleanup(true);
    Err(keep(path, edit, CHANGED))
}

pub(crate) fn kept(place: &Path, why: &str) -> io::Error {
    let place = place.display();
    io::Error::other(format!("{why}; {} {place}", crate::KEPT))
}

pub(crate) fn holds(mut file: &File, text: &[u8]) -> bool {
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

    use super::{Exchange, Exchanging, Swap, Swapped, take_out};
    use crate::pause::Point;
    use crate::platform::{self, Seen, exchange};
    use crate::room::Rooms;

    const OLD: &str = "the original text";
    const EDIT: &str = "an edit";

    fn no_exchange(_: &mut TempPath, _: &Path, _: &Path) -> io::Result<Exchange> {
        Ok(Exchange::Unsupported)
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
        exchange: Exchanging,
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
            let held = platform::hold(fs::File::open(path).unwrap());
            let swap = Swap {
                target: path,
                before,
                held: held.as_ref(),
                read,
                contents: b"new",
                last_try: self.last_try,
                pause: &at,
                exchange: self.exchange,
                guard: None,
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

    fn assert_done(swapped: io::Result<Swapped>) {
        assert!(matches!(swapped, Ok(Swapped::Done)), "{swapped:?}");
    }

    fn displaced(swapped: io::Result<Swapped>) -> String {
        match swapped {
            Ok(Swapped::Displaced(error)) => error.to_string(),
            other => panic!("{other:?}"),
        }
    }

    fn assert_left_alone(swapped: io::Result<Swapped>) {
        match swapped {
            Ok(swapped) => assert!(matches!(swapped, Swapped::Touched), "{swapped:?}"),
            Err(error) => assert!(error.to_string().contains("changed while"), "{error}"),
        }
    }

    #[test]
    fn a_file_that_nobody_touches_is_replaced() {
        for case in CASES {
            let (folder, path) = file();
            assert_done(case.swap(&path, |_| {}));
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
            assert_done(swapped);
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
            let error = displaced(swapped);
            assert!(error.contains("a.txt.rasp-kept-2"), "{error}");
            assert_eq!(fs::read_to_string(&path).unwrap(), "second");
            let kept = |name: &str| fs::read_to_string(folder.path().join(name)).unwrap();
            assert_eq!(kept("a.txt.rasp-kept"), "older");
            assert_eq!(kept("a.txt.rasp-kept-2"), "first");
            assert_eq!(names(&folder).len(), 3);
        }
    }

    #[test]
    fn the_last_of_many_edits_wins() {
        for case in &CASES[..2] {
            let (folder, path) = file();
            let saved = std::cell::Cell::new(0);
            let swapped = case.swap(&path, |_| {
                if saved.get() < 6 {
                    saved.set(saved.get() + 1);
                    save_beside(&path, &format!("edit {}", saved.get()));
                }
            });
            drop(displaced(swapped));
            assert_eq!(fs::read_to_string(&path).unwrap(), "edit 6");
            let kept = folder.path().join("a.txt.rasp-kept");
            assert_eq!(fs::read_to_string(kept).unwrap(), "edit 5");
        }
    }

    #[test]
    fn a_kept_text_gets_a_short_name_when_the_long_one_does_not_fit() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().canonicalize().unwrap().join("a".repeat(250));
        fs::write(&path, OLD).unwrap();
        let swapped = CASES[0].swap(&path, |point| match point {
            Point::Checked => fs::write(&path, "first").unwrap(),
            Point::Swapped => fs::write(&path, "second").unwrap(),
            Point::Returned => {}
        });
        assert!(displaced(swapped).contains("rasp-kept"));
        assert_eq!(fs::read_to_string(&path).unwrap(), "second");
        let kept = folder.path().join("rasp-kept");
        assert_eq!(fs::read_to_string(kept).unwrap(), "first");
    }

    #[test]
    fn an_edited_file_that_is_deleted_or_moved_right_after_the_swap_does_not_come_back() {
        for case in &CASES[..2] {
            let (folder, path) = file();
            let swapped = case.swap(&path, |point| match point {
                Point::Checked => save_beside(&path, EDIT),
                Point::Swapped => fs::remove_file(&path).unwrap(),
                Point::Returned => {}
            });
            let error = displaced(swapped);
            assert!(error.starts_with(crate::DELETED), "{error}");
            assert_eq!(names(&folder), ["a.txt.rasp-kept"]);
            let kept = folder.path().join("a.txt.rasp-kept");
            assert_eq!(fs::read_to_string(kept).unwrap(), EDIT);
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

    #[cfg(unix)]
    #[test]
    fn a_file_that_becomes_a_link_between_the_check_and_the_swap_stays_a_link() {
        for case in CASES {
            let (folder, path) = file();
            let real = folder.path().join("real.txt");
            let swapped = case.swap(
                &path,
                at(Point::Checked, || {
                    fs::rename(&path, &real).unwrap();
                    std::os::unix::fs::symlink(&real, &path).unwrap();
                }),
            );
            assert_left_alone(swapped);
            assert!(fs::symlink_metadata(&path).unwrap().is_symlink());
            assert_eq!(fs::read_to_string(&real).unwrap(), OLD);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_second_run_waits_until_an_edit_is_given_back() {
        let (folder, path) = file();
        let other = std::cell::RefCell::new(None);
        let swapped = CASES[0].swap(&path, |point| match point {
            Point::Checked => save_beside(&path, EDIT),
            Point::Swapped => {
                let path = path.clone();
                let run = std::thread::spawn(move || {
                    let before = Seen::at(&path).unwrap();
                    CASES[0].swap_since(&before, &path, Some(b"new"), |_| {})
                });
                std::thread::sleep(Duration::from_millis(50));
                *other.borrow_mut() = Some(run);
            }
            Point::Returned => {}
        });
        assert_left_alone(swapped);
        assert_left_alone(other.take().unwrap().join().unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), EDIT);
        assert_eq!(names(&folder), ["a.txt"]);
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
            assert_done(swapped);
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
            assert_eq!(matches!(swapped, Swapped::Done), case.last_try);
            let text = if case.last_try {
                "new"
            } else {
                "the report of another run"
            };
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
        }
    }

    #[cfg(windows)]
    #[test]
    fn an_old_text_that_another_program_holds_is_thrown_away_later() {
        use std::os::windows::fs::OpenOptionsExt as _;

        let (folder, path) = file();
        let holder = std::cell::Cell::new(None);
        let hold = || {
            let mut entries = fs::read_dir(folder.path()).unwrap().flatten();
            let old =
                entries.find(|entry| entry.path().extension().is_some_and(|end| end == "old"));
            let mut options = fs::OpenOptions::new();
            let held = options.read(true).share_mode(1).open(old.unwrap().path());
            holder.set(Some(held.unwrap()));
        };
        assert_done(CASES[0].swap(&path, at(Point::Swapped, hold)));
        assert_eq!(names(&folder).len(), 2);
        drop(holder.take());
        super::tidy();
        assert_eq!(names(&folder), ["a.txt"]);
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
    }

    #[test]
    fn a_file_that_is_edited_right_before_it_is_removed_stays() {
        let (folder, path) = file();
        let is_old = |path: &Path| fs::read_to_string(path).map(|text| text == OLD);
        let removed = take_out(&path, &is_old, &|_| save_beside(&path, EDIT));
        assert_eq!(removed.unwrap_err().to_string(), super::CHANGED);
        assert_eq!(fs::read_to_string(&path).unwrap(), EDIT);
        assert_eq!(names(&folder), ["a.txt"]);
    }
}
