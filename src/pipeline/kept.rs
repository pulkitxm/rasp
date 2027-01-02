use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use anyhow::Result;
use rayon::prelude::*;

use super::cache::{self, Content, LOCKS, Listed};
use super::scene::{Look, look, looks};
use super::{Hashed, Listing, Read};
use crate::cache::{Mark, mark};
use crate::workspaces::far::{Direct, Place};

const IGNORES: &str = ".gitignore";

const UNSEEN_STEP: Duration = Duration::from_millis(1);

#[derive(Debug, Clone, Copy)]
struct Clock {
    from: Instant,
    time: SystemTime,
    until: Instant,
}

impl Clock {
    fn now() -> Self {
        Self {
            from: Instant::now(),
            time: SystemTime::now(),
            until: Instant::now(),
        }
    }

    fn was_set_back_since(self, before: Self) -> bool {
        let passed = self.until.saturating_duration_since(before.from);
        self.time
            .duration_since(before.time)
            .map_or(true, |shown| shown + UNSEEN_STEP < passed)
    }
}

fn beside(wanted: &Hashed, content: &Content) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = content
        .folders
        .iter()
        .map(|(folder, _)| wanted.dir.join(folder).join(IGNORES))
        .collect();
    for above in wanted.dir.ancestors() {
        let git = above.join(".git");
        paths.push(above.join(IGNORES));
        if git.exists() {
            paths.push(git.join("info/exclude"));
            break;
        }
        paths.push(git);
    }
    let named = wanted.inputs.iter().filter(|input| !input.starts_with('!'));
    paths.extend(named.map(|input| wanted.dir.join(cache::plain(input))));
    for file in &content.files {
        let path = wanted.dir.join(file);
        let locks = LOCKS
            .iter()
            .filter(|(manifest, _)| path.file_name().is_some_and(|name| name == *manifest))
            .flat_map(|(_, locks)| *locks)
            .filter(|lock| lock.contains('/'));
        paths.extend(locks.map(|lock| path.with_file_name(lock)));
    }
    paths
}

fn read(wanted: &Hashed, keeps: bool) -> Result<Content> {
    cache::hash_folder(wanted, &Listed::of(&wanted.dir)?, keeps)
}

fn are_as_before(files: &[(PathBuf, Look)]) -> bool {
    let is_same = |(path, before): &(PathBuf, Look)| look(path) == *before;
    if rasp_write::has_workers() {
        files.par_iter().all(is_same)
    } else {
        files.iter().all(is_same)
    }
}

pub(super) type Seen = Arc<[(PathBuf, Look)]>;

fn seen_now(paths: Vec<PathBuf>) -> Seen {
    let seen = |path: PathBuf| {
        let look = look(&path);
        (path, look)
    };
    let all: Vec<(PathBuf, Look)> = if rasp_write::has_workers() {
        paths.into_par_iter().map(seen).collect()
    } else {
        paths.into_iter().map(seen).collect()
    };
    all.into()
}

#[derive(Debug)]
pub(super) struct Made {
    seen: Seen,
    round: usize,
}

impl Made {
    pub(super) fn new(paths: Vec<PathBuf>, round: usize) -> Self {
        Self {
            seen: seen_now(paths),
            round,
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.seen.is_empty()
    }

    pub(super) fn now(&mut self, round: usize) -> Seen {
        if self.round != round {
            self.round = round;
            if !are_as_before(&self.seen) {
                let paths = self.seen.iter().map(|(path, _)| path.clone());
                self.seen = seen_now(paths.collect());
            }
        }
        Arc::clone(&self.seen)
    }
}

#[derive(Debug)]
struct Kept {
    content: Arc<Content>,
    folders: Vec<(PathBuf, Mark)>,
    files: Vec<(PathBuf, Look)>,
}

impl Kept {
    fn new(wanted: &Hashed, content: &Arc<Content>, since: SystemTime) -> Option<Self> {
        if cfg!(not(unix)) || !content.apart.is_empty() {
            return None;
        }
        let since = since.checked_sub(UNSEEN_STEP)?;
        let at = |name: &String| wanted.dir.join(name);
        let is_older = |mark: &Mark| mark.is_from_before(since);
        let folders = content.folders.iter();
        let folders: Vec<_> = folders.map(|(name, mark)| (at(name), *mark)).collect();
        let files = content.files.iter().map(at);
        let mut files: Vec<_> = files.zip(content.looks.iter().copied()).collect();
        let is_known = |(mark, behind): &Look| is_older(mark) && behind.iter().all(is_older);
        if !folders.iter().all(|(_, mark)| is_older(mark))
            || !files.iter().all(|(_, look)| is_known(look))
        {
            return None;
        }
        let beside = looks(beside(wanted, content));
        let is_settled = |(path, look): &(PathBuf, Look)| is_known(look) || !path.exists();
        if !beside.iter().all(is_settled) {
            return None;
        }
        files.extend(beside);
        Some(Self {
            content: Arc::clone(content),
            folders,
            files,
        })
    }

