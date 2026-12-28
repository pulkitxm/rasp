use std::collections::{BTreeMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::free::once_a_file_is_free;
use crate::platform::{Identity, Seen};
use crate::room::Rooms;
use crate::writers::{lock, most_threads};
use crate::{
    EVERY_NAME, Manner, Names, Put, changed, note_unsaved, put, put_now, stay_in_the_project,
    undivided,
};

#[derive(Debug, Clone)]
pub struct Fix {
    pub path: PathBuf,
    pub read: Vec<u8>,
    pub contents: Vec<u8>,
}

impl Fix {
    pub fn new(
        path: impl Into<PathBuf>,
        read: impl Into<Vec<u8>>,
        contents: impl Into<Vec<u8>>,
    ) -> Self {
        Self {
            path: path.into(),
            read: read.into(),
            contents: contents.into(),
        }
    }
}

pub fn is_linked(path: &Path) -> bool {
    Seen::behind(path).is_ok_and(|seen| seen.metadata().is_file() && seen.has_other_names())
}

pub fn names_of_linked<'a>(paths: impl IntoIterator<Item = &'a Path>) -> Vec<Vec<&'a Path>> {
    let mut files: BTreeMap<Identity, Vec<&Path>> = BTreeMap::new();
    for path in paths {
        if let Some(seen) = Seen::behind(path).ok().filter(Seen::has_other_names) {
            files.entry(seen.identity()).or_default().push(path);
        }
    }
    files.into_values().collect()
}

fn has_one_name(path: &Path) -> bool {
    Seen::behind(path).is_ok_and(|seen| seen.metadata().is_file() && !seen.has_other_names())
}

#[derive(Debug, Default)]
pub struct Twins(HashSet<PathBuf>);

impl Twins {
    pub fn among<'a>(paths: impl IntoIterator<Item = &'a Path>) -> Self {
        let mut files: BTreeMap<Identity, Vec<&Path>> = BTreeMap::new();
        for path in paths {
            if let Ok(identity) = identity(path) {
                files.entry(identity).or_default().push(path);
            }
        }
        let twins = files.into_values().filter(|names| names.len() > 1);
        Self(twins.flatten().map(Path::to_path_buf).collect())
    }

    pub fn has(&self, path: &Path) -> bool {
        self.0.contains(path)
    }
}

pub fn update_unless_linked(
    path: &Path,
    read: impl AsRef<[u8]>,
    contents: impl AsRef<[u8]>,
) -> io::Result<bool> {
    update_unless_linked_and(path, read, contents, || {})
}

pub fn update_unless_linked_and(
    path: &Path,
    read: impl AsRef<[u8]>,
    contents: impl AsRef<[u8]>,
    written: impl FnOnce(),
) -> io::Result<bool> {
    let manner = Manner {
        names: Names::Leave,
        ..EVERY_NAME
    };
    let (read, contents) = (Some(read.as_ref()), contents.as_ref());
    let mut written = Some(written);
    let mut update = || {
        let put = put_now(&Rooms::default(), path, read, contents, manner)?;
        if put == Put::Done
            && let Some(written) = written.take()
        {
            written();
        }
        Ok(put == Put::Done)
    };
    once_a_file_is_free(|| undivided(&mut update)).inspect_err(|_| note_unsaved(path))
}

fn put_unless_linked(
    rooms: &Rooms,
    path: &Path,
    read: &[u8],
    contents: &[u8],
    merges: bool,
) -> io::Result<bool> {
    let manner = Manner {
        merges,
        names: Names::Leave,
    };
    put(rooms, path, Some(read), contents, manner).map(|done| done == Put::Done)
}

