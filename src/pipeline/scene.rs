use std::borrow::{Borrow, Cow};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use super::cache::{Content, Reads};
use crate::cache::ear::{Act, Ear, Kind, Manner, Root, Told, is_as_before, was_put_back};
use crate::cache::{Mark, mark, marks};

const MOST_FOLDERS: usize = 20_000;

pub(crate) type Look = (Mark, Option<Mark>);

pub(crate) fn look(path: &Path) -> Look {
    marks(path)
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

const NOWHERE: u32 = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    not(target_os = "linux"),
    expect(dead_code, reason = "only Linux tells when a file is closed")
)]
enum What {
    Created,
    Written,
    Altered,
    CameFrom(u32),
    WentTo(u32),
    Moved,
    Deleted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Event {
    folder: usize,
    name: String,
    what: What,
    kind: Kind,
}

impl From<Told> for Event {
    fn from(told: Told) -> Self {
        Self {
            folder: told.folder,
            name: told.name,
            what: match told.act {
                Act::Came => What::Created,
                Act::Went => What::Deleted,
                Act::MovedAway => What::WentTo(NOWHERE),
                Act::MovedHere => What::CameFrom(NOWHERE),
                Act::Moved => What::Moved,
                Act::Text => What::Altered,
            },
            kind: told.kind,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Gone,
    Here,
    Neither,
}

fn side(events: &[Event], is_there: impl Fn(&Event) -> bool) -> Side {
    let found = events.iter().find_map(|event| {
        let is_left = match event.what {
            What::WentTo(NOWHERE) => false,
            What::CameFrom(NOWHERE) => true,
            What::Moved => is_there(event),
            _ => return None,
        };
        Some(if is_left { Side::Here } else { Side::Gone })
    });
    found.unwrap_or(Side::Neither)
}

fn paired(mut events: Vec<Event>, is_there: impl Fn(&Event) -> bool) -> Vec<Event> {
    let is_of_one_move = |one: &Event, other: &Event| {
        (one.folder, &one.name) == (other.folder, &other.name) && one.what != What::WentTo(NOWHERE)
    };
    let mut told: Vec<&mut [Event]> = events.chunk_by_mut(is_of_one_move).collect();
    let sides: Vec<Side> = told.iter().map(|events| side(events, &is_there)).collect();
    let side_at = |at: Option<usize>| at.and_then(|at| sides.get(at)).copied();
    for at in 0..sides.len() {
        let is_alone = side_at(Some(at)) == Some(Side::Gone)
            && side_at(at.checked_add(1)) == Some(Side::Here)
            && side_at(at.checked_sub(1)) != Some(Side::Gone)
            && side_at(at.checked_add(2)) != Some(Side::Here);
        let Some((cookie, [from, to])) = u32::try_from(at + 1)
            .ok()
            .filter(|_| is_alone)
            .zip(told.get_mut(at..at + 2))
        else {
            continue;
        };
        for (events, now) in [(from, What::WentTo(cookie)), (to, What::CameFrom(cookie))] {
            let moves = events.iter_mut().filter(|event| {
                let raw = [What::Moved, What::WentTo(NOWHERE), What::CameFrom(NOWHERE)];
                raw.contains(&event.what)
            });
            moves.for_each(|event| event.what = now);
        }
    }
    events
}

#[derive(Debug, Default)]
struct Story {
    all: Vec<What>,
    is_file: bool,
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
            .any(|what| matches!(what, What::WentTo(_) | What::Moved | What::Deleted))
    }

    fn has_moved(&self) -> bool {
        self.all
            .iter()
            .any(|what| matches!(what, What::WentTo(_) | What::Moved | What::CameFrom(_)))
    }

    fn is_ours(&self, path: &Path, passing: &[PathBuf], manner: Manner) -> bool {
        if passing.is_empty() {
            return false;
        }
        let path = crate::cache::passing::real(path);
        let taken = passing.iter().filter(|taken| **taken == path).count();
        let count = |wanted: What| self.all.iter().filter(|what| **what == wanted).count();
        let names = || self.all.iter().filter(|what| !what.is_a_change_of_text());
        let ours = [What::Created, What::Deleted].map(count);
        self.all.first() == Some(&What::Created)
            && names().next_back() == Some(&What::Deleted)
            && if manner == Manner::Merged {
                taken > 0 && names().count() == ours.iter().sum::<usize>()
            } else {
                ours == [taken; 2] && names().count() == 2 * taken
            }
    }

    fn became(&self) -> Option<u32> {
        let mut names = self.all.iter().filter(|what| !what.is_a_change_of_text());
        match (self.all.first(), names.next_back()) {
            (Some(What::Created), Some(What::WentTo(cookie))) if *cookie != NOWHERE => {
                Some(*cookie)
            }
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
    reads: Arc<Reads>,
    others: Vec<(PathBuf, Look)>,
    since: SystemTime,
    placed: Arc<Placed>,
    place: usize,
}

#[derive(Debug)]
enum Listener {
    Inotify(listen::Listener),
    Ear(Box<Ear>),
}

impl Listener {
    fn new() -> Option<Self> {
        if cfg!(target_os = "linux") {
            listen::Listener::new().map(Self::Inotify)
        } else {
            Ear::new().map(|ear| Self::Ear(Box::new(ear)))
        }
    }

    const fn manner(&self) -> Manner {
        match self {
            Self::Inotify(_) => Manner::Exact,
            Self::Ear(ear) => ear.manner(),
        }
    }

    fn take(&mut self, into: &mut Vec<Event>, waits: bool) -> bool {
        let told = match self {
            Self::Inotify(inotify) => return inotify.take(into),
            Self::Ear(ear) if waits => ear.take(),
            Self::Ear(ear) => ear.take_what_came(),
        };
        into.extend(told.iter().flatten().cloned().map(Event::from));
        told.is_some()
    }
}

fn below(top: &Path, folder: &str) -> PathBuf {
    let mut path = top.to_path_buf();
    path.extend(folder.split('/').filter(|part| !part.is_empty()));
    path
}

#[derive(Debug, Default)]
pub(super) struct Placed {
    folders: HashMap<usize, Vec<String>>,
    unheard: Vec<String>,
}

fn place(
    ear: &mut Ear,
    dir: &Path,
    above: Option<&Path>,
    apart: &[String],
    wanted: &[&String],
) -> Option<Placed> {
    let top = std::fs::canonicalize(dir).ok()?;
    let whole = above
        .and_then(|above| std::fs::canonicalize(above).ok())
        .filter(|above| top.starts_with(above))
        .unwrap_or_else(|| top.clone());
    let mut placed = Placed::default();
    let mut roots = vec![whole.clone()];
    for folder in wanted {
        let real = if is_apart(folder, apart) {
            std::fs::canonicalize(dir.join(folder)).ok()
        } else {
            Some(below(&top, folder))
        };
        let Some((id, real)) = real.and_then(|real| Some((ear.folder(&real)?, real))) else {
            placed.unheard.push((*folder).clone());
            continue;
        };
        let names = placed.folders.entry(id).or_default();
        names.push((*folder).clone());
        if !real.starts_with(&whole) {
            roots.push(real);
        }
    }
    let deep = |path| Root {
        path,
        is_deep: true,
    };
    ear.listen(roots.into_iter().map(deep).collect())
        .then_some(placed)
}

#[derive(Debug, Default)]
pub(super) struct Witness {
    listener: Option<Listener>,
    has_tried: bool,
    is_lost: bool,
    events: Vec<Event>,
}

impl Witness {
    pub(super) fn begin(
        &mut self,
        dir: &Path,
        top: Option<&Path>,
        content: Arc<Content>,
        reads: impl Into<Arc<Reads>>,
        others: Vec<(PathBuf, Look)>,
    ) -> Scene {
        self.hear();
        self.begin_with_the_last(dir, top, content, reads.into(), others)
    }

    fn hear(&mut self) {
        if !self.has_tried {
            self.has_tried = true;
            self.listener = Listener::new();
            if self.manner() != Some(Manner::Exact) {
                rasp_write::note_own_changes();
            }
        } else if self.manner() == Some(Manner::Late) {
            self.gather(true);
        }
        self.gather(false);
    }

    pub(super) fn begin_with_the_last(
        &mut self,
        dir: &Path,
        top: Option<&Path>,
        content: Arc<Content>,
        reads: Arc<Reads>,
        others: Vec<(PathBuf, Look)>,
    ) -> Scene {
        let placed = self.placed(dir, top, &content, &reads);
        self.scene(dir, content, reads, others, Arc::new(placed))
    }

    pub(super) fn begin_upstream(
        &mut self,
        dir: &Path,
        top: Option<&Path>,
        content: Arc<Content>,
        reads: Arc<Reads>,
    ) -> Scene {
        let placed = if self.manner() == Some(Manner::Exact) {
            let place = || Arc::new(self.placed(dir, top, &content, &reads));
            Arc::clone(content.placed.get_or_init(place))
        } else {
            Arc::new(self.placed(dir, top, &content, &reads))
        };
        self.scene(dir, content, reads, Vec::new(), placed)
    }

    fn placed(
        &mut self,
        dir: &Path,
        top: Option<&Path>,
        content: &Content,
        reads: &Reads,
    ) -> Placed {
        let wanted: Vec<&String> = content
            .folders
            .iter()
            .map(|(folder, _)| folder)
            .filter(|folder| reads.may_be_below(folder))
            .collect();
        let mut placed = Placed::default();
        if wanted.len() > MOST_FOLDERS {
            self.is_lost = true;
        }
        match &mut self.listener {
            Some(Listener::Inotify(inotify)) if !self.is_lost => {
                for folder in wanted {
                    match inotify.add(&dir.join(folder)) {
                        Some(id) => placed.folders.entry(id).or_default().push(folder.clone()),
                        None => self.is_lost |= dir.join(folder).is_dir(),
                    }
                }
            }
            Some(Listener::Ear(ear)) if !self.is_lost => {
                match place(ear, dir, top, &content.apart, &wanted) {
                    Some(found) => placed = found,
                    None => self.is_lost = true,
                }
            }
            _ => {}
        }
        placed
    }

    fn scene(
        &self,
        dir: &Path,
        content: Arc<Content>,
        reads: Arc<Reads>,
        others: Vec<(PathBuf, Look)>,
        placed: Arc<Placed>,
    ) -> Scene {
        Scene {
            dir: dir.to_path_buf(),
            content,
            reads,
            others,
            since: SystemTime::now(),
            placed,
            place: self.events.len(),
        }
    }

    fn manner(&self) -> Option<Manner> {
        self.listener.as_ref().map(Listener::manner)
    }

    fn gather(&mut self, waits: bool) {
        if let Some(listener) = &mut self.listener
            && !self.is_lost
        {
            self.is_lost = !listener.take(&mut self.events, waits);
        }
    }

    pub(super) fn rest(&mut self) {
        self.gather(false);
        self.events.clear();
        if let Some(Listener::Ear(ear)) = &self.listener {
            self.is_lost = !ear.begin_again();
        }
    }

    pub(super) fn doubt(
        &mut self,
        scene: &Scene,
        now: &Content,
        passing: &[PathBuf],
    ) -> Option<String> {
        self.first_doubt(std::iter::once((scene, now)), passing)
    }

    pub(super) fn first_doubt<'a, C: Borrow<Content>>(
        &mut self,
        mut scenes: impl Iterator<Item = (&'a Scene, C)>,
        passing: &[PathBuf],
    ) -> Option<String> {
        let is_exact = self.manner() == Some(Manner::Exact);
        if is_exact {
            self.gather(false);
        }
        let mut has_heard_all = is_exact;
        scenes.find_map(|(scene, now)| {
            self.one_doubt(scene, now.borrow(), passing, &mut has_heard_all)
        })
    }

    fn one_doubt(
        &mut self,
        scene: &Scene,
        now: &Content,
        passing: &[PathBuf],
        has_heard_all: &mut bool,
    ) -> Option<String> {
        let manner = self.manner();
        let is_exact = manner == Some(Manner::Exact);
        if let Some(path) = changed(&scene.others) {
            let path = path.strip_prefix(&scene.dir).unwrap_or(path);
            return Some(path.display().to_string());
        }
        let stories = (is_exact && !self.is_lost).then(|| self.stories(scene));
        if let Some(name) = rewritten(scene, now, stories.as_ref()) {
            return Some(name);
        }
        if let Some(stories) = stories {
            return came_and_went(scene, &stories, passing, Manner::Exact);
        }
        if manner == Some(Manner::Merged) && kept_every_name(scene) {
            return None;
        }
        if !*has_heard_all {
            self.gather(true);
            *has_heard_all = true;
        }
        match manner {
            Some(manner @ (Manner::Late | Manner::Merged)) if !self.is_lost => {
                let stories = self.stories(scene);
                came_and_went(scene, &stories, passing, manner)
                    .or_else(|| untold(scene, now, &stories, manner))
            }
            _ => unexplained(scene, now, |_| true).or_else(|| left_empty(scene, now, |_| true)),
        }
    }

    fn stories(&self, scene: &Scene) -> BTreeMap<String, Story> {
        let mut stories: BTreeMap<String, Story> = BTreeMap::new();
        let events = self.events.get(scene.place..).unwrap_or_default();
        let is_there = |event: &Event| {
            let folder = scene
                .placed
                .folders
                .get(&event.folder)
                .and_then(|all| all.first());
            folder.is_some_and(|folder| {
                let path = scene.dir.join(joined(folder, &event.name));
                path.symlink_metadata().is_ok()
            })
        };
        let events = if self.manner() == Some(Manner::Exact) {
            Cow::Borrowed(events)
        } else {
            Cow::Owned(paired(events.to_vec(), is_there))
        };
        for event in events.iter() {
            for folder in scene
                .placed
                .folders
                .get(&event.folder)
                .into_iter()
                .flatten()
            {
                let story = stories.entry(joined(folder, &event.name)).or_default();
                story.all.push(event.what);
                story.is_file |= event.kind == Kind::File;
                story.is_folder |= event.kind == Kind::Folder;
            }
        }
        stories
    }
}

fn rewritten(
    scene: &Scene,
    now: &Content,
    stories: Option<&BTreeMap<String, Story>>,
) -> Option<String> {
    if std::ptr::eq(Arc::as_ptr(&scene.content), now) {
        return None;
    }
    let known: HashMap<&String, &Look> = now.files.iter().zip(&now.looks).collect();
    scene
        .content
        .files
        .iter()
        .zip(&scene.content.looks)
        .filter(|(name, before)| known.get(name) != Some(before))
        .find(|(name, _)| {
            let story = stories.and_then(|all| all.get(*name));
            !story.is_some_and(Story::is_one_write)
        })
        .map(|(name, _)| name.clone())
}

fn kept_every_name(scene: &Scene) -> bool {
    scene
        .content
        .folders
        .iter()
        .filter(|(folder, _)| scene.reads.may_be_below(folder))
        .all(|(folder, before)| is_as_before(&scene.dir.join(folder), *before, scene.since))
}

fn untold(
    scene: &Scene,
    now: &Content,
    stories: &BTreeMap<String, Story>,
    manner: Manner,
) -> Option<String> {
    let told: HashSet<&str> = stories
        .iter()
        .filter(|(_, story)| match manner {
            Manner::Merged => story.was_gone(),
            Manner::Exact | Manner::Late => story.was_named(),
        })
        .map(|(name, _)| parent(name))
        .collect();
    let is_unheard = |folder: &str| scene.placed.unheard.iter().any(|unheard| unheard == folder);
    unexplained(scene, now, |folder| {
        is_unheard(folder) || !told.contains(folder)
    })
    .or_else(|| left_empty(scene, now, |folder| is_unheard(parent(folder))))
}

fn parent(name: &str) -> &str {
    name.rsplit_once('/').map_or("", |(folder, _)| folder)
}

fn may_be_read(scene: &Scene, name: &str, manner: Manner) -> bool {
    scene.reads.file(name)
        || manner != Manner::Exact
            && (scene.reads.file(&name.to_lowercase())
                || scene.reads.file(&name.to_uppercase())
                || manner == Manner::Merged && !name.is_ascii())
}

struct Before<'a> {
    files: HashSet<&'a str>,
    folders: HashMap<&'a str, Mark>,
}

impl Before<'_> {
    fn was_replaced(&self, scene: &Scene, name: &str, story: &Story, manner: Manner) -> bool {
        let Some(before) = self.folders.get(name).filter(|_| story.was_gone()) else {
            return false;
        };
        manner != Manner::Merged
            || was_put_back(
                &scene.dir.join(name),
                *before,
                scene.since,
                story.has_moved(),
            )
    }

    fn holds_the_folder_of(&self, scene: &Scene, name: &str) -> bool {
        let folder = parent(name);
        self.folders
            .get(folder)
            .is_some_and(|before| is_as_before(&scene.dir.join(folder), *before, scene.since))
    }

    fn is_suspect(&self, scene: &Scene, name: &str, story: &Story, manner: Manner) -> bool {
        let path = scene.dir.join(name);
        let is_missing = || path.symlink_metadata().is_err();
        let was_a_file = || {
            may_be_read(scene, name, manner) && is_missing()
                || story.was_gone() && self.files.contains(name)
        };
        let is_empty = || rasp_write::list(&path).map_or(true, |entries| entries.is_empty());
        let was_a_folder = || {
            let is_a_file_now = || {
                manner != Manner::Exact
                    && !story.is_folder
                    && path.symlink_metadata().is_ok_and(|meta| !meta.is_dir())
            };
            let left_nothing =
                || !self.folders.contains_key(name) && !is_a_file_now() && is_empty();
            scene.reads.may_be_below(name)
                && (self.was_replaced(scene, name, story, manner) || left_nothing())
        };
        if manner == Manner::Exact {
            return if story.is_folder {
                was_a_folder()
            } else {
                was_a_file()
            };
        }
        if manner == Manner::Merged && self.holds_the_folder_of(scene, name) {
            return false;
        }
        let may_be_a_folder = story.is_folder || !story.is_file || self.folders.contains_key(name);
        (story.is_file || !story.is_folder) && was_a_file() || may_be_a_folder && was_a_folder()
    }
}

fn came_and_went(
    scene: &Scene,
    stories: &BTreeMap<String, Story>,
    passing: &[PathBuf],
    manner: Manner,
) -> Option<String> {
    if stories.is_empty() {
        return None;
    }
    let marks = scene.content.folders.iter();
    let has_no_time_of_a_move = manner == Manner::Late;
    let files = scene.content.files.iter().map(String::as_str);
    let before = Before {
        files: files.filter(|_| has_no_time_of_a_move).collect(),
        folders: marks.map(|(at, mark)| (at.as_str(), *mark)).collect(),
    };
    let replaced: HashMap<u32, &String> = stories
        .iter()
        .flat_map(|(name, story)| {
            let cookies = story.all.iter().filter_map(|what| match what {
                What::CameFrom(cookie) if *cookie != NOWHERE => Some(*cookie),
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
    let is_ours = |name: &str, story: &Story| {
        story.is_ours(&scene.dir.join(name), passing, manner)
            && (manner != Manner::Merged || is_explained(scene, parent(name)))
    };
    let suspects: Vec<(&String, bool)> = stories
        .iter()
        .filter(|(name, story)| {
            story.was_named() && !is_scratch(last(name)) && !is_draft(name, story)
        })
        .filter(|(name, story)| !is_ours(name, story))
        .filter(|(name, story)| before.is_suspect(scene, name, story, manner))
        .map(|(name, story)| {
            let is_folder = story.is_folder || before.folders.contains_key(name.as_str());
            (name, is_folder)
        })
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

fn left_empty(scene: &Scene, now: &Content, counts: impl Fn(&str) -> bool) -> Option<String> {
    let before: HashSet<&String> = scene.content.folders.iter().map(|(at, _)| at).collect();
    now.folders
        .iter()
        .map(|(folder, _)| folder)
        .filter(|folder| counts(folder))
        .filter(|folder| !before.contains(folder) && scene.reads.may_be_below(folder))
        .find(|folder| {
            rasp_write::list(&scene.dir.join(folder)).map_or(true, |entries| entries.is_empty())
        })
        .cloned()
}

fn is_explained(scene: &Scene, folder: &str) -> bool {
    let mut known = scene.content.folders.iter();
    let before = known.find(|(known, _)| known == folder);
    before.is_some_and(|(_, before)| {
        let path = scene.dir.join(folder);
        let since = |before| rasp_write::is_explained(&path, scene.since, before);
        mark(&path) == *before || before.modified().is_some_and(since)
    })
}

fn unexplained(scene: &Scene, now: &Content, counts: impl Fn(&str) -> bool) -> Option<String> {
    let known: HashMap<&String, &Mark> = now
        .folders
        .iter()
        .map(|(name, mark)| (name, mark))
        .collect();
    scene
        .content
        .folders
        .iter()
        .filter(|(folder, _)| scene.reads.may_be_below(folder) && counts(folder))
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
        let scene = witness.begin(top, None, content, reads, loaded.configs.clone());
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

    use super::{Event, Kind, What};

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

    const fn kind(mask: AddWatchFlags) -> Kind {
        if mask.contains(AddWatchFlags::IN_ISDIR) {
            Kind::Folder
        } else {
            Kind::File
        }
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
                            kind: kind(event.mask),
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

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::sync::Arc;
    use std::time::{Duration, SystemTime};

    use notify::EventKind;

    use super::{Listener, Witness, looks};
    use crate::cache::ear::Manner;
    use crate::cache::ear::Manner::{Late, Merged};
    use crate::cache::ear::recorded::{
        CAME, CAME_AS_FOLDER, FROM, MOVED, OVERFLOW, Script, TEXT, TO, WENT, WENT_AS_FOLDER, ear,
    };
    use crate::pipeline::cache::{Reads, hash_inputs};

    const TELLS_THE_TIME_OF_A_MOVE: bool = cfg!(unix);

    type Says<'a> = &'a [(EventKind, &'a str)];

    fn write(top: &Path, name: &str) {
        fs::create_dir_all(top.join(name).parent().unwrap()).unwrap();
        fs::write(top.join(name), "a").unwrap();
    }

    fn come_and_go(top: &Path, name: &str) {
        write(top, name);
        fs::remove_file(top.join(name)).unwrap();
    }

    #[cfg(windows)]
    fn open_folder(folder: &Path) -> fs::File {
        use std::os::windows::fs::OpenOptionsExt;

        const WRITE_ATTRIBUTES: u32 = 0x0100;
        const FOLDERS_TOO: u32 = 0x0200_0000;
        fs::OpenOptions::new()
            .access_mode(WRITE_ATTRIBUTES)
            .custom_flags(FOLDERS_TOO)
            .open(folder)
            .unwrap()
    }

    #[cfg(not(windows))]
    fn open_folder(folder: &Path) -> fs::File {
        fs::File::open(folder).unwrap()
    }

    fn give_a_late_time(folder: &Path) {
        let late = SystemTime::now() + Duration::from_millis(123);
        open_folder(folder).set_modified(late).unwrap();
    }

    fn project() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for name in ["src/a.txt", "src/deep/b.txt", "docs/c.md"] {
            write(dir.path(), name);
        }
        std::thread::sleep(Duration::from_millis(40));
        dir
    }

    fn doubt_of(
        listener: Option<Listener>,
        during: impl FnOnce(&Path),
        passing: &[&str],
    ) -> Option<String> {
        rasp_write::note_own_changes();
        let dir = project();
        let top = dir.path();
        let inputs = ["src/**".to_owned()];
        let mut witness = Witness {
            listener,
            has_tried: true,
            ..Witness::default()
        };
        let reads = Reads::new(&inputs, &[], false).unwrap();
        let content = Arc::new(hash_inputs(top, &inputs, &[], false).unwrap());
        let scene = witness.begin(top, None, content, reads, looks([top.join("rasp.toml")]));
        std::thread::sleep(Duration::from_millis(20));
        during(top);
        let now = hash_inputs(top, &inputs, &[], false).unwrap();
        let real = top.canonicalize().unwrap();
        let passing: Vec<_> = passing.iter().map(|name| real.join(name)).collect();
        witness.doubt(&scene, &now, &passing)
    }

    fn doubt(manner: Manner, during: impl Fn(&Path), says: Says<'_>) -> Option<String> {
        let (ear, script) = ear(manner);
        let during = |top: &Path| {
            during(top);
            tell(&script, top, says);
        };
        doubt_of(Some(Listener::Ear(Box::new(ear))), during, &[])
    }

    fn tell(script: &Script, top: &Path, says: Says<'_>) {
        script.say(top, says);
    }

    fn doubt_by_times(during: impl Fn(&Path)) -> Option<String> {
        doubt_of(None, during, &[])
    }

    #[test]
    fn a_late_clock_is_no_change_when_the_names_are_told() {
        let new_folder = |top: &Path| {
            write(top, "gen/out.txt");
            give_a_late_time(top);
        };
        assert_eq!(doubt_by_times(new_folder).as_deref(), Some("."));
        let told: Says<'_> = &[
            (CAME_AS_FOLDER, "gen"),
            (CAME, "gen/out.txt"),
            (TEXT, "gen"),
        ];
        assert_eq!(doubt(Late, new_folder, told), None);
        assert_eq!(doubt(Merged, new_folder, told).as_deref(), Some("."));
        for manner in [Late, Merged] {
            assert_eq!(doubt(manner, new_folder, &[]).as_deref(), Some("."));
            let only_text = doubt(manner, new_folder, &[(TEXT, "gen")]);
            assert_eq!(only_text.as_deref(), Some("."));
        }
    }

    #[test]
    fn a_file_that_came_and_went_behind_a_new_one_is_noticed() {
        let during = |top: &Path| {
            come_and_go(top, "src/x.txt");
            std::thread::sleep(Duration::from_millis(40));
            write(top, "src/y.txt");
        };
        assert_eq!(doubt_by_times(during), None);
        let orders: [Says<'_>; 5] = [
            &[
                (CAME, "src/x.txt"),
                (WENT, "src/x.txt"),
                (CAME, "src/y.txt"),
            ],
            &[
                (CAME, "src/y.txt"),
                (CAME, "src/x.txt"),
                (WENT, "src/x.txt"),
            ],
            &[
                (WENT, "src/x.txt"),
                (CAME, "src/x.txt"),
                (CAME, "src/y.txt"),
            ],
            &[
                (CAME, "src/x.txt"),
                (CAME, "src/x.txt"),
                (WENT, "src/x.txt"),
                (WENT, "src/x.txt"),
            ],
            &[
                (CAME, "src/x.txt"),
                (MOVED, "src/x.txt"),
                (TEXT, "src/x.txt"),
                (WENT, "src/x.txt"),
            ],
        ];
        for told in orders {
            for manner in [Late, Merged] {
                let found = doubt(manner, during, told);
                assert_eq!(found.as_deref(), Some("src/x.txt"), "{manner:?} {told:?}");
            }
        }
        let other_case: Says<'_> = &[(CAME, "src/X.TXT"), (WENT, "src/X.TXT")];
        assert_eq!(
            doubt(Late, during, other_case).as_deref(),
            Some("src/X.TXT")
        );
    }

    #[test]
    fn a_name_that_the_task_does_not_read_is_no_change() {
        let during = |top: &Path| come_and_go(top, "docs/x.md");
        let other = |top: &Path| come_and_go(top, "log");
        let told: Says<'_> = &[(CAME, "log"), (WENT, "log")];
        for manner in [Late, Merged] {
            assert_eq!(doubt(manner, during, &[]), None);
            assert_eq!(doubt(manner, other, told), None);
            assert_eq!(doubt(manner, other, &[]).as_deref(), Some("."));
        }
    }

    #[test]
    fn a_rename_that_is_told_as_two_events_is_one() {
        let during = |top: &Path| {
            write(top, "src/n.txt.new");
            fs::rename(top.join("src/n.txt.new"), top.join("src/n.txt")).unwrap();
        };
        let [new, name] = ["src/n.txt.new", "src/n.txt"];
        let late: Says<'_> = &[
            (CAME, new),
            (TEXT, new),
            (FROM, new),
            (TO, name),
            (TEXT, name),
        ];
        assert_eq!(doubt(Late, during, late), None);
        let merged: Says<'_> = &[(CAME, new), (MOVED, new), (TEXT, new), (MOVED, name)];
        assert_eq!(doubt(Merged, during, merged), None);
        let doubled: Says<'_> = &[(CAME, new), (CAME, new), (MOVED, new), (MOVED, name)];
        assert_eq!(doubt(Merged, during, doubled), None);
        let mixed: Says<'_> = &[
            (CAME, new),
            (FROM, new),
            (FROM, "src/o"),
            (TO, name),
            (TO, "src/p"),
        ];
        assert_eq!(doubt(Late, during, mixed).as_deref(), Some(new));
        let turned: Says<'_> = &[(CAME, new), (TO, name), (FROM, new)];
        assert_eq!(doubt(Late, during, turned).as_deref(), Some(new));
        let alone: Says<'_> = &[(CAME, new), (MOVED, new)];
        assert_eq!(doubt(Merged, during, alone).as_deref(), Some(new));
    }

    #[test]
    fn a_folder_that_was_another_one_is_noticed() {
        let again = |top: &Path| {
            fs::rename(top.join("src/deep"), top.join("old")).unwrap();
            fs::create_dir_all(top.join("src/deep")).unwrap();
            fs::rename(top.join("old/b.txt"), top.join("src/deep/b.txt")).unwrap();
        };
        let told: Says<'_> = &[(WENT_AS_FOLDER, "src/deep"), (CAME_AS_FOLDER, "src/deep")];
        for manner in [Late, Merged] {
            assert!(doubt(manner, again, told).is_some());
        }
        let away_and_back = |top: &Path| {
            fs::rename(top.join("src/deep"), top.join("old")).unwrap();
            fs::rename(top.join("old"), top.join("src/deep")).unwrap();
        };
        let told: Says<'_> = &[(MOVED, "src/deep"), (MOVED, "old"), (MOVED, "src/deep")];
        if TELLS_THE_TIME_OF_A_MOVE {
            assert_eq!(
                doubt(Merged, away_and_back, told).as_deref(),
                Some("src/deep")
            );
        }
        let told: Says<'_> = &[
            (FROM, "src/deep"),
            (TO, "old"),
            (FROM, "old"),
            (TO, "src/deep"),
        ];
        assert_eq!(
            doubt(Late, away_and_back, told).as_deref(),
            Some("src/deep")
        );
    }

    #[test]
    fn a_file_that_was_away_for_a_moment_is_noticed() {
        let during = |top: &Path| {
            fs::rename(top.join("src/a.txt"), top.join("src/o")).unwrap();
            fs::rename(top.join("src/o"), top.join("src/a.txt")).unwrap();
        };
        let [name, other] = ["src/a.txt", "src/o"];
        let late: Says<'_> = &[(FROM, name), (TO, other), (FROM, other), (TO, name)];
        assert_eq!(doubt(Late, during, late).as_deref(), Some(name));
        assert_eq!(doubt(Late, |_| {}, late).as_deref(), Some(name));
        let merged: Says<'_> = &[(MOVED, name), (MOVED, other)];
        if TELLS_THE_TIME_OF_A_MOVE {
            assert_eq!(doubt(Merged, during, merged).as_deref(), Some(name));
        }
    }

    #[test]
    fn what_merged_events_say_of_the_time_before_is_no_change() {
        let stale: Says<'_> = &[
            (WENT_AS_FOLDER, "src/deep"),
            (CAME_AS_FOLDER, "src/deep"),
            (CAME, "docs/x"),
            (WENT, "docs/x"),
            (CAME, "src/deep/old.txt"),
            (WENT, "src/deep/old.txt"),
        ];
        assert_eq!(doubt(Merged, |_| {}, stale), None);
        let writes = |top: &Path| write(top, "src/new.txt");
        assert_eq!(doubt(Merged, writes, stale), None);
        assert!(doubt(Late, |_| {}, stale).is_some());
    }

    #[test]
    fn lost_events_leave_the_comparison_of_times() {
        let lost: Says<'_> = &[(CAME, "src/x.txt"), (OVERFLOW, "")];
        for manner in [Late, Merged] {
            assert_eq!(doubt(manner, |_| {}, lost), None);
            assert_eq!(doubt(manner, |top| write(top, "gen/out"), lost), None);
            let hidden = |top: &Path| come_and_go(top, "src/x.txt");
            assert_eq!(doubt(manner, hidden, lost).as_deref(), Some("src"));
            let late = |top: &Path| {
                write(top, "gen/out");
                give_a_late_time(top);
            };
            assert_eq!(doubt(manner, late, lost).as_deref(), Some("."));
        }
    }

    #[test]
    fn a_rewritten_file_is_in_doubt_whatever_is_told() {
        let during = |top: &Path| write(top, "src/a.txt");
        for manner in [Late, Merged] {
            let found = doubt(manner, during, &[(TEXT, "src/a.txt")]);
            assert_eq!(found.as_deref(), Some("src/a.txt"));
        }
    }

    #[test]
    fn only_our_own_passing_file_is_no_change() {
        let name = "src/lock";
        for (manner, others, wanted) in [
            (Late, 0, None),
            (Late, 1, Some(name)),
            (Merged, 0, None),
            (Merged, 1, Some(name)),
        ] {
            let (ear, script) = ear(manner);
            let during = |top: &Path| {
                write(top, name);
                let lock = top.join(name);
                let taken = rasp_write::take_away(&lock, || fs::remove_file(&lock).unwrap());
                rasp_write::note_taken(&lock, taken.unwrap());
                let mut told = vec![(CAME, name), (WENT, name)];
                for _ in 0..others {
                    std::thread::sleep(Duration::from_millis(40));
                    come_and_go(top, name);
                    if manner == Late {
                        told.extend([(CAME, name), (WENT, name)]);
                    }
                }
                script.say(top, &told);
            };
            let found = doubt_of(Some(Listener::Ear(Box::new(ear))), during, &[name]);
            assert_eq!(found.as_deref(), wanted, "{manner:?} {others}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_real_listener_misses_no_change_and_finds_none_that_was_not() {
        for manner in [Late, Merged] {
            for round in 0..10 {
                let ear = || crate::cache::ear::Ear::of(manner).unwrap();
                let listener = || Some(Listener::Ear(Box::new(ear())));
                let harmless = |top: &Path| {
                    write(top, "gen/out.txt");
                    come_and_go(top, "log");
                    write(top, "src/new.txt");
                };
                assert_eq!(doubt_of(listener(), harmless, &[]), None, "{round}");
                let hidden = |top: &Path| {
                    come_and_go(top, "src/x.txt");
                    write(top, "src/new.txt");
                };
                let found = doubt_of(listener(), hidden, &[]);
                assert_eq!(found.as_deref(), Some("src/x.txt"), "{round}");
            }
        }
    }

    #[test]
    fn a_new_scene_does_not_hear_of_the_one_before() {
        let dir = project();
        let top = dir.path();
        let (ear, script) = ear(Late);
        let mut witness = Witness {
            listener: Some(Listener::Ear(Box::new(ear))),
            has_tried: true,
            ..Witness::default()
        };
        let inputs = ["src/**".to_owned()];
        let told: Says<'_> = &[(CAME, "src/x.txt"), (WENT, "src/x.txt")];
        let content = || Arc::new(hash_inputs(top, &inputs, &[], false).unwrap());
        let reads = || Reads::new(&inputs, &[], false).unwrap();
        let first = witness.begin(top, None, content(), reads(), Vec::new());
        script.say(top, told);
        let second = witness.begin(top, None, content(), reads(), Vec::new());
        let now = content();
        assert_eq!(witness.doubt(&second, &now, &[]), None);
        assert!(witness.doubt(&first, &now, &[]).is_some());
    }
}
