use std::borrow::Cow;
use std::ffi::{OsStr, OsString};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rustc_hash::{FxHashMap, FxHashSet};

use super::ear::{Act, Ear, Manner, Told, covers, roots, was_put_back};
use super::stamp::{
    CLOCK_TICK, Mark, earliest_change_from_now, link_mark, mark, was_after, was_moved_after,
};

const MOST_LINKS: usize = 40;

#[derive(Debug)]
struct Folder {
    before: Mark,
    names: FxHashSet<OsString>,
}

#[derive(Debug)]
pub(crate) struct Quiet {
    since: i64,
    files: FxHashMap<OsString, Mark>,
    folders: FxHashMap<OsString, Folder>,
    inside: FxHashMap<OsString, Mark>,
    listener: Option<Listener>,
    is_lost: bool,
}

#[derive(Debug)]
enum Listener {
    Inotify(listen::Listener),
    Ear(Box<Nearby>),
}

impl Listener {
    fn to<'a>(folders: impl Iterator<Item = &'a Path>) -> Option<Self> {
        if cfg!(target_os = "linux") {
            listen::Listener::to(folders).map(Self::Inotify)
        } else {
            Nearby::to(Ear::new()?, folders).map(|nearby| Self::Ear(Box::new(nearby)))
        }
    }
}

#[derive(Debug)]
struct Nearby {
    ear: Ear,
    folders: Vec<Vec<PathBuf>>,
    heard: FxHashSet<OsString>,
    told_of: FxHashSet<OsString>,
}

impl Nearby {
    fn to<'a>(mut ear: Ear, folders: impl Iterator<Item = &'a Path>) -> Option<Self> {
        let known: Vec<(PathBuf, PathBuf)> = folders
            .filter(|folder| folder.is_dir())
            .filter_map(|folder| Some((folder.to_path_buf(), std::fs::canonicalize(folder).ok()?)))
            .collect();
        let real: Vec<PathBuf> = known.iter().map(|(_, real)| real.clone()).collect();
        let here = std::env::current_dir()
            .and_then(std::fs::canonicalize)
            .ok()?;
        let roots = roots(&real, &here, ear.manner());
        let mut nearby: Vec<Vec<PathBuf>> = Vec::new();
        let mut heard = FxHashSet::default();
        for (folder, real) in known {
            if covers(&roots, &real)
                && let Some(id) = ear.folder(&real)
            {
                if nearby.len() <= id {
                    nearby.resize_with(id + 1, Vec::new);
                }
                _ = heard.insert(folder.as_os_str().to_owned());
                if let Some(names) = nearby.get_mut(id) {
                    names.push(folder);
                }
            }
        }
        ear.listen(roots).then(|| Self {
            ear,
            folders: nearby,
            heard,
            told_of: FxHashSet::default(),
        })
    }

    fn take(&mut self) -> Option<Vec<Told>> {
        let told = self.ear.take()?;
        for event in &told {
            let explains = match event.act {
                Act::Went | Act::MovedAway | Act::Moved => true,
                Act::Came | Act::MovedHere => self.ear.manner() != Manner::Merged,
                Act::Text => false,
            };
            if explains {
                let folders = self.folders.get(event.folder).into_iter().flatten();
                self.told_of
                    .extend(folders.map(|folder| folder.as_os_str().to_owned()));
            }
        }
        Some(told)
    }
}

#[derive(Default)]
struct Places {
    seen: FxHashSet<OsString>,
    named: FxHashMap<OsString, FxHashSet<OsString>>,
    files: Vec<OsString>,
    inside: FxHashMap<OsString, Mark>,
    links: usize,
}

