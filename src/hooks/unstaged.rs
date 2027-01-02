use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, TryLockError};
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};

use super::git;

const ROUNDS: usize = 16;
const LONGEST_LOOK: Duration = Duration::from_secs(10);

#[derive(Debug, PartialEq, Eq)]
enum Content {
    Text(Vec<u8>),
    Link(PathBuf),
}

impl Content {
    fn of(path: &Path) -> Option<Self> {
        if path.is_symlink() {
            fs::read_link(path).ok().map(Self::Link)
        } else {
            let text = path.is_file().then(|| rasp_write::read_disk(path).ok());
            text.flatten().map(Self::Text)
        }
    }

    fn is(&self, staged: &[u8]) -> bool {
        match self {
            Self::Text(text) => text == staged,
            Self::Link(target) => *target == git::name(staged),
        }
    }

    fn is_but_for_ids(&self, staged: &[u8], top: &Path, file: &Path) -> bool {
        self.is_but_for(staged, without_ids) && has_ident(top, file)
    }

    fn is_but_for(&self, staged: &[u8], plain: impl Fn(&[u8]) -> Vec<u8>) -> bool {
        match self {
            Self::Text(text) => plain(text) == plain(staged),
            Self::Link(_) => self.is(staged),
        }
    }
}

fn unix_lines(text: &[u8]) -> Vec<u8> {
    let next = text.iter().skip(1).map(Some).chain([None]);
    text.iter()
        .zip(next)
        .filter(|&(byte, next)| *byte != b'\r' || next != Some(&b'\n'))
        .map(|(byte, _)| *byte)
        .collect()
}

fn without_ids(text: &[u8]) -> Vec<u8> {
    const ID: &[u8] = b"$Id";
    let mut plain = Vec::with_capacity(text.len());
    for line in unix_lines(text).split_inclusive(|byte| *byte == b'\n') {
        let mut left = line;
        while let Some(at) = left.windows(ID.len()).position(|part| part == ID) {
            let (before, id) = left.split_at(at + ID.len());
            plain.extend_from_slice(before);
            let end = id.iter().position(|byte| *byte == b'$');
            let is_filled = id.first() == Some(&b':');
            left = end
                .filter(|_| is_filled)
                .and_then(|end| id.get(end..))
                .unwrap_or(id);
        }
        plain.extend_from_slice(left);
    }
    plain
}

type Known = BTreeMap<PathBuf, Content>;

#[derive(Debug)]
struct Kept {
    file: PathBuf,
    at: Option<PathBuf>,
    staged: Option<Content>,
}

#[derive(Debug)]
pub(crate) struct Unstaged {
    top: PathBuf,
    dir: PathBuf,
    rooms: PathBuf,
    kept: Vec<Kept>,
    made: Vec<PathBuf>,
    _turn: Turn,
}

#[derive(Debug)]
pub(crate) struct Turn {
    _lock: Option<File>,
}

#[derive(Debug, Default)]
pub(crate) struct Back {
    pub(crate) apart: Vec<String>,
    pub(crate) others: Vec<String>,
    pub(crate) failed: Vec<String>,
}

pub(crate) fn dir(top: &Path) -> Result<PathBuf> {
    git::git_path(top, "rasp-unstaged")
}

pub(crate) fn kept_by_another_run(dir: &Path) -> String {
    format!(
        "another hook run keeps your unstaged files in {}; commit again when it has ended, and when none runs any more, it was stopped: move the files back to their places and delete the folder",
        dir.display()
    )
}

fn in_the_way(top: &Path, file: &Path) -> Option<PathBuf> {
    file.ancestors()
        .skip(1)
        .filter(|folder| !folder.as_os_str().is_empty())
        .find(|folder| {
            top.join(folder)
                .symlink_metadata()
                .is_ok_and(|meta| !meta.is_dir())
        })
        .map(Path::to_path_buf)
}

fn has_its_place(top: &Path, file: &Path) -> Result<()> {
    let name = file.display();
    if let Some(path) = in_the_way(top, file) {
        bail!(
            "{} is no folder any more, but {name} in it is staged; move {0} away or unstage {name}",
            path.display()
        );
    }
    if top
        .join(file)
        .symlink_metadata()
        .is_ok_and(|found| found.is_dir())
    {
        bail!(
            "{name} is staged as a file, but a folder is in its place; move the folder away or unstage {name}"
        );
    }
    Ok(())
}