pub fn update_all<'a>(
    fixes: &[Fix],
    checked: impl IntoIterator<Item = &'a Path>,
) -> Vec<io::Result<()>> {
    let rooms = Rooms::default();
    let mut linked = Vec::new();
    let mut written: Vec<io::Result<()>> = Vec::new();
    for (index, fix) in fixes.iter().enumerate() {
        let done = put_unless_linked(&rooms, &fix.path, &fix.read, &fix.contents, true);
        if matches!(done, Ok(false)) {
            linked.push((index, fix));
        }
        written.push(done.map(drop).inspect_err(|_| note_unsaved(&fix.path)));
    }
    let (places, waiting): (Vec<_>, Vec<_>) = linked.into_iter().unzip();
    for (place, outcome) in places
        .into_iter()
        .zip(together(&rooms, &waiting, checked, true))
    {
        if let Some(slot) = written.get_mut(place) {
            *slot = outcome;
        }
    }
    written
}

pub fn update_linked<'a>(
    fixes: &[Fix],
    checked: impl IntoIterator<Item = &'a Path>,
) -> Vec<io::Result<()>> {
    let fixes: Vec<&Fix> = fixes.iter().collect();
    together(&Rooms::default(), &fixes, checked, true)
}

pub(crate) fn together<'a>(
    rooms: &Rooms,
    fixes: &[&Fix],
    checked: impl IntoIterator<Item = &'a Path>,
    merges: bool,
) -> Vec<io::Result<()>> {
    let (alone, linked): (Vec<_>, Vec<_>) = (0..)
        .zip(fixes.iter().copied())
        .partition(|(_, fix)| has_one_name(&fix.path));
    let (places, linked): (Vec<usize>, Vec<_>) = linked.into_iter().unzip();
    let written = of_every_name(rooms, &linked, checked, merges);
    let mut outcomes: Vec<_> = places.into_iter().zip(written).collect();
    outcomes.extend(in_turn(rooms, alone, merges));
    outcomes.sort_by_key(|(place, _)| *place);
    outcomes.into_iter().map(|(_, outcome)| outcome).collect()
}

fn in_turn(
    rooms: &Rooms,
    mut fixes: Vec<(usize, &Fix)>,
    merges: bool,
) -> impl Iterator<Item = (usize, io::Result<()>)> {
    fixes.sort_by(|(_, one), (_, other)| one.path.cmp(&other.path));
    let manner = Manner {
        merges,
        ..EVERY_NAME
    };
    fixes.into_iter().map(move |(place, fix)| {
        let write = || put(rooms, &fix.path, Some(&fix.read), &fix.contents, manner);
        let written = once_a_file_is_free(write).map(drop);
        (place, written.inspect_err(|_| note_unsaved(&fix.path)))
    })
}

fn of_every_name<'a>(
    rooms: &Rooms,
    fixes: &[&Fix],
    checked: impl IntoIterator<Item = &'a Path>,
    merges: bool,
) -> Vec<io::Result<()>> {
    if fixes.is_empty() {
        return Vec::new();
    }
    let (identities, files) = by_file(fixes, checked);
    let written = side_by_side(&files, |file| file.write(rooms, merges));
    let outcome = |fix: &Fix, found: &io::Result<Identity>| {
        let found = found.as_ref().map_err(copied)?;
        if let Some(other) = files.get(found).and_then(|file| file.other_than(fix)) {
            return settled(fix, other);
        }
        match written.get(found) {
            Some(Err(error)) => Err(copied(error)),
            _ => Ok(()),
        }
    };
    fixes
        .iter()
        .zip(&identities)
        .map(|(fix, found)| outcome(fix, found).inspect_err(|_| note_unsaved(&fix.path)))
        .collect()
}

fn by_file<'a, 'b>(
    fixes: &[&'b Fix],
    checked: impl IntoIterator<Item = &'a Path>,
) -> (Vec<io::Result<Identity>>, BTreeMap<Identity, File<'b>>) {
    let place = |fix: &&Fix| stay_in_the_project(&fix.path).and_then(|()| identity(&fix.path));
    let identities: Vec<_> = fixes.iter().map(place).collect();
    let mut files: BTreeMap<Identity, File<'_>> = BTreeMap::new();
    for (fix, identity) in fixes.iter().zip(&identities) {
        if let Ok(identity) = identity {
            files.entry(*identity).or_default().fixes.push(fix);
        }
    }
    for path in checked {
        if let Some(file) = identity(path).ok().and_then(|found| files.get_mut(&found)) {
            file.see(path);
        }
    }
    (identities, files)
}

pub fn disputes<'a>(
    fixes: &[Fix],
    checked: impl IntoIterator<Item = &'a Path>,
) -> BTreeMap<PathBuf, PathBuf> {
    let fixes: Vec<&Fix> = fixes.iter().collect();
    let (identities, files) = by_file(&fixes, checked);
    fixes
        .iter()
        .zip(&identities)
        .filter_map(|(fix, identity)| {
            let other = files.get(identity.as_ref().ok()?)?.other_than(fix)?;
            Some((fix.path.clone(), other.to_path_buf()))
        })
        .collect()
}

