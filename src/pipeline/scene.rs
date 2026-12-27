use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use super::cache::{Content, Reads};
use crate::cache::{Mark, link_mark, mark};

const MOST_FOLDERS: usize = 20_000;

pub(crate) type Look = (Mark, Option<Mark>);

pub(crate) fn look(path: &Path) -> Look {
    let behind = path.is_symlink().then(|| mark(path));
    (link_mark(path), behind)
}

pub(crate) fn looks(paths: impl IntoIterator<Item = PathBuf>) -> Vec<(PathBuf, Look)> {
    let seen = paths.into_iter().map(|path| {
        let look = look(&path);
        (path, look)
    });
    seen.collect()
}

pub(crate) fn changed(seen: &[(PathBuf, Look)]) -> Option<&Path> {
    seen.iter()
        .find(|(path, before)| look(path) != *before)
        .map(|(path, _)| path.as_path())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    not(target_os = "linux"),
    expect(dead_code, reason = "only Linux tells what happened to each name")
)]
enum What {
    Created,
    Written,
    Altered,
    CameFrom(u32),
    WentTo(u32),
    Deleted,
}

#[derive(Debug)]
struct Event {
    folder: usize,
    name: String,
    what: What,
    is_folder: bool,
}

#[derive(Debug, Default)]
struct Story {
    all: Vec<What>,
    is_folder: bool,
}

impl What {
    const fn is_a_change_of_text(self) -> bool {
        matches!(self, Self::Written | Self::Altered)
    }
}

impl Story {
    fn is_one_write(&self) -> bool {
        let count =
            |wanted: fn(What) -> bool| self.all.iter().filter(|what| wanted(**what)).count();
        let writes = count(|what| matches!(what, What::Written | What::CameFrom(_)));
        let altered = count(|what| what == What::Altered);
        writes <= 1 && altered <= 1 && writes + altered == self.all.len() && !self.all.is_empty()
    }

    fn was_named(&self) -> bool {
        self.all.iter().any(|what| !what.is_a_change_of_text())
    }

    fn was_gone(&self) -> bool {
        self.all
            .iter()
            .any(|what| matches!(what, What::WentTo(_) | What::Deleted))
    }

    fn is_ours(&self, path: &Path, passing: &[PathBuf]) -> bool {
        if passing.is_empty() {
            return false;
        }
        let path = crate::cache::passing::real(path);
        let taken = passing.iter().filter(|taken| **taken == path).count();
        let count = |wanted: What| self.all.iter().filter(|what| **what == wanted).count();
        let names = self.all.iter().filter(|what| !what.is_a_change_of_text());
        self.all.first() == Some(&What::Created)
            && self.all.last() == Some(&What::Deleted)
            && [What::Created, What::Deleted].map(count) == [taken; 2]
            && names.count() == 2 * taken
    }

    fn became(&self) -> Option<u32> {
        match (self.all.first(), self.all.last()) {
            (Some(What::Created), Some(What::WentTo(cookie))) => Some(*cookie),
            _ => None,
        }
    }
}

fn joined(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_owned()
    } else {
        format!("{folder}/{name}")
    }
}

