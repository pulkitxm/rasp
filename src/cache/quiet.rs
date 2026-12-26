use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::stamp::{Mark, earliest_change_from_now, link_mark, mark, was_after, was_moved_after};

const MOST_LINKS: usize = 40;

#[derive(Debug)]
struct Folder {
    before: Mark,
    modified: Option<SystemTime>,
    names: HashSet<OsString>,
}

#[derive(Debug)]
pub(crate) struct Quiet {
    since: i64,
    files: Vec<(PathBuf, Mark)>,
    folders: BTreeMap<PathBuf, Folder>,
    inside: HashSet<PathBuf>,
    listener: Option<listen::Listener>,
    is_lost: bool,
}

#[derive(Default)]
struct Places {
    seen: HashSet<PathBuf>,
    named: BTreeMap<PathBuf, HashSet<OsString>>,
    files: BTreeSet<PathBuf>,
    inside: HashSet<PathBuf>,
    links: usize,
}

impl Places {
    fn look(&mut self, path: &Path) {
        if !self.seen.insert(path.to_path_buf()) {
            return;
        }
        let Some((folder, name)) = path.parent().zip(path.components().next_back()) else {
            return;
        };
        self.look(folder);
        let names = self.named.entry(folder.to_path_buf()).or_default();
        _ = names.insert(name.as_os_str().to_os_string());
        let Ok(meta) = path.symlink_metadata() else {
            return;
        };
        if meta.is_dir() {
            _ = self.inside.insert(path.to_path_buf());
            return;
        }
        _ = self.files.insert(path.to_path_buf());
        if meta.is_symlink()
            && self.links < MOST_LINKS
            && let Ok(target) = std::fs::read_link(path)
        {
            self.links += 1;
            self.look(&folder.join(target));
            self.links -= 1;
        }
    }
}