    fn is_as_before(&self) -> bool {
        let is_same_folder = |(path, before): &(PathBuf, Mark)| mark(path) == *before;
        let are_same_folders = if rasp_write::has_workers() {
            self.folders.par_iter().all(is_same_folder)
        } else {
            self.folders.iter().all(is_same_folder)
        };
        are_same_folders && are_as_before(&self.files)
    }
}

#[derive(Debug)]
struct Package {
    wanted: Arc<Hashed>,
    checked: usize,
    content: Arc<Content>,
    kept: Option<Arc<Kept>>,
}

#[derive(Debug)]
struct Checked {
    place: usize,
    content: Arc<Content>,
    kept: Option<Arc<Kept>>,
}

#[derive(Debug)]
struct Looked {
    round: usize,
    content: Arc<Content>,
    files: Vec<(PathBuf, Look)>,
    is_settled: bool,
    direct: Arc<Direct>,
}

#[derive(Debug, Default)]
pub(super) struct Steps {
    pub(super) named: String,
    pub(super) files: Vec<usize>,
    pub(super) next: Vec<(usize, usize)>,
    pub(super) doubt: Option<String>,
}

#[derive(Debug, Default)]
struct Paths {
    numbers: HashMap<PathBuf, usize>,
    all: Vec<PathBuf>,
}

impl Paths {
    fn number(&mut self, path: &Path) -> usize {
        if let Some(known) = self.numbers.get(path) {
            return *known;
        }
        let number = self.all.len();
        self.all.push(path.to_path_buf());
        _ = self.numbers.insert(path.to_path_buf(), number);
        number
    }
}

#[derive(Debug, Default)]
struct Looks {
    seen: HashMap<PathBuf, Look>,
}

impl Looks {
    fn at(&mut self, path: &Path) -> Look {
        if let Some(known) = self.seen.get(path) {
            return *known;
        }
        let found = look(path);
        _ = self.seen.insert(path.to_path_buf(), found);
        found
    }

    fn are_as_before(&mut self, files: &[(PathBuf, Look)]) -> bool {
        let mut files = files.iter();
        files.all(|(path, before)| self.at(path) == *before)
    }
}

pub(super) type Asked = (usize, bool, usize);

#[derive(Debug)]
pub(super) struct Hashes {
    paths: Paths,
    looked: HashMap<(PathBuf, Option<PathBuf>), Looked>,
    looks: Looks,
    steps: HashMap<Asked, (usize, Arc<Steps>)>,
    fresh: HashMap<Arc<Hashed>, Arc<Content>>,
    listed: Option<Listed>,
    packages: Vec<Package>,
    places: HashMap<Arc<Hashed>, usize>,
    upstream: HashMap<usize, Arc<[usize]>>,
    round: usize,
    clock: Clock,
}

impl Default for Hashes {
    fn default() -> Self {
        Self {
            paths: Paths::default(),
            looked: HashMap::new(),
            looks: Looks::default(),
            steps: HashMap::new(),
            fresh: HashMap::new(),
            listed: None,
            packages: Vec::new(),
            places: HashMap::new(),
            upstream: HashMap::new(),
            round: 1,
            clock: Clock::now(),
        }
    }
}

impl Hashes {
    pub(super) fn is_empty(&self) -> bool {
        self.fresh.is_empty()
    }

    pub(super) const fn round(&self) -> usize {
        self.round
    }

    pub(super) fn clear(&mut self) {
        self.fresh.clear();
        self.listed = None;
        self.looks = Looks::default();
        self.round += 1;
    }