fn last(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

fn is_scratch(name: &str) -> bool {
    let is_from = |start: &str, end: &str| name.starts_with(start) && name.ends_with(end);
    is_from(".rasp-", ".tmp")
        || is_from(".", ".swp")
        || is_from(".", ".swx")
        || name.contains(".timestamp-")
        || name.ends_with('~')
        || matches!(name, "4913" | ".git" | ".rasp")
}

#[derive(Debug)]
pub(super) struct Scene {
    dir: PathBuf,
    content: Arc<Content>,
    reads: Reads,
    others: Vec<(PathBuf, Look)>,
    since: SystemTime,
    folders: HashMap<usize, Vec<String>>,
    place: usize,
}

#[derive(Debug, Default)]
pub(super) struct Witness {
    listener: Option<listen::Listener>,
    has_tried: bool,
    is_lost: bool,
    events: Vec<Event>,
}

impl Witness {
    pub(super) fn begin(
        &mut self,
        dir: &Path,
        content: Arc<Content>,
        reads: Reads,
        others: Vec<(PathBuf, Look)>,
    ) -> Scene {
        if !self.has_tried {
            self.has_tried = true;
            self.listener = listen::Listener::new();
            if self.listener.is_none() {
                rasp_write::note_own_changes();
            }
        }
        self.gather();
        let wanted: Vec<&String> = content
            .folders
            .iter()
            .map(|(folder, _)| folder)
            .filter(|folder| reads.may_be_below(folder))
            .collect();
        let mut folders: HashMap<usize, Vec<String>> = HashMap::new();
        if wanted.len() > MOST_FOLDERS {
            self.is_lost = true;
        }
        if !self.is_lost
            && let Some(listener) = &mut self.listener
        {
            for folder in wanted {
                match listener.add(&dir.join(folder)) {
                    Some(id) => folders.entry(id).or_default().push(folder.clone()),
                    None => self.is_lost |= dir.join(folder).is_dir(),
                }
            }
        }
        Scene {
            dir: dir.to_path_buf(),
            content,
            reads,
            others,
            since: SystemTime::now(),
            folders,
            place: self.events.len(),
        }
    }

    #[cfg_attr(
        not(target_os = "linux"),
        expect(
            clippy::missing_const_for_fn,
            reason = "only Linux has events to gather"
        )
    )]
    fn gather(&mut self) {
        if let Some(listener) = &mut self.listener
            && !self.is_lost
        {
            self.is_lost = !listener.take(&mut self.events);
        }
    }

    pub(super) fn rest(&mut self) {
        self.gather();
        self.events.clear();
    }

    pub(super) fn doubt(
        &mut self,
        scene: &Scene,
        now: &Content,
        passing: &[PathBuf],
    ) -> Option<String> {
        self.gather();
        if let Some(path) = changed(&scene.others) {
            let path = path.strip_prefix(&scene.dir).unwrap_or(path);
            return Some(path.display().to_string());
        }
        let is_heard = self.listener.is_some() && !self.is_lost;
        let stories = is_heard.then(|| self.stories(scene));
        let known: HashMap<&String, &Look> = now.files.iter().zip(&now.looks).collect();
        let rewritten = scene
            .content
            .files
            .iter()
            .zip(&scene.content.looks)
            .filter(|(name, before)| known.get(name) != Some(before))
            .find(|(name, _)| {
                let story = stories.as_ref().and_then(|all| all.get(*name));
                !story.is_some_and(Story::is_one_write)
            });
        if let Some((name, _)) = rewritten {
            return Some(name.clone());
        }
        stories.as_ref().map_or_else(
            || unexplained(scene, now).or_else(|| left_empty(scene, now)),
            |stories| came_and_went(scene, stories, passing),
        )
    }

    fn stories(&self, scene: &Scene) -> BTreeMap<String, Story> {
        let mut stories: BTreeMap<String, Story> = BTreeMap::new();
        for event in self.events.iter().skip(scene.place) {
            for folder in scene.folders.get(&event.folder).into_iter().flatten() {
                let story = stories.entry(joined(folder, &event.name)).or_default();
                story.all.push(event.what);
                story.is_folder |= event.is_folder;
            }
        }
        stories
    }
}