impl Places {
    fn look(&mut self, path: &Path) {
        if self.seen.contains(path.as_os_str()) {
            return;
        }
        _ = self.seen.insert(path.as_os_str().to_owned());
        let mut parts = path.components();
        let Some(name) = parts.next_back() else {
            return;
        };
        if matches!(name, Component::RootDir | Component::Prefix(_)) {
            return;
        }
        let folder = parts.as_path();
        self.look(folder);
        let name = name.as_os_str().to_owned();
        if let Some(names) = self.named.get_mut(folder.as_os_str()) {
            _ = names.insert(name);
        } else {
            let names = std::iter::once(name).collect();
            drop(self.named.insert(folder.as_os_str().to_owned(), names));
        }
        let Ok(meta) = path.symlink_metadata() else {
            return;
        };
        if meta.is_dir() {
            let known = Mark::of(path, &meta);
            _ = self.inside.insert(path.as_os_str().to_owned(), known);
            return;
        }
        self.files.push(path.as_os_str().to_owned());
        if meta.is_symlink()
            && self.links < MOST_LINKS
            && let Ok(target) = std::fs::read_link(path)
        {
            self.links += 1;
            let target = folder.join(target);
            self.look(&std::path::absolute(&target).unwrap_or(target));
            self.links -= 1;
        }
    }
}