    pub(super) fn forget_the_list(&mut self) {
        self.listed = None;
    }

    fn read_listed(&mut self, wanted: &Hashed, keeps: bool) -> Result<Content> {
        let known = self.listed.take_if(|listed| listed.is_of(&wanted.dir));
        let listed = known.map_or_else(|| Listed::of(&wanted.dir), Ok)?;
        let content = cache::hash_folder(wanted, &listed, keeps);
        self.listed = Some(listed);
        content
    }

    pub(super) fn fresh(&self, wanted: &Hashed) -> Option<&Arc<Content>> {
        self.fresh.get(wanted)
    }

    pub(super) fn get(&self, wanted: &Hashed) -> Option<&Arc<Content>> {
        self.fresh(wanted).or_else(|| {
            let package = self.packages.get(*self.places.get(wanted)?)?;
            (package.checked == self.round).then_some(&package.content)
        })
    }

    fn read_before(&self, wanted: &Hashed) -> Option<Arc<Content>> {
        let other = Hashed {
            listing: match wanted.listing {
                Listing::Own => Listing::OwnOrIgnored,
                Listing::OwnOrIgnored => Listing::Own,
                Listing::WithoutManifests => return None,
            },
            ..wanted.clone()
        };
        let known = self.get(&other)?;
        let is_the_same = !known.manifests.is_empty() && !known.is_of_ignored;
        is_the_same.then(|| Arc::clone(known))
    }

    pub(super) fn insert(&mut self, wanted: Hashed, content: Arc<Content>) {
        drop(self.fresh.insert(Arc::new(wanted), content));
    }

    pub(super) fn of(&mut self, wanted: Hashed, keeps: bool) -> Result<Arc<Content>> {
        if let Some(known) = self.fresh(&wanted) {
            return Ok(Arc::clone(known));
        }
        let content = match self.read_before(&wanted) {
            Some(known) => known,
            None => Arc::new(self.read_listed(&wanted, keeps)?),
        };
        self.insert(wanted, Arc::clone(&content));
        Ok(content)
    }

    pub(super) fn of_a_project(&mut self, wanted: Hashed) -> Result<Arc<Content>> {
        let place = self.place(wanted);
        let found = self.read_at(&[place], false)?.pop();
        Ok(found.map_or_default(|(_, content)| content))
    }

    fn place(&mut self, wanted: Hashed) -> usize {
        if let Some(place) = self.places.get(&wanted) {
            return *place;
        }
        let wanted = Arc::new(wanted);
        let place = self.packages.len();
        _ = self.places.insert(Arc::clone(&wanted), place);
        self.packages.push(Package {
            wanted,
            checked: 0,
            content: Arc::default(),
            kept: None,
        });
        place
    }

    fn checked(&self, place: usize, package: &Package, keeps: bool) -> Result<Checked> {
        let kept = package.kept.as_ref();
        let fresh = self.fresh(&package.wanted).map(Arc::clone);
        if let Some(fresh) = fresh.or_else(|| self.read_before(&package.wanted)) {
            return Ok(Checked {
                place,
                content: fresh,
                kept: kept.map(Arc::clone),
            });
        }
        if let Some(kept) = kept.filter(|kept| kept.is_as_before()) {
            return Ok(Checked {
                place,
                content: Arc::clone(&kept.content),
                kept: Some(Arc::clone(kept)),
            });
        }
        let since = SystemTime::now();
        let content = Arc::new(read(&package.wanted, keeps)?);
        let will_be_asked_again = self.round > 1;
        let kept = will_be_asked_again
            .then(|| Kept::new(&package.wanted, &content, since))
            .flatten();
        Ok(Checked {
            place,
            content,
            kept: kept.map(Arc::new),
        })
    }

    fn check(&self, places: &[usize], keeps: bool) -> Result<Vec<Checked>> {
        let unchecked: Vec<(usize, &Package)> = places
            .iter()
            .filter_map(|place| Some((*place, self.packages.get(*place)?)))
            .filter(|(_, package)| package.checked != self.round)
            .collect();
        let check = |(place, package)| self.checked(place, package, keeps);
        if rasp_write::has_workers() {
            unchecked.into_par_iter().map(check).collect()
        } else {
            unchecked.into_iter().map(check).collect()
        }
    }