pub fn refuse(fix: &Fix, other: &Path) -> io::Result<()> {
    settled(fix, other).inspect_err(|_| note_unsaved(&fix.path))
}

fn settled(fix: &Fix, other: &Path) -> io::Result<()> {
    let now = std::fs::read(&fix.path)?;
    if now == fix.contents {
        Ok(())
    } else if now == fix.read {
        Err(disputed(other))
    } else {
        Err(changed())
    }
}

type Written = BTreeMap<Identity, io::Result<()>>;

fn side_by_side(
    files: &BTreeMap<Identity, File<'_>>,
    write: impl Fn(&File<'_>) -> io::Result<()> + Sync,
) -> Written {
    let waiting = Mutex::new(files.iter());
    let work = || {
        let mut written = Written::new();
        loop {
            let next = lock(&waiting).next();
            let Some((identity, file)) = next else {
                return written;
            };
            _ = written.insert(*identity, write(file));
        }
    };
    let helpers = most_threads().min(files.len()).saturating_sub(1);
    std::thread::scope(|scope| {
        let helpers: Vec<_> = (0..helpers)
            .filter_map(|_| std::thread::Builder::new().spawn_scoped(scope, work).ok())
            .collect();
        let mut written = work();
        for helper in helpers {
            match helper.join() {
                Ok(more) => written.extend(more),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        written
    })
}

#[derive(Default)]
struct File<'a> {
    fixes: Vec<&'a Fix>,
    unfixed: Option<PathBuf>,
}

impl File<'_> {
    fn see(&mut self, path: &Path) {
        let is_fixed = || {
            let real = real(path);
            self.fixes
                .iter()
                .any(|fix| fix.path == path || crate::names::real(&fix.path) == real)
        };
        let comes_first = self.unfixed.as_deref().is_none_or(|unfixed| path < unfixed);
        if comes_first && !is_fixed() {
            self.unfixed = Some(path.to_path_buf());
        }
    }

    fn other_than(&self, fix: &Fix) -> Option<&Path> {
        self.fixes
            .iter()
            .filter(|other| other.contents != fix.contents)
            .map(|other| other.path.as_path())
            .chain(self.unfixed.as_deref())
            .min()
    }

    fn write(&self, rooms: &Rooms, merges: bool) -> io::Result<()> {
        let Some(first) = self.fixes.first() else {
            return Ok(());
        };
        if self.other_than(first).is_some() {
            return Ok(());
        }
        if self.fixes.iter().any(|fix| fix.read != first.read) {
            return if std::fs::read(&first.path)? == first.contents {
                Ok(())
            } else {
                Err(changed())
            };
        }
        let manner = Manner {
            merges,
            ..EVERY_NAME
        };
        put(
            rooms,
            &first.path,
            Some(&first.read),
            &first.contents,
            manner,
        )
        .map(drop)
    }
}

fn identity(path: &Path) -> io::Result<Identity> {
    Seen::behind(path).map(|seen| seen.identity())
}

fn real(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn copied(error: &io::Error) -> io::Error {
    io::Error::new(error.kind(), error.to_string())
}

fn disputed(other: &Path) -> io::Error {
    let here = std::env::current_dir().unwrap_or_default();
    io::Error::other(format!(
        "it is the same file as {}, which would not get the same text, so it was left alone",
        other.strip_prefix(here).unwrap_or(other).display()
    ))
}