impl Quiet {
    pub(crate) fn over<'a>(paths: impl IntoIterator<Item = &'a PathBuf>) -> Self {
        let mut places = Places::default();
        let mut is_lost = false;
        for path in paths {
            match whole(path) {
                Ok(path) => places.look(&path),
                Err(_) => is_lost = true,
            }
        }
        let listener = Listener::to(places.named.keys().map(Path::new));
        let since = earliest_change_from_now();
        let is_partly_deaf = match &listener {
            Some(Listener::Inotify(inotify)) => inotify.is_partly_deaf(),
            Some(Listener::Ear(_)) | None => true,
        };
        if is_partly_deaf {
            rasp_write::note_own_changes();
        }
        let files = places
            .files
            .into_iter()
            .map(|path| {
                let before = link_mark(Path::new(&path));
                (path, before)
            })
            .collect();
        let folders = places
            .named
            .into_iter()
            .map(|(path, names)| {
                let before = mark(Path::new(&path));
                let folder = Folder { before, names };
                (path, folder)
            })
            .collect();
        Self {
            since,
            files,
            folders,
            inside: places.inside,
            listener,
            is_lost,
        }
    }

    pub(crate) fn held(&mut self) -> bool {
        self.is_lost = self.is_lost || !self.still_holds();
        !self.is_lost
    }

    fn still_holds(&mut self) -> bool {
        let same = |(path, before): (&OsString, &Mark)| link_mark(Path::new(path)) == *before;
        if !self.files.iter().all(same) {
            return false;
        }
        if let Some(Listener::Inotify(inotify)) = &self.listener
            && let Some(touched) = inotify.touched()
        {
            return touched
                .iter()
                .all(|(folder, name)| !self.names(folder, name))
                && (!inotify.is_partly_deaf()
                    || self.kept_their_times(|folder| inotify.is_deaf_to(folder)));
        }
        if let Some(Listener::Ear(nearby)) = &mut self.listener {
            let manner = nearby.ear.manner();
            let is_as_before = |(path, folder): (&OsString, &Folder)| {
                mark(Path::new(path)) == folder.before && !was_after(folder.before, self.since)
            };
            let has_waited = manner != Manner::Merged || !self.folders.iter().all(is_as_before);
            if has_waited
                && let Some(told) = nearby.take()
                && let Some(Listener::Ear(nearby)) = &self.listener
            {
                return self.held_through(&told, nearby);
            }
        }
        self.kept_their_times(|_| true)
    }

    fn held_through(&self, told: &[Told], nearby: &Nearby) -> bool {
        let manner = nearby.ear.manner();
        let names_of = |folder: &Path| -> FxHashSet<String> {
            let known = self.folders.get(folder.as_os_str());
            let names = known.into_iter().flat_map(|known| &known.names);
            names
                .map(|name| manner.alike(&name.to_string_lossy()))
                .collect()
        };
        let mut wanted: FxHashMap<&Path, FxHashSet<String>> = FxHashMap::default();
        let is_harmless = told.iter().all(|event| {
            let name = manner.alike(&event.name);
            let like_it = name.rsplit_once('.').map(|(_, end)| format!("*.{end}"));
            let folders = nearby.folders.get(event.folder).into_iter().flatten();
            folders.map(PathBuf::as_path).all(|folder| {
                let names = wanted.entry(folder).or_insert_with(|| names_of(folder));
                let is_named = names.contains(&name)
                    || like_it.as_ref().is_some_and(|all| names.contains(all));
                !is_named || self.is_settled(folder, event, manner)
            })
        });
        is_harmless
            && self.kept_their_times(|folder| !nearby.heard.contains(folder.as_os_str()))
            && self
                .folders
                .iter()
                .filter(|(path, _)| nearby.heard.contains(*path) && !nearby.told_of.contains(*path))
                .all(|(path, folder)| self.kept_its_names(Path::new(path), folder))
    }

    fn is_settled(&self, folder: &Path, event: &Told, manner: Manner) -> bool {
        let path = folder.join(&event.name);
        let is_text = event.act == Act::Text;
        let is_merged = manner == Manner::Merged;
        if let Some(known) = self
            .files
            .get(path.as_os_str())
            .filter(|mark| mark.is_known())
        {
            return (is_text || is_merged) && !was_after(*known, self.since);
        }
        if let Some(known) = self.inside.get(path.as_os_str()) {
            let has_moved = matches!(event.act, Act::Moved | Act::MovedAway | Act::MovedHere);
            return (is_text || is_merged)
                && path.is_dir()
                && !was_put_back(&path, *known, moment(self.since), has_moved);
        }
        is_merged
            && self.folders.get(folder.as_os_str()).is_some_and(|known| {
                mark(folder) == known.before && !was_after(known.before, self.since)
            })
    }

    fn kept_their_times(&self, is_unheard: impl Fn(&Path) -> bool) -> bool {
        self.files
            .iter()
            .filter(|(path, _)| Path::new(path).parent().is_none_or(&is_unheard))
            .all(|(_, before)| !was_after(*before, self.since))
            && self
                .folders
                .iter()
                .map(|(path, folder)| (Path::new(path), folder))
                .filter(|(path, _)| is_unheard(path))
                .all(|(path, folder)| self.kept_its_names(path, folder))
    }

    fn kept_its_names(&self, path: &Path, folder: &Folder) -> bool {
        if mark(path) == folder.before && !was_after(folder.before, self.since) || is_shared(path) {
            return true;
        }
        let since = moment(self.since.saturating_sub(1));
        let mut is_explained = None;
        folder.names.iter().all(|name| {
            let inside = path.join(name);
            if cfg!(unix) && self.is_a_known_file(&inside) {
                return true;
            }
            if let Some(known) = self.inside.get(inside.as_os_str()) {
                let now = link_mark(&inside);
                return inside.is_dir()
                    && !inside.is_symlink()
                    && now.was_made_with(*known)
                    && !was_moved_after(now, self.since);
            }
            *is_explained.get_or_insert_with(|| {
                mark(path).is_of_the_same_file(folder.before)
                    && folder.before.modified().is_some_and(|before| {
                        rasp_write::is_explained(path, before.min(since), before)
                    })
            })
        })
    }

    fn is_a_known_file(&self, path: &Path) -> bool {
        self.files
            .get(path.as_os_str())
            .is_some_and(|mark| mark.is_known())
    }

    pub(crate) fn held_since(&self, later: &mut Later) -> bool {
        self.began_unchanged_since(later.since)
            || self.folders.iter().all(|(folder, known)| {
                let names = known.names.iter();
                names
                    .map(|name| Path::new(folder).join(name))
                    .all(|path| later.look(&path, 0))
            })
    }

    fn began_unchanged_since(&self, since: i64) -> bool {
        let folders = self.folders.values().map(|folder| folder.before);
        !self.is_lost
            && self
                .files
                .values()
                .copied()
                .chain(folders)
                .all(|mark| !was_after(mark, since))
    }

    pub(crate) fn later(&self) -> Later {
        Later {
            since: self.since,
            known: FxHashMap::default(),
            folders: FxHashMap::default(),
        }
    }

    fn names(&self, folder: &Path, name: &OsStr) -> bool {
        let alike = || {
            let mut alike = OsString::from("*.");
            alike.push(Path::new(name).extension()?);
            Some(alike)
        };
        self.folders.get(folder.as_os_str()).is_some_and(|known| {
            known.names.contains(name) || alike().is_some_and(|alike| known.names.contains(&alike))
        })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Later {
    since: i64,
    known: FxHashMap<OsString, bool>,
    folders: FxHashMap<OsString, bool>,
}

impl Later {
    pub(crate) fn from_now() -> Self {
        if cfg!(not(target_os = "linux")) {
            rasp_write::note_own_changes();
        }
        Self {
            since: earliest_change_from_now(),
            known: FxHashMap::default(),
            folders: FxHashMap::default(),
        }
    }

    pub(crate) fn held(&mut self, path: &Path) -> bool {
        whole(path).is_ok_and(|path| self.look(&path, 0))
    }

    pub(crate) fn holds_the_same_names(&mut self, folder: &Path) -> bool {
        self.held(folder)
            && (is_shared(folder)
                || std::fs::canonicalize(folder).is_ok_and(|folder| self.kept_its_names(&folder)))
    }

    fn kept_its_names(&self, folder: &Path) -> bool {
        let since = moment(self.since.saturating_sub(1));
        !was_after(mark(folder), self.since)
            || rasp_write::is_our_own_change(folder, since)
            || cfg!(not(target_os = "linux")) && {
                let asked = moment(self.since.saturating_add(CLOCK_TICK));
                rasp_write::is_explained(folder, since, asked)
            }
    }

    fn look(&mut self, path: &Path, links: usize) -> bool {
        if let Some(held) = self.known.get(path.as_os_str()) {
            return *held;
        }
        let held = path.parent().is_none_or(|folder| {
            self.look(folder, links) && self.looks_the_same(path, folder, links)
        });
        _ = self.known.insert(path.as_os_str().to_owned(), held);
        held
    }

    fn looks_the_same(&mut self, path: &Path, folder: &Path, links: usize) -> bool {
        let Ok(meta) = path.symlink_metadata() else {
            if let Some(held) = self.folders.get(folder.as_os_str()) {
                return *held;
            }
            let held = is_shared(folder) || self.kept_its_names(folder);
            _ = self.folders.insert(folder.as_os_str().to_owned(), held);
            return held;
        };
        if meta.is_dir() {
            return !was_moved_after(link_mark(path), self.since);
        }
        if was_after(link_mark(path), self.since) {
            return false;
        }
        !meta.is_symlink()
            || links >= MOST_LINKS
            || std::fs::read_link(path)
                .is_ok_and(|target| self.look(&folder.join(target), links + 1))
    }
}

fn whole(path: &Path) -> std::io::Result<Cow<'_, Path>> {
    if cfg!(unix) && path.is_absolute() {
        Ok(Cow::Borrowed(path))
    } else {
        std::path::absolute(path).map(Cow::Owned)
    }
}