    fn is_clock_set_back(&mut self) -> bool {
        let now = Clock::now();
        now.was_set_back_since(std::mem::replace(&mut self.clock, now))
    }

    pub(super) fn upstream(
        &mut self,
        index: usize,
        keeps: bool,
        of: impl FnOnce() -> Vec<Hashed>,
    ) -> Result<Vec<Read>> {
        let places = if let Some(known) = self.upstream.get(&index) {
            Arc::clone(known)
        } else {
            let places: Arc<[usize]> = of().into_iter().map(|wanted| self.place(wanted)).collect();
            drop(self.upstream.insert(index, Arc::clone(&places)));
            places
        };
        self.read_at(&places, keeps)
    }

    pub(super) fn number(&mut self, path: &Path) -> usize {
        self.paths.number(path)
    }

    pub(super) fn path(&self, number: usize) -> Option<&PathBuf> {
        self.paths.all.get(number)
    }

    pub(super) fn is_below(&self, number: usize, folder: &Path) -> bool {
        self.path(number).is_some_and(|path| {
            let start = folder.as_os_str().as_encoded_bytes();
            path.as_os_str().as_encoded_bytes().starts_with(start) && path.starts_with(folder)
        })
    }

    pub(super) fn direct(
        &mut self,
        folder: &Path,
        workspace: Option<&Path>,
        content: &Arc<Content>,
        look: impl FnOnce() -> Arc<Direct>,
    ) -> Arc<Direct> {
        let key = (folder.to_path_buf(), workspace.map(Path::to_path_buf));
        let round = self.round;
        if let Some(known) = self.looked.get_mut(&key)
            && Arc::ptr_eq(&known.content, content)
            && (known.round == round || known.is_settled && self.looks.are_as_before(&known.files))
        {
            known.round = round;
            return Arc::clone(&known.direct);
        }
        let will_be_asked_again = round > 1;
        let since = SystemTime::now().checked_sub(UNSEEN_STEP);
        let direct = look();
        let read = direct.files.iter().chain(&direct.around);
        let files = looks(read.filter(|_| will_be_asked_again).cloned());
        let is_older = |mark: &Mark| since.is_some_and(|since| mark.is_from_before(since));
        let is_settled = will_be_asked_again
            && files.iter().all(|(path, (mark, behind))| {
                is_older(mark) && behind.iter().all(is_older) || !path.exists()
            });
        let looked = Looked {
            round,
            content: Arc::clone(content),
            files,
            is_settled,
            direct: Arc::clone(&direct),
        };
        drop(self.looked.insert(key, looked));
        direct
    }

    pub(super) fn known_steps(&self, asked: Asked) -> Option<Arc<Steps>> {
        let (round, steps) = self.steps.get(&asked)?;
        (*round == self.round).then(|| Arc::clone(steps))
    }

    pub(super) fn steps(
        &mut self,
        named: String,
        direct: &Direct,
        chosen: impl Fn(&Place) -> Hashed,
    ) -> Arc<Steps> {
        let files = direct.files.iter().map(|path| self.paths.number(path));
        let files = files.collect();
        let next = direct.places.iter().map(|place| {
            let folder = self.paths.number(&place.dir);
            (folder, self.place(chosen(place)))
        });
        Arc::new(Steps {
            named,
            files,
            next: next.collect(),
            doubt: direct.doubt.clone(),
        })
    }

    pub(super) fn keep_steps(&mut self, asked: Asked, steps: &Arc<Steps>) {
        drop(self.steps.insert(asked, (self.round, Arc::clone(steps))));
    }

    pub(super) fn read_at(&mut self, places: &[usize], keeps: bool) -> Result<Vec<Read>> {
        let is_new = |place: &usize| {
            let package = self.packages.get(*place);
            package.is_some_and(|package| package.checked != self.round)
        };
        if !places.iter().any(is_new) {
            return Ok(self.packages_at(places));
        }
        let first = self.check(places, keeps)?;
        let checked = if self.is_clock_set_back() {
            for package in &mut self.packages {
                package.kept = None;
            }
            self.check(places, keeps)?
        } else {
            first
        };
        for Checked {
            place,
            content,
            kept,
        } in checked
        {
            if let Some(package) = self.packages.get_mut(place) {
                package.checked = self.round;
                package.content = content;
                package.kept = kept;
            }
        }
        Ok(self.packages_at(places))
    }