fn came_and_went(
    scene: &Scene,
    stories: &BTreeMap<String, Story>,
    passing: &[PathBuf],
) -> Option<String> {
    let before: HashSet<&String> = scene.content.folders.iter().map(|(at, _)| at).collect();
    let replaced: HashMap<u32, &String> = stories
        .iter()
        .flat_map(|(name, story)| {
            let cookies = story.all.iter().filter_map(|what| match what {
                What::CameFrom(cookie) => Some(*cookie),
                _ => None,
            });
            cookies.map(move |cookie| (cookie, name))
        })
        .collect();
    let is_draft = |name: &str, story: &Story| {
        let target = story.became().and_then(|cookie| replaced.get(&cookie));
        target.is_some_and(|target| {
            last(name).starts_with("sed") || last(name).contains(last(target.as_str()))
        })
    };
    let suspects: Vec<(&String, bool)> = stories
        .iter()
        .filter(|(name, story)| !story.is_ours(&scene.dir.join(name), passing))
        .filter(|(name, story)| {
            story.was_named() && !is_scratch(last(name)) && !is_draft(name, story)
        })
        .filter(|(name, story)| {
            let path = scene.dir.join(name);
            if !story.is_folder {
                return scene.reads.file(name) && path.symlink_metadata().is_err();
            }
            let is_empty = || rasp_write::list(&path).map_or(true, |entries| entries.is_empty());
            let was_replaced = before.contains(*name) && story.was_gone();
            let left_nothing = !before.contains(*name) && is_empty();
            scene.reads.may_be_below(name) && (was_replaced || left_nothing)
        })
        .map(|(name, story)| (name, story.is_folder))
        .collect();
    first_that_counts(scene, &suspects)
}

fn is_apart(name: &str, apart: &[String]) -> bool {
    apart.iter().any(|folder| {
        name.strip_prefix(folder.as_str())
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    })
}

fn first_that_counts(scene: &Scene, suspects: &[(&String, bool)]) -> Option<String> {
    let apart = &scene.content.apart;
    let beyond_git = suspects.iter().find(|(name, _)| is_apart(name, apart));
    if let Some((name, _)) = beyond_git {
        return Some((*name).clone());
    }
    if suspects.is_empty() {
        return None;
    }
    let asked: Vec<String> = suspects
        .iter()
        .map(|(name, is_folder)| joined(name, if *is_folder { "_" } else { "" }))
        .map(|name| name.trim_end_matches('/').to_owned())
        .collect();
    let names: Vec<&str> = asked.iter().map(String::as_str).collect();
    let ignored: BTreeSet<String> = crate::hooks::git::ignored(&scene.dir, &names)
        .unwrap_or_default()
        .into_iter()
        .collect();
    asked
        .iter()
        .zip(suspects)
        .find(|(asked, _)| !ignored.contains(*asked))
        .map(|(_, (name, _))| (*name).clone())
}

fn left_empty(scene: &Scene, now: &Content) -> Option<String> {
    let before: HashSet<&String> = scene.content.folders.iter().map(|(at, _)| at).collect();
    now.folders
        .iter()
        .map(|(folder, _)| folder)
        .filter(|folder| !before.contains(folder) && scene.reads.may_be_below(folder))
        .find(|folder| {
            rasp_write::list(&scene.dir.join(folder)).map_or(true, |entries| entries.is_empty())
        })
        .cloned()
}

fn unexplained(scene: &Scene, now: &Content) -> Option<String> {
    let known: HashMap<&String, &Mark> = now
        .folders
        .iter()
        .map(|(name, mark)| (name, mark))
        .collect();
    scene
        .content
        .folders
        .iter()
        .filter(|(folder, _)| scene.reads.may_be_below(folder))
        .filter(|(folder, before)| known.get(folder) != Some(&before))
        .find(|(folder, before)| {
            let folder = scene.dir.join(folder);
            let is_explained = |before| rasp_write::is_explained(&folder, scene.since, before);
            !before.modified().is_some_and(is_explained)
        })
        .map(|(folder, _)| {
            if folder.is_empty() {
                ".".to_owned()
            } else {
                folder.clone()
            }
        })
}

#[derive(Debug)]
pub(crate) struct Vigil {
    witness: Witness,
    scene: Scene,
}