fn moment(nanos: i64) -> SystemTime {
    UNIX_EPOCH + Duration::from_nanos(u64::try_from(nanos).unwrap_or_default())
}

#[cfg(unix)]
fn is_shared(folder: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    const FOR_ALL: u32 = 0o1002;
    std::fs::metadata(folder).is_ok_and(|meta| meta.permissions().mode() & FOR_ALL == FOR_ALL)
        || is_temporary(folder)
}

#[cfg(not(unix))]
fn is_shared(folder: &Path) -> bool {
    let of_every_program = std::env::var_os("LOCALAPPDATA");
    is_temporary(folder)
        || of_every_program.is_some_and(|known| is_the_folder(folder, Path::new(&known)))
}

fn is_temporary(folder: &Path) -> bool {
    is_the_folder(folder, &std::env::temp_dir())
}

fn is_the_folder(folder: &Path, known: &Path) -> bool {
    let real = |path: &Path| std::fs::canonicalize(path).ok();
    real(folder).is_some_and(|folder| real(known) == Some(folder))
}

#[cfg(target_os = "linux")]
mod listen {
    use std::collections::HashMap;

    use nix::sys::inotify::{AddWatchFlags, InitFlags, Inotify, WatchDescriptor};

    use super::{FxHashSet, OsString, Path, PathBuf};
    use crate::cache::keeps_folder_times;

    #[derive(Debug)]
    pub(super) struct Listener {
        inotify: Inotify,
        folders: HashMap<WatchDescriptor, Vec<PathBuf>>,
        unheard: FxHashSet<OsString>,
    }