    fn packages_at(&self, places: &[usize]) -> Vec<Read> {
        let packages = places.iter().filter_map(|place| self.packages.get(*place));
        packages
            .map(|package| (Arc::clone(&package.wanted), Arc::clone(&package.content)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::sync::Arc;
    use std::time::Duration;

    use super::super::{Hashed, Listing};
    use super::{Clock, Content, Direct, Hashes, Made, cache};

    fn write(top: &Path, name: &str, text: &str) {
        fs::create_dir_all(top.join(name).parent().unwrap()).unwrap();
        fs::write(top.join(name), text).unwrap();
    }

    fn repository() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in [
            (".git/HEAD", "ref: refs/heads/main\n"),
            (".git/info/exclude", "*.log\n"),
            (".gitignore", "made\nnode_modules\n"),
            ("ui/package.json", "{}"),
            ("ui/src/a.js", "let a = 1;\n"),
            ("old.js", "let a = 0;\n"),
            ("ui/src/b.log", "b\n"),
            ("ui/src/made/c.js", "let c = 1;\n"),
            ("ui/node_modules/x/index.js", "x\n"),
            ("ui/made/api.json", "{}"),
        ] {
            write(dir.path(), name, text);
        }
        std::thread::sleep(Duration::from_millis(100));
        dir
    }

    fn wanted(top: &Path, inputs: &[&str]) -> Hashed {
        Hashed {
            dir: top.join("ui"),
            inputs: inputs.iter().map(|input| (*input).to_owned()).collect(),
            outputs: Vec::new(),
            listing: Listing::Own,
        }
    }

    type Change = (&'static str, fn(&Path));

    fn next(hashes: &mut Hashes, wanted: &Hashed) -> Arc<Content> {
        hashes.clear();
        let mut found = hashes.upstream(0, false, || vec![wanted.clone()]).unwrap();
        found.pop().unwrap().1
    }

    fn real(wanted: &Hashed) -> String {
        cache::hash_inputs(&wanted.dir, &wanted.inputs, &wanted.outputs, false)
            .unwrap()
            .hash
    }

    #[cfg(unix)]
    fn kept(hashes: &mut Hashes) -> &mut super::Kept {
        Arc::get_mut(hashes.packages[0].kept.as_mut().unwrap()).unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn a_change_time_that_is_older_than_the_known_one_leads_to_a_full_read() {
        let dir = repository();
        let wanted = wanted(dir.path(), &["**"]);
        let mut hashes = Hashes::default();
        let first = next(&mut hashes, &wanted);
        assert!(Arc::ptr_eq(&first, &next(&mut hashes, &wanted)));
        for (_, (mark, _)) in &mut kept(&mut hashes).files {
            *mark = mark.changed_later(1);
        }
        assert!(!Arc::ptr_eq(&first, &next(&mut hashes, &wanted)));
    }

    #[cfg(unix)]
    #[test]
    fn a_clock_that_was_set_back_leads_to_a_full_read_although_every_time_is_equal() {
        let dir = repository();
        let wanted = wanted(dir.path(), &["**"]);
        let mut hashes = Hashes::default();
        let first = next(&mut hashes, &wanted);
        assert!(Arc::ptr_eq(&first, &next(&mut hashes, &wanted)));
        hashes.clock.time += Duration::from_secs(5);
        let second = next(&mut hashes, &wanted);
        assert!(!Arc::ptr_eq(&first, &second));
        assert_eq!(first.hash, second.hash);
        assert!(Arc::ptr_eq(&second, &next(&mut hashes, &wanted)));
    }

    #[cfg(unix)]
    #[test]
    fn a_time_to_come_is_never_kept() {
        let dir = repository();
        let wanted = wanted(dir.path(), &["**"]);
        let content = Arc::new(super::read(&wanted, false).unwrap());
        let now = std::time::SystemTime::now();
        assert!(super::Kept::new(&wanted, &content, now).is_some());
        let set_back = now - Duration::from_hours(1);
        assert!(super::Kept::new(&wanted, &content, set_back).is_none());
    }

    #[test]
    fn only_a_clock_that_falls_behind_was_set_back() {
        let before = Clock::now();
        let later = |shown: Duration, passed: Duration| Clock {
            from: before.from + passed,
            time: before.time + shown,
            until: before.until + passed,
        };
        let second = Duration::from_secs(1);
        assert!(!later(second, second).was_set_back_since(before));
        assert!(!later(second * 60, second).was_set_back_since(before));
        assert!(later(second, second * 2).was_set_back_since(before));
        let back = Clock {
            time: before.time - second,
            ..before
        };
        assert!(back.was_set_back_since(before));
    }

    #[cfg(unix)]
    #[test]
    fn a_package_without_a_change_is_read_once() {
        let dir = repository();
        let wanted = wanted(dir.path(), &["**", "made/api.json"]);
        let mut hashes = Hashes::default();
        let first = next(&mut hashes, &wanted);
        assert!(Arc::ptr_eq(&first, &next(&mut hashes, &wanted)));
        write(dir.path(), "docs/a.md", "a\n");
        assert!(Arc::ptr_eq(&first, &next(&mut hashes, &wanted)));
    }

    #[cfg(unix)]
    #[test]
    fn a_project_is_read_again_after_a_task_only_when_something_in_it_changed() {
        let dir = repository();
        let project = Hashed {
            dir: dir.path().to_path_buf(),
            ..wanted(dir.path(), &["**", "!**/drizzle.config.*"])
        };
        let mut hashes = Hashes::default();
        let mut reads = Vec::new();
        let mut after_a_task = |reads: &mut Vec<Arc<Content>>| {
            hashes.clear();
            let found = hashes.of_a_project(project.clone()).unwrap();
            let known = hashes.get(&project).unwrap();
            assert!(Arc::ptr_eq(&found, known));
            if !reads.iter().any(|read| Arc::ptr_eq(read, &found)) {
                reads.push(Arc::clone(&found));
            }
            found.hash.clone()
        };
        for _ in 0..50 {
            assert_eq!(after_a_task(&mut reads), real(&project));
        }
        assert_eq!(reads.len(), 1);
        write(dir.path(), "ui/src/a.js", "let a = 2;\n");
        std::thread::sleep(Duration::from_millis(100));
        for _ in 0..50 {
            assert_eq!(after_a_task(&mut reads), real(&project));
        }
        assert_eq!(reads.len(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn packages_that_share_settings_look_at_them_once_in_a_round() {
        const PACKAGES: usize = 300;
        let dir = repository();
        let shared = ["package.json", "tsconfig.base.json", "pnpm-lock.yaml"];
        for name in shared {
            write(dir.path(), name, "{}");
        }
        std::thread::sleep(Duration::from_millis(100));
        let mut hashes = Hashes::default();
        let content = Arc::default();
        let mut after_a_task = || {
            hashes.clear();
            let mut read = 0;
            for package in 0..PACKAGES {
                let folder = dir.path().join(format!("packages/{package}"));
                drop(hashes.direct(&folder, None, &content, || {
                    read += 1;
                    let mut direct = Direct::default();
                    let files = shared.iter().map(|name| dir.path().join(name));
                    direct.files.extend(files);
                    Arc::new(direct)
                }));
            }
            (read, hashes.looks.seen.len())
        };
        assert_eq!(after_a_task(), (PACKAGES, 0));
        assert_eq!(after_a_task(), (0, shared.len()));
        write(dir.path(), "tsconfig.base.json", "{ }");
        assert_eq!(after_a_task().0, PACKAGES);
    }

    #[test]
    fn many_tasks_look_once_in_a_round_at_what_a_task_before_them_made() {
        let dir = repository();
        let paths = ["ui/made/api.json", "ui/src/made/c.js"].map(|name| dir.path().join(name));
        let mut made = Made::new(paths.to_vec(), 1);
        let first = made.now(1);
        write(dir.path(), "ui/made/api.json", "[1, 2]");
        let in_the_same_round = (0..500).filter(|_| Arc::ptr_eq(&first, &made.now(1)));
        assert_eq!(in_the_same_round.count(), 500);
        let second = made.now(2);
        let pairs = first.iter().zip(second.iter());
        let changed: Vec<bool> = pairs.map(|(before, now)| before != now).collect();
        assert_eq!(changed, [true, false]);
        for round in 3..50 {
            assert!(Arc::ptr_eq(&second, &made.now(round)), "{round}");
        }
        fs::remove_file(&paths[1]).unwrap();
        assert_ne!(second[1], made.now(50)[1]);
    }

    #[test]
    fn a_folder_that_a_task_read_is_not_read_again_for_another_package() {
        let dir = repository();
        let listings = [
            (true, Listing::Own, Listing::OwnOrIgnored),
            (false, Listing::OwnOrIgnored, Listing::Own),
        ];
        for (is_first, listing, listing_of_the_other) in listings {
            let wanted = Hashed {
                listing,
                ..wanted(dir.path(), &["**"])
            };
            let other = Hashed {
                listing: listing_of_the_other,
                ..wanted.clone()
            };
            let mut hashes = Hashes::default();
            let of_a_package = |hashes: &mut Hashes, wanted: &Hashed| {
                let mut found = hashes.upstream(0, false, || vec![wanted.clone()]).unwrap();
                found.pop().unwrap().1
            };
            let (first, second) = if is_first {
                let first = hashes.of(wanted, false).unwrap();
                (first, of_a_package(&mut hashes, &other))
            } else {
                let first = of_a_package(&mut hashes, &wanted);
                (first, hashes.of(other, false).unwrap())
            };
            assert!(Arc::ptr_eq(&first, &second), "{is_first}");
        }
    }

    #[test]
    fn what_a_step_read_without_its_manifests_is_not_used_for_a_task() {
        let dir = repository();
        for listing in [Listing::Own, Listing::OwnOrIgnored] {
            let of_a_task = Hashed {
                listing,
                ..wanted(dir.path(), &["**"])
            };
            let of_a_step = Hashed {
                listing: Listing::WithoutManifests,
                ..of_a_task.clone()
            };
            let mut hashes = Hashes::default();
            hashes.insert(of_a_step.clone(), Arc::default());
            let found = hashes.of(of_a_task, false).unwrap();
            assert!(!found.manifests.is_empty(), "{listing:?}");
            let of_the_step = &hashes.fresh(&of_a_step).unwrap().manifests;
            assert_eq!(*of_the_step, Vec::<std::path::PathBuf>::new());
        }
    }

    #[test]
    fn tasks_of_one_folder_share_its_list_until_something_runs() {
        let dir = repository();
        let all: [&[&str]; 5] = [
            &["**"],
            &["src/**"],
            &["**", "!src/**"],
            &["package.json", "made/api.json"],
            &["../old.js", "package.json"],
        ];
        let mut hashes = Hashes::default();
        for inputs in all {
            let wanted = wanted(dir.path(), inputs);
            let alone = cache::hash_inputs(&wanted.dir, &wanted.inputs, &[], false).unwrap();
            let shared = hashes.of(wanted, false).unwrap();
            assert_eq!(shared.files, alone.files, "{inputs:?}");
            assert_eq!(shared.hash, alone.hash, "{inputs:?}");
            assert_eq!(shared.looks, alone.looks, "{inputs:?}");
            assert_eq!(shared.manifests, alone.manifests, "{inputs:?}");
            assert_eq!(shared.choosers, alone.choosers, "{inputs:?}");
        }
        write(dir.path(), "ui/src/new.js", "let b = 1;\n");
        let has_the_new_file = |hashes: &mut Hashes, inputs: &[&str]| {
            let found = hashes.of(wanted(dir.path(), inputs), false).unwrap();
            found.files.iter().any(|name| name == "src/new.js")
        };
        assert!(!has_the_new_file(&mut hashes, &["src/*.js"]));
        hashes.forget_the_list();
        assert!(has_the_new_file(&mut hashes, &["src/n*.js"]));
        write(dir.path(), "ui/src/next.js", "let c = 1;\n");
        hashes.clear();
        let found = hashes.of(wanted(dir.path(), &["**"]), false).unwrap();
        assert!(found.files.iter().any(|name| name == "src/next.js"));
    }

    #[test]
    fn a_folder_that_git_ignores_as_a_whole_is_read_for_the_package_that_names_it() {
        let dir = repository();
        write(dir.path(), "ui/.gitignore", "made/*\n");
        write(dir.path(), "ui/made/package.json", "{}\n");
        let wanted = |listing| Hashed {
            dir: dir.path().join("ui/made"),
            listing,
            ..wanted(dir.path(), &["**"])
        };
        for is_read_first in [true, false] {
            let mut hashes = Hashes::default();
            let before = is_read_first.then(|| hashes.of(wanted(Listing::Own), false).unwrap());
            let named = hashes
                .upstream(0, false, || vec![wanted(Listing::OwnOrIgnored)])
                .unwrap();
            let own = before.unwrap_or_else(|| hashes.of(wanted(Listing::Own), false).unwrap());
            assert_eq!(own.files, Vec::<String>::new(), "{is_read_first}");
            assert_eq!(named[0].1.files, ["api.json", "package.json"]);
        }
    }

    #[test]
    fn a_package_is_read_again_after_every_kind_of_change() {
        let changes: [Change; 12] = [
            ("same size", |top| write(top, "ui/src/a.js", "let a = 2;\n")),
            ("new", |top| write(top, "ui/src/d.js", "d\n")),
            ("new folder", |top| write(top, "ui/lib/d.js", "d\n")),
            ("gone", |top| {
                fs::remove_file(top.join("ui/src/a.js")).unwrap();
            }),
            ("renamed", |top| {
                fs::rename(top.join("ui/src/a.js"), top.join("ui/src/z.js")).unwrap();
            }),
            ("folder renamed", |top| {
                fs::rename(top.join("ui/src"), top.join("ui/lib")).unwrap();
            }),
            ("older file of the same size put in place", |top| {
                fs::rename(top.join("old.js"), top.join("ui/src/a.js")).unwrap();
            }),
            ("ignored above", |top| {
                write(top, ".gitignore", "made\nnode_modules\na.js\n");
            }),
            ("ignored inside", |top| {
                write(top, "ui/.gitignore", "a.js\n");
            }),
            ("excluded", |top| write(top, ".git/info/exclude", "*.txt\n")),
            ("named and ignored", |top| {
                write(top, "ui/made/api.json", "[]");
            }),
            ("ignored lock file", |top| {
                write(top, "ui/node_modules/.package-lock.json", "{}");
            }),
        ];
        for (name, change) in changes {
            let dir = repository();
            let wanted = wanted(dir.path(), &["**", "made/api.json"]);
            let mut hashes = Hashes::default();
            let before = next(&mut hashes, &wanted);
            change(dir.path());
            let after = next(&mut hashes, &wanted);
            assert_ne!(before.hash, after.hash, "{name}");
            assert_eq!(real(&wanted), after.hash, "{name}");
        }
    }

    #[test]
    fn a_named_file_that_was_missing_counts_when_it_comes() {
        let dir = repository();
        let wanted = wanted(dir.path(), &["src/**", "made/new.json"]);
        let mut hashes = Hashes::default();
        let before = next(&mut hashes, &wanted);
        write(dir.path(), "ui/made/new.json", "{}");
        assert_ne!(before.hash, next(&mut hashes, &wanted).hash);
    }

    #[test]
    fn a_change_of_the_same_size_within_one_tick_of_the_clock_counts() {
        let dir = repository();
        let wanted = wanted(dir.path(), &["**"]);
        let mut hashes = Hashes::default();
        for round in 0..300 {
            let text = format!("let a = {};\n", round % 10);
            write(dir.path(), "ui/src/a.js", &text);
            assert_eq!(next(&mut hashes, &wanted).hash, real(&wanted), "{round}");
        }
    }

    #[test]
    fn a_change_that_keeps_the_time_of_the_file_counts() {
        let dir = repository();
        let wanted = wanted(dir.path(), &["**"]);
        let path = dir.path().join("ui/src/a.js");
        let time = fs::metadata(&path).unwrap().modified().unwrap();
        let mut hashes = Hashes::default();
        let before = next(&mut hashes, &wanted);
        write(dir.path(), "ui/src/a.js", "let a = 2;\n");
        let file = fs::OpenOptions::new().append(true).open(&path).unwrap();
        file.set_modified(time).unwrap();
        drop(file);
        let after = next(&mut hashes, &wanted);
        assert_ne!(before.hash, after.hash);
        assert_eq!(real(&wanted), after.hash);
    }
}