impl Quiet {
    pub(crate) fn over<'a>(paths: impl IntoIterator<Item = &'a PathBuf>) -> Self {
        let mut places = Places::default();
        let mut is_lost = false;
        for path in paths {
            match std::path::absolute(path) {
                Ok(path) => places.look(&path),
                Err(_) => is_lost = true,
            }
        }
        let listener = listen::Listener::to(places.named.keys());
        let since = earliest_change_from_now();
        if listener.is_none() {
            rasp_write::note_own_changes();
        }
        Self {
            since,
            files: places
                .files
                .into_iter()
                .map(|path| {
                    let before = link_mark(&path);
                    (path, before)
                })
                .collect(),
            folders: places
                .named
                .into_iter()
                .map(|(path, names)| {
                    let before = mark(&path);
                    let modified = listener.is_none().then(|| modified(&path)).flatten();
                    let folder = Folder {
                        before,
                        modified,
                        names,
                    };
                    (path, folder)
                })
                .collect(),
            inside: places.inside,
            listener,
            is_lost,
        }
    }

    pub(crate) fn held(&mut self) -> bool {
        self.is_lost = self.is_lost || !self.still_holds();
        !self.is_lost
    }

    fn still_holds(&self) -> bool {
        let same = |(path, before): &(PathBuf, Mark)| link_mark(path) == *before;
        if !self.files.iter().all(same) {
            return false;
        }
        if let Some(touched) = self.listener.as_ref().and_then(listen::Listener::touched) {
            return touched
                .iter()
                .all(|(folder, name)| !self.names(folder, name));
        }
        self.files
            .iter()
            .all(|(_, before)| !was_after(*before, self.since))
            && self
                .folders
                .iter()
                .all(|(path, folder)| self.kept_its_names(path, folder))
    }

    fn kept_its_names(&self, path: &Path, folder: &Folder) -> bool {
        if mark(path) == folder.before && !was_after(folder.before, self.since) || is_shared(path) {
            return true;
        }
        let since = moment(self.since.saturating_sub(1));
        let from = folder.modified.map_or(since, |at| at.min(since));
        let mut is_explained = None;
        folder.names.iter().all(|name| {
            let inside = path.join(name);
            if cfg!(unix) && self.is_a_known_file(&inside) {
                return true;
            }
            if self.inside.contains(&inside) {
                return cfg!(unix)
                    && inside.is_dir()
                    && !inside.is_symlink()
                    && !was_moved_after(link_mark(&inside), self.since);
            }
            *is_explained.get_or_insert_with(|| {
                mark(path).is_of_the_same_file(folder.before)
                    && rasp_write::is_explained(path, from)
            })
        })
    }

    fn is_a_known_file(&self, path: &Path) -> bool {
        let at = self
            .files
            .binary_search_by(|(file, _)| file.as_path().cmp(path));
        at.is_ok_and(|at| self.files.get(at).is_some_and(|(_, mark)| mark.is_known()))
    }

    pub(crate) fn held_since(&self, later: &mut Later) -> bool {
        self.folders.iter().all(|(folder, known)| {
            let names = known.names.iter();
            names
                .map(|name| folder.join(name))
                .all(|path| later.held(&path))
        })
    }

    pub(crate) fn later(&self) -> Later {
        Later {
            since: self.since,
            known: HashMap::new(),
        }
    }

    fn names(&self, folder: &Path, name: &OsStr) -> bool {
        let alike = || {
            let mut alike = OsString::from("*.");
            alike.push(Path::new(name).extension()?);
            Some(alike)
        };
        self.folders.get(folder).is_some_and(|known| {
            known.names.contains(name) || alike().is_some_and(|alike| known.names.contains(&alike))
        })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Later {
    since: i64,
    known: HashMap<PathBuf, bool>,
}

impl Later {
    pub(crate) fn from_now() -> Self {
        if cfg!(not(target_os = "linux")) {
            rasp_write::note_own_changes();
        }
        Self {
            since: earliest_change_from_now(),
            known: HashMap::new(),
        }
    }

    pub(crate) fn held(&mut self, path: &Path) -> bool {
        std::path::absolute(path).is_ok_and(|path| self.look(&path, 0))
    }

    pub(crate) fn holds_the_same_names(&mut self, folder: &Path) -> bool {
        self.held(folder)
            && (is_shared(folder)
                || std::fs::canonicalize(folder).is_ok_and(|folder| self.kept_its_names(&folder)))
    }

    fn kept_its_names(&self, folder: &Path) -> bool {
        !was_after(mark(folder), self.since)
            || cfg!(not(target_os = "linux"))
                && rasp_write::is_explained(folder, moment(self.since))
    }

    fn look(&mut self, path: &Path, links: usize) -> bool {
        if let Some(held) = self.known.get(path) {
            return *held;
        }
        let held = path.parent().is_none_or(|folder| {
            self.look(folder, links) && self.looks_the_same(path, folder, links)
        });
        _ = self.known.insert(path.to_path_buf(), held);
        held
    }

    fn looks_the_same(&mut self, path: &Path, folder: &Path, links: usize) -> bool {
        let Ok(meta) = path.symlink_metadata() else {
            return is_shared(folder) || self.kept_its_names(folder);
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

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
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
    is_temporary(folder)
}

fn is_temporary(folder: &Path) -> bool {
    let real = |path: &Path| std::fs::canonicalize(path).ok();
    real(folder).is_some_and(|folder| real(&std::env::temp_dir()) == Some(folder))
}

#[cfg(target_os = "linux")]
mod listen {
    use nix::sys::inotify::{AddWatchFlags, InitFlags, Inotify, WatchDescriptor};

    use super::{HashMap, OsString, Path, PathBuf};
    use crate::cache::keeps_folder_times;

    #[derive(Debug)]
    pub(super) struct Listener {
        inotify: Inotify,
        folders: HashMap<WatchDescriptor, Vec<PathBuf>>,
    }

    impl Listener {
        pub(super) fn to<'a>(folders: impl Iterator<Item = &'a PathBuf>) -> Option<Self> {
            let inotify = Inotify::init(InitFlags::IN_NONBLOCK | InitFlags::IN_CLOEXEC).ok()?;
            let wanted = AddWatchFlags::IN_CREATE
                | AddWatchFlags::IN_DELETE
                | AddWatchFlags::IN_MOVE
                | AddWatchFlags::IN_MODIFY
                | AddWatchFlags::IN_ATTRIB
                | AddWatchFlags::IN_ONLYDIR;
            let mut known: HashMap<WatchDescriptor, Vec<PathBuf>> = HashMap::new();
            for folder in folders {
                if !folder.is_dir() {
                    continue;
                }
                if !keeps_folder_times(folder) {
                    return None;
                }
                let watch = inotify.add_watch(folder.as_path(), wanted).ok()?;
                known.entry(watch).or_default().push(folder.clone());
            }
            Some(Self {
                inotify,
                folders: known,
            })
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
    use super::{OsString, Path, PathBuf};

    #[derive(Debug)]
    pub(super) enum Listener {}

    impl Listener {
        pub(super) fn to<'a>(_: impl Iterator<Item = &'a PathBuf>) -> Option<Self> {
            None
        }

        pub(super) const fn touched(&self) -> Option<Vec<(&Path, OsString)>> {
            match *self {}
        }
    }
}

#[cfg(unix)]
#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::path::Path;
    use std::time::Duration;

    #[cfg(target_os = "linux")]
    use super::Later;
    use super::Quiet;

    fn held(names: &[&str], before: impl Fn(&Path), during: impl Fn(&Path)) -> [bool; 2] {
        [true, false].map(|listens| {
            let dir = tempfile::tempdir().unwrap();
            let top = dir.path().join("top");
            fs::create_dir_all(&top).unwrap();
            before(&top);
            std::thread::sleep(Duration::from_millis(40));
            let paths: Vec<_> = names.iter().map(|name| top.join(name)).collect();
            let mut quiet = Quiet::over(&paths);
            if !listens {
                quiet.listener = None;
            }
            during(&top);
            quiet.held()
        })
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
    fn a_file_that_came_and_went_is_noticed() {
        let during = |top: &Path| {
            write(&top.join("config"), "a");
            fs::remove_file(top.join("config")).unwrap();
        };
        assert_eq!(held(&["config"], |_| {}, during), [false; 2]);
        let others = held(&["other"], |_| {}, during);
        assert_eq!(others.first(), Some(&cfg!(target_os = "linux")));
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
        write(&file, "a");
        let mut quiet = Quiet::over([&file]);
        assert!(quiet.held());
        quiet.listener = None;
        assert!(!quiet.held());
        write(&file, "a");
        assert!(!quiet.held());
    }
}