    impl Listener {
        pub(super) fn to<'a>(folders: impl Iterator<Item = &'a Path>) -> Option<Self> {
            let inotify = Inotify::init(InitFlags::IN_NONBLOCK | InitFlags::IN_CLOEXEC).ok()?;
            let wanted = AddWatchFlags::IN_CREATE
                | AddWatchFlags::IN_DELETE
                | AddWatchFlags::IN_MOVE
                | AddWatchFlags::IN_MODIFY
                | AddWatchFlags::IN_ATTRIB
                | AddWatchFlags::IN_ONLYDIR;
            let mut known: HashMap<WatchDescriptor, Vec<PathBuf>> = HashMap::new();
            let mut unheard = FxHashSet::default();
            for folder in folders {
                if !folder.is_dir() {
                    continue;
                }
                if keeps_folder_times(folder)
                    && let Ok(watch) = inotify.add_watch(folder, wanted)
                {
                    known.entry(watch).or_default().push(folder.to_path_buf());
                } else {
                    _ = unheard.insert(folder.as_os_str().to_owned());
                }
            }
            Some(Self {
                inotify,
                folders: known,
                unheard,
            })
        }

        pub(super) fn is_partly_deaf(&self) -> bool {
            !self.unheard.is_empty()
        }

        pub(super) fn is_deaf_to(&self, folder: &Path) -> bool {
            self.unheard.contains(folder.as_os_str())
        }

        pub(super) fn touched(&self) -> Option<Vec<(&Path, OsString)>> {
            let mut touched = Vec::new();
            loop {
                let events = match self.inotify.read_events() {
                    Ok(events) => events,
                    Err(nix::errno::Errno::EAGAIN) => return Some(touched),
                    Err(_) => return None,
                };
                for event in events {
                    if event.mask.contains(AddWatchFlags::IN_Q_OVERFLOW) {
                        return None;
                    }
                    let folders = self.folders.get(&event.wd).into_iter().flatten();
                    if let Some(name) = event.name {
                        touched.extend(folders.map(|folder| (folder.as_path(), name.clone())));
                    }
                }
            }
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod listen {
    use std::convert::Infallible;

    use super::{OsString, Path};

    #[derive(Debug)]
    pub(super) struct Listener(Infallible);

    impl Listener {
        pub(super) fn to<'a>(_: impl Iterator<Item = &'a Path>) -> Option<Self> {
            None
        }

        pub(super) const fn is_partly_deaf(&self) -> bool {
            match self.0 {}
        }

        pub(super) const fn is_deaf_to(&self, _: &Path) -> bool {
            match self.0 {}
        }

        pub(super) const fn touched(&self) -> Option<Vec<(&Path, OsString)>> {
            match self.0 {}
        }
    }
}

#[cfg(test)]
mod folder_tests {
    use std::fs;
    use std::path::Path;
    use std::time::Duration;

    use super::Quiet;

    fn held(during: impl Fn(&Path)) -> bool {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().join("top");
        fs::create_dir_all(top.join("deep/er")).unwrap();
        fs::write(top.join("deep/er/there"), "a").unwrap();
        std::thread::sleep(Duration::from_millis(60));
        let mut quiet = Quiet::over(&[top.join("deep/er/there")]);
        quiet.listener = None;
        during(&top);
        quiet.held()
    }

    #[test]
    fn a_new_neighbour_of_a_folder_is_no_change() {
        assert!(held(|_| {}));
        assert!(held(|top| fs::write(top.join("new"), "a").unwrap()));
        assert!(held(|top| fs::create_dir_all(top.join("new")).unwrap()));
        assert!(held(|top| {
            fs::write(top.join("new"), "a").unwrap();
            fs::remove_file(top.join("new")).unwrap();
        }));
    }

    #[test]
    fn another_folder_in_the_place_of_a_known_one_is_noticed() {
        assert!(!held(|top| {
            fs::rename(top.join("deep"), top.join("old")).unwrap();
            fs::create_dir_all(top.join("deep/er")).unwrap();
            fs::write(top.join("deep/er/there"), "a").unwrap();
        }));
        assert!(!held(|top| fs::remove_dir_all(top.join("deep")).unwrap()));
        assert!(!held(
            |top| fs::write(top.join("deep/er/there"), "b").unwrap()
        ));
    }
}

#[cfg(unix)]
#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::path::Path;
    use std::time::Duration;

    use super::Later;
    use super::Quiet;
    #[cfg(target_os = "linux")]
    use super::{Ear, Listener, Manner, Nearby, link_mark, was_after};