impl Vigil {
    pub(crate) fn over(top: &Path, loaded: &super::Loaded) -> anyhow::Result<Self> {
        let content = Arc::new(Content::unread(top)?);
        let reads = Reads::new(&["**".to_owned()], &[], false)?;
        let mut witness = Witness::default();
        let scene = witness.begin(top, content, reads, loaded.configs.clone());
        Ok(Self { witness, scene })
    }

    pub(crate) fn doubt(&mut self) -> anyhow::Result<Option<String>> {
        let now = Content::unread(&self.scene.dir)?;
        let passing = crate::cache::passing::every();
        Ok(self.witness.doubt(&self.scene, &now, &passing))
    }
}

#[cfg(target_os = "linux")]
mod listen {
    use std::collections::HashMap;
    use std::path::Path;

    use nix::sys::inotify::{AddWatchFlags, InitFlags, Inotify, WatchDescriptor};

    use super::{Event, What};

    #[derive(Debug)]
    pub(super) struct Listener {
        inotify: Inotify,
        ids: HashMap<WatchDescriptor, usize>,
    }

    fn what(mask: AddWatchFlags, cookie: u32) -> Option<What> {
        let all = [
            (AddWatchFlags::IN_CREATE, What::Created),
            (AddWatchFlags::IN_CLOSE_WRITE, What::Written),
            (AddWatchFlags::IN_ATTRIB, What::Altered),
            (AddWatchFlags::IN_MOVED_TO, What::CameFrom(cookie)),
            (AddWatchFlags::IN_MOVED_FROM, What::WentTo(cookie)),
            (AddWatchFlags::IN_DELETE, What::Deleted),
        ];
        all.into_iter()
            .find(|(flag, _)| mask.contains(*flag))
            .map(|(_, what)| what)
    }

    impl Listener {
        pub(super) fn new() -> Option<Self> {
            let flags = InitFlags::IN_NONBLOCK | InitFlags::IN_CLOEXEC;
            Some(Self {
                inotify: Inotify::init(flags).ok()?,
                ids: HashMap::new(),
            })
        }

        pub(super) fn add(&mut self, folder: &Path) -> Option<usize> {
            let wanted = AddWatchFlags::IN_CREATE
                | AddWatchFlags::IN_DELETE
                | AddWatchFlags::IN_MOVE
                | AddWatchFlags::IN_MODIFY
                | AddWatchFlags::IN_CLOSE_WRITE
                | AddWatchFlags::IN_ATTRIB
                | AddWatchFlags::IN_ONLYDIR;
            let watch = self.inotify.add_watch(folder, wanted).ok()?;
            let next = self.ids.len();
            Some(*self.ids.entry(watch).or_insert(next))
        }

        pub(super) fn take(&self, into: &mut Vec<Event>) -> bool {
            loop {
                let events = match self.inotify.read_events() {
                    Ok(events) => events,
                    Err(nix::errno::Errno::EAGAIN) => return true,
                    Err(_) => return false,
                };
                for event in events {
                    if event.mask.contains(AddWatchFlags::IN_Q_OVERFLOW) {
                        return false;
                    }
                    if let Some(name) = event.name
                        && let Some(what) = what(event.mask, event.cookie)
                        && let Some(folder) = self.ids.get(&event.wd)
                    {
                        into.push(Event {
                            folder: *folder,
                            name: name.to_string_lossy().into_owned(),
                            what,
                            is_folder: event.mask.contains(AddWatchFlags::IN_ISDIR),
                        });
                    }
                }
            }
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod listen {
    use std::convert::Infallible;
    use std::path::Path;

    use super::Event;

    #[derive(Debug)]
    pub(super) struct Listener(Infallible);

    impl Listener {
        pub(super) const fn new() -> Option<Self> {
            None
        }

        pub(super) const fn add(&self, _: &Path) -> Option<usize> {
            match self.0 {}
        }

        pub(super) const fn take(&self, _: &mut Vec<Event>) -> bool {
            match self.0 {}
        }
    }
}