impl Turn {
    pub(crate) fn to_look(top: &Path) -> Result<Self> {
        Self::take(&dir(top)?, File::try_lock_shared)
    }

    pub(crate) fn to_set_aside(top: &Path) -> Result<Self> {
        Self::take(&dir(top)?, File::try_lock)
    }

    fn take(aside: &Path, lock: fn(&File) -> Result<(), TryLockError>) -> Result<Self> {
        let folder = aside.parent().and_then(|folder| File::open(folder).ok());
        let until = Instant::now() + LONGEST_LOOK;
        while let Some(folder) = &folder
            && matches!(lock(folder), Err(TryLockError::WouldBlock))
        {
            if aside.exists() || Instant::now() > until {
                bail!(kept_by_another_run(aside));
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        if aside.exists() {
            bail!(kept_by_another_run(aside));
        }
        Ok(Self { _lock: folder })
    }
}

pub(crate) fn set_aside(top: &Path, files: &[PathBuf], turn: Turn) -> Result<Unstaged> {
    files.iter().try_for_each(|file| has_its_place(top, file))?;
    let dir = dir(top)?;
    fs::DirBuilder::new().create(&dir).map_err(|error| {
        if error.kind() == ErrorKind::AlreadyExists {
            anyhow::anyhow!(kept_by_another_run(&dir))
        } else {
            anyhow::Error::new(error).context(format!("cannot create {}", dir.display()))
        }
    })?;
    let mut unstaged = Unstaged {
        top: top.to_owned(),
        dir,
        rooms: git::git_path(top, "rasp-kept")?,
        kept: Vec::new(),
        made: Vec::new(),
        _turn: turn,
    };
    if let Err(error) = unstaged.swap(files) {
        let known = unstaged.known();
        let back = unstaged.move_back(&known);
        let told = [back.others_told(), back.failed_told()];
        return Err(told
            .into_iter()
            .flatten()
            .fold(error, anyhow::Error::context));
    }
    Ok(unstaged)
}

impl Back {
    pub(crate) fn others_told(&self) -> Option<String> {
        (!self.others.is_empty()).then(|| {
            format!(
                "your unstaged edits are back in place, and the other text of {}",
                self.others.join(", ")
            )
        })
    }

    pub(crate) fn failed_told(&self) -> Option<String> {
        (!self.failed.is_empty()).then(|| {
            format!(
                "some unstaged edits could not be put back; move them back yourself and delete the rasp-unstaged folder: {}",
                self.failed.join(", ")
            )
        })
    }
}

impl Unstaged {
    fn swap(&mut self, files: &[PathBuf]) -> Result<()> {
        for file in files {
            let from = self.top.join(file);
            let at = self.dir.join(file);
            let there = from.symlink_metadata().is_ok();
            has_its_place(&self.top, file)?;
            let missing = from
                .ancestors()
                .skip(1)
                .take_while(|folder| *folder != self.top)
                .filter(|folder| !folder.exists());
            self.made.extend(missing.map(Path::to_path_buf));
            if there {
                move_file(&from, &at)?;
            }
            self.kept.push(Kept {
                file: file.clone(),
                at: there.then_some(at),
                staged: None,
            });
        }
        let saved: Vec<String> = files
            .iter()
            .filter(|file| self.top.join(file).symlink_metadata().is_ok())
            .map(|file| file.display().to_string())
            .collect();
        if !saved.is_empty() {
            bail!(saved_told(&saved.join(", ")));
        }
        let names: Vec<&OsStr> = files.iter().map(|file| file.as_os_str()).collect();
        for part in git::batches(&names, git::LONGEST_COMMAND) {
            let args = ["checkout-index", "--"].map(OsStr::new);
            drop(git::output(&self.top, &[&args[..], part].concat())?);
        }
        for kept in &mut self.kept {
            kept.staged = Content::of(&self.top.join(&kept.file));
        }
        let saved = self.saved_meanwhile();
        if !saved.is_empty() {
            bail!(saved_told(&saved.join(", ")));
        }
        Ok(())
    }

    fn saved_meanwhile(&mut self) -> Vec<String> {
        let mut saved = Vec::new();
        for kept in &mut self.kept {
            let staged = staged(&self.top, &kept.file);
            let is_staged = staged.as_ref().is_some_and(|staged| {
                kept.staged.as_ref().is_some_and(|content| {
                    content.is(staged) || content.is_but_for_ids(staged, &self.top, &kept.file)
                })
            });
            if !is_staged && !is_unsteady(&self.top, &kept.file, staged.as_deref()) {
                saved.push(kept.file.display().to_string());
                kept.staged = staged.map(Content::Text);
            }
        }
        saved
    }

    fn known(&self) -> Known {
        self.kept
            .iter()
            .filter_map(|kept| {
                let now = Content::of(&self.top.join(&kept.file))?;
                let is_known = kept.staged.as_ref() != Some(&now)
                    && staged(&self.top, &kept.file).is_some_and(|staged| {
                        now.is_but_for(&staged, unix_lines)
                            || now.is_but_for_ids(&staged, &self.top, &kept.file)
                    });
                is_known.then(|| (kept.file.clone(), now))
            })
            .collect()
    }

    fn room(&self) -> Result<PathBuf> {
        let folder = &self.rooms;
        fs::create_dir_all(folder)
            .with_context(|| format!("cannot create {}", folder.display()))?;
        let room = tempfile::Builder::new()
            .prefix("")
            .tempdir_in(folder)
            .with_context(|| format!("cannot write to {}", folder.display()))?;
        Ok(room.keep())
    }

    fn move_back(&self, known: &Known) -> Back {
        let mut back = Back::default();
        let room = match self.room() {
            Ok(room) => room,
            Err(error) => {
                back.failed
                    .push(format!("{} ({error:#})", self.dir.display()));
                return back;
            }
        };
        for (number, kept) in self.kept.iter().enumerate() {
            let place = room.join(number.to_string());
            if let Err(error) = kept.move_back(&self.top, known, &place, &mut back.others) {
                let at = kept.at.as_ref().unwrap_or(&self.dir);
                back.failed.push(format!("{} ({error:#})", at.display()));
            }
            drop(fs::remove_dir(place));
        }
        for folder in &self.made {
            drop(fs::remove_dir(folder));
        }
        drop(fs::remove_dir(room));
        drop(fs::remove_dir(&self.rooms));
        if back.failed.is_empty()
            && let Err(error) = fs::remove_dir_all(&self.dir)
            && error.kind() != ErrorKind::NotFound
        {
            back.failed
                .push(format!("{} ({error})", self.dir.display()));
        }
        back
    }

    pub(crate) fn put_back(mut self) -> Back {
        let top = self.top.clone();
        let mut known = self.known();
        let mut joined_aside = BTreeSet::new();
        self.kept.retain(|kept| {
            if kept.is_untouched(&top) {
                return true;
            }
            match kept.join(&top) {
                Ok(Joined::InPlace) => false,
                Ok(Joined::Aside(read)) => {
                    _ = joined_aside.insert(kept.file.clone());
                    drop(known.insert(kept.file.clone(), Content::Text(read)));
                    true
                }
                Err(_) => true,
            }
        });
        let apart: Vec<String> = self
            .kept
            .iter()
            .filter(|kept| known.contains_key(&kept.file) && kept.is_text())
            .filter(|kept| !joined_aside.contains(&kept.file))
            .map(|kept| kept.file.display().to_string())
            .collect();
        Back {
            apart,
            ..self.move_back(&known)
        }
    }
}

enum Joined {
    InPlace,
    Aside(Vec<u8>),
}

impl Kept {
    fn is_text(&self) -> bool {
        self.at.as_ref().is_some_and(|at| !at.is_symlink())
    }

    fn is_untouched(&self, top: &Path) -> bool {
        Content::of(&top.join(&self.file)) == self.staged
    }

    fn move_back(
        &self,
        top: &Path,
        known: &Known,
        place: &Path,
        others: &mut Vec<String>,
    ) -> Result<()> {
        let to = top.join(&self.file);
        for round in 0..ROUNDS {
            if to.symlink_metadata().is_ok() {
                let name = to.file_name().unwrap_or_default();
                let other = place.join(round.to_string()).join(name);
                move_file(&to, &other)?;
                self.sort_out(known, place, &other, others)?;
            }
            let Some(at) = &self.at else { return Ok(()) };
            if let Some(folder) = to.parent() {
                fs::create_dir_all(folder)
                    .with_context(|| format!("cannot create {}", folder.display()))?;
            }
            match rasp_write::move_new(at, &to) {
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                moved => {
                    return moved.with_context(|| format!("cannot move it to {}", to.display()));
                }
            }
        }
        bail!("{} is saved again and again", to.display())
    }

    fn sort_out(
        &self,
        known: &Known,
        place: &Path,
        other: &Path,
        others: &mut Vec<String>,
    ) -> Result<()> {
        let now = Content::of(other);
        let is_known =
            now.is_some() && [self.staged.as_ref(), known.get(&self.file)].contains(&now.as_ref());
        let before = now.filter(|_| !is_known).and_then(|now| {
            let rooms = place.parent()?.parent()?;
            earlier(rooms, other, &now)
        });
        if !is_known && before.is_none() {
            others.push(format!("{} is in {}", self.file.display(), other.display()));
            return Ok(());
        }
        remove(fs::remove_file(other), other)?;
        if let Some(folder) = other.parent() {
            drop(fs::remove_dir(folder));
        }
        if let Some(before) = before {
            others.push(format!(
                "{} is in {}",
                self.file.display(),
                before.display()
            ));
        }
        Ok(())
    }

    fn join(&self, top: &Path) -> Result<Joined> {
        let (Some(at), Some(Content::Text(staged)), true) =
            (&self.at, &self.staged, self.is_text())
        else {
            bail!("nothing to join");
        };
        let now = top.join(&self.file);
        let Some(Content::Text(read)) = Content::of(&now) else {
            bail!("not a file");
        };
        let mut base = tempfile::NamedTempFile::new()?;
        base.write_all(staged)?;
        let edited = rasp_write::read_disk(at)?;
        let merged = git::merge(top, [&now, base.path(), at])?;
        if rasp_write::is_linked(at) {
            rasp_write::update(at, edited, merged)?;
            return Ok(Joined::Aside(read));
        }
        rasp_write::update(&now, read, merged)?;
        fs::set_permissions(&now, at.metadata()?.permissions())?;
        Ok(Joined::InPlace)
    }
}

fn is_unsteady(top: &Path, file: &Path, before: Option<&[u8]>) -> bool {
    let args = ["diff", "--name-only", "-z", "--"].map(OsStr::new);
    before.is_some()
        && staged(top, file).as_deref() != before
        && git::output(top, &[&args[..], &[file.as_os_str()]].concat())
            .is_ok_and(|differing| differing.is_empty())
}

fn has_ident(top: &Path, file: &Path) -> bool {
    let args = ["check-attr", "-z", "ident", "--"].map(OsStr::new);
    git::output(top, &[&args[..], &[file.as_os_str()]].concat())
        .is_ok_and(|told| told.split(|byte| *byte == 0).nth(2) == Some(b"set"))
}

fn staged(top: &Path, file: &Path) -> Option<Vec<u8>> {
    let mut object = OsString::from(":0:");
    object.push(file);
    let args = ["cat-file", "--filters"].map(OsStr::new);
    git::output(top, &[&args[..], &[&object]].concat()).ok()
}

fn saved_told(files: &str) -> String {
    format!("{files} was saved while rasp put your unstaged edits aside; commit again")
}

fn earlier(rooms: &Path, other: &Path, now: &Content) -> Option<PathBuf> {
    let entries = |folder: PathBuf| {
        fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
    };
    entries(rooms.to_path_buf())
        .flat_map(entries)
        .flat_map(entries)
        .map(|round| round.join(other.file_name().unwrap_or_default()))
        .find(|earlier| earlier != other && Content::of(earlier).as_ref() == Some(now))
}

fn remove(removed: std::io::Result<()>, path: &Path) -> Result<()> {
    match removed {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            Err(error).with_context(|| format!("cannot delete {}", path.display()))
        }
        _ => Ok(()),
    }
}

fn move_file(from: &Path, to: &Path) -> Result<()> {
    to.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| rasp_write::move_new(from, to))
        .with_context(|| format!("cannot move {} to {}", from.display(), to.display()))
}