    fn held(names: &[&str], before: impl Fn(&Path), during: impl Fn(&Path)) -> [bool; 2] {
        #[cfg(target_os = "linux")]
        let through_an_ear = [Manner::Late, Manner::Merged].map(|manner| {
            held_with(names, &before, &during, &|quiet| {
                let folders = quiet.folders.keys().map(Path::new);
                let nearby = Nearby::to(Ear::of(manner).unwrap(), folders).unwrap();
                quiet.listener = Some(Listener::Ear(Box::new(nearby)));
                rasp_write::note_own_changes();
            })
        });
        let found = [
            held_with(names, &before, &during, &|_| {}),
            held_with(names, &before, &during, &|quiet| quiet.listener = None),
        ];
        #[cfg(target_os = "linux")]
        assert_eq!(through_an_ear, [*found.first().unwrap(); 2]);
        found
    }

    fn held_with(
        names: &[&str],
        before: &dyn Fn(&Path),
        during: &dyn Fn(&Path),
        listen: &dyn Fn(&mut Quiet),
    ) -> bool {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().join("top");
        fs::create_dir_all(&top).unwrap();
        before(&top);
        std::thread::sleep(Duration::from_millis(40));
        let paths: Vec<_> = names.iter().map(|name| top.join(name)).collect();
        let mut quiet = Quiet::over(&paths);
        listen(&mut quiet);
        during(&top);
        quiet.held()
    }

    fn write(path: &Path, text: &str) {
        fs::write(path, text).unwrap();
    }

    #[test]
    fn nothing_happened() {
        let before = |top: &Path| write(&top.join("there"), "a");
        assert_eq!(
            held(&["there", "missing", "no/folder/x"], before, |_| {}),
            [true; 2]
        );
    }

    #[test]
    fn a_folder_that_we_made_beside_a_missing_config_is_no_doubt() {
        let held = |during: &dyn Fn(&Path)| {
            let dir = tempfile::tempdir().unwrap();
            let top = dir.path().join("top");
            fs::create_dir_all(&top).unwrap();
            std::thread::sleep(Duration::from_millis(40));
            let mut later = Later::from_now();
            during(&top);
            later.held(&top.join("config"))
        };
        let own = |top: &Path| rasp_write::create_folders(&top.join("cache/own")).unwrap();
        let come_and_go = |top: &Path| {
            write(&top.join("config"), "a");
            fs::remove_file(top.join("config")).unwrap();
            std::thread::sleep(Duration::from_millis(40));
        };
        assert!(held(&own));
        assert!(!held(&come_and_go));
        assert!(!held(&|top| {
            come_and_go(top);
            own(top);
        }));
    }

    #[test]
    fn a_file_that_came_and_went_is_noticed() {
        let during = |top: &Path| {
            write(&top.join("config"), "a");
            fs::remove_file(top.join("config")).unwrap();
        };
        assert_eq!(held(&["config"], |_| {}, during), [false; 2]);
        let others = held(&["other"], |_| {}, during);
        assert_eq!(others.first(), Some(&true));
    }

    #[test]
    fn a_folder_that_came_and_went_is_noticed() {
        let during = |top: &Path| {
            fs::create_dir_all(top.join("a/b")).unwrap();
            write(&top.join("a/b/config"), "a");
            fs::remove_dir_all(top.join("a")).unwrap();
        };
        assert_eq!(held(&["a/b/config"], |_| {}, during), [false; 2]);
    }

    #[test]
    fn a_file_that_held_another_text_is_noticed() {
        let before = |top: &Path| write(&top.join("config"), "a");
        let during = |top: &Path| {
            write(&top.join("config"), "b");
            write(&top.join("config"), "a");
        };
        assert_eq!(held(&["config"], before, during), [false; 2]);
    }

    #[test]
    fn a_folder_that_was_another_one_is_noticed() {
        let before = |top: &Path| {
            for name in ["a", "b"] {
                fs::create_dir_all(top.join(name)).unwrap();
                write(&top.join(name).join("config"), name);
            }
        };
        let during = |top: &Path| {
            for (from, to) in [("a", "c"), ("b", "a"), ("a", "b"), ("c", "a")] {
                fs::rename(top.join(from), top.join(to)).unwrap();
            }
        };
        assert_eq!(held(&["a/config"], before, during), [false; 2]);
    }

    #[test]
    fn a_link_that_led_elsewhere_is_noticed() {
        let before = |top: &Path| {
            write(&top.join("one"), "1");
            write(&top.join("two"), "2");
            symlink("one", top.join("config")).unwrap();
        };
        let during = |top: &Path| {
            for target in ["two", "one"] {
                fs::remove_file(top.join("config")).unwrap();
                symlink(target, top.join("config")).unwrap();
            }
        };
        assert_eq!(held(&["config"], before, during), [false; 2]);
        let target = |top: &Path| {
            write(&top.join("one"), "2");
            write(&top.join("one"), "1");
        };
        assert_eq!(held(&["config"], before, target), [false; 2]);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_new_file_does_not_hide_one_that_came_and_went() {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().join("top");
        fs::create_dir_all(&top).unwrap();
        let mut later = Later::from_now();
        write(&top.join("config"), "a");
        fs::remove_file(top.join("config")).unwrap();
        write(&top.join("other"), "a");
        assert!(!later.held(&top.join("config")));
    }

    #[test]
    fn a_file_from_just_before_does_not_hide_one_that_came_and_went() {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().join("top");
        fs::create_dir_all(&top).unwrap();
        write(&top.join("other"), "a");
        let mut quiet = Quiet::over([&top.join("config")]);
        quiet.listener = None;
        write(&top.join("config"), "a");
        fs::remove_file(top.join("config")).unwrap();
        assert!(!quiet.held());
    }

    #[test]
    fn a_folder_that_may_not_be_read_does_not_hide_the_others() {
        use std::os::unix::fs::PermissionsExt as _;
        let closed = |name: &'static str, during: &dyn Fn(&Path)| {
            let dir = tempfile::tempdir().unwrap();
            let top = dir.path().join("closed");
            fs::create_dir_all(top.join("project")).unwrap();
            let allow = |mode| {
                fs::set_permissions(&top, fs::Permissions::from_mode(mode)).unwrap();
            };
            allow(0o311);
            std::thread::sleep(Duration::from_millis(40));
            let mut quiet = Quiet::over([&top.join(name)]);
            during(&top);
            let held = quiet.held();
            allow(0o755);
            held
        };
        let come_and_go = |path: &Path| {
            write(path, "a");
            fs::remove_file(path).unwrap();
        };
        assert!(closed("project/config", &|_| {}));
        assert!(!closed("project/config", &|top| {
            come_and_go(&top.join("project/config"));
        }));
        assert!(!closed("config", &|top| come_and_go(&top.join("config"))));
        let other = closed("project/config", &|top| {
            come_and_go(&top.join("project/other"));
        });
        assert!(other || cfg!(target_vendor = "apple"));
    }

    #[test]
    fn what_happened_before_the_look_began_is_noticed_too() {
        let since = |before: &dyn Fn(&Path)| {
            let dir = tempfile::tempdir().unwrap();
            let top = dir.path().join("top");
            fs::create_dir_all(&top).unwrap();
            write(&top.join("there"), "a");
            std::thread::sleep(Duration::from_millis(40));
            let mut later = Later::from_now();
            before(&top);
            let mut quiet = Quiet::over(&[top.join("there"), top.join("missing")]);
            quiet.held_since(&mut later) && quiet.held()
        };
        assert!(since(&|_| {}));
        assert!(!since(&|top| write(&top.join("there"), "a")));
        assert!(!since(&|top| {
            write(&top.join("missing"), "a");
            fs::remove_file(top.join("missing")).unwrap();
        }));
    }

    #[test]
    fn links_in_a_circle_end() {
        let before = |top: &Path| {
            symlink("b/../a", top.join("a")).unwrap();
            symlink("a", top.join("b")).unwrap();
        };
        assert_eq!(held(&["a/config", "b"], before, |_| {}), [true; 2]);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_change_in_the_tick_of_the_clock_of_the_first_look_is_in_doubt() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config");
        let mut quiet = loop {
            write(&file, "a");
            let quiet = Quiet::over([&file]);
            if was_after(link_mark(&file), quiet.since) {
                break quiet;
            }
        };
        assert!(quiet.held());
        quiet.listener = None;
        assert!(!quiet.held());
        write(&file, "a");
        assert!(!quiet.held());
    }
}
