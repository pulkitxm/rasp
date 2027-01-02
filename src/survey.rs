use std::collections::{BTreeSet, HashMap, HashSet};
use std::ffi::OsStr;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use rasp_grep::ignore::{
    self as walking, DirEntry, ParallelVisitorBuilder as _, WalkBuilder, WalkState,
};

use crate::cache::{FileState, Stamp, look_into};
use crate::{config, engine, look, memory, oxlint, python};

#[derive(Debug)]
pub(crate) struct Entry {
    path: PathBuf,
    regular: bool,
    depth: usize,
}

impl AsRef<Path> for Entry {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

impl Entry {
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) const fn is_regular(&self) -> bool {
        self.regular
    }

    pub(crate) fn is_file(&self) -> bool {
        self.regular || self.path.is_file()
    }

    fn folder(&self) -> Option<&OsStr> {
        self.path.parent().map(Path::as_os_str)
    }

    fn below_target(&self) -> impl Iterator<Item = &Path> {
        self.path.ancestors().take(self.depth)
    }

    fn surely_visible(&self) -> bool {
        !self.below_target().any(is_hidden)
    }
}

fn is_hidden(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt as _;
        const HIDDEN: u32 = 2;
        if std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_attributes() & HIDDEN != 0) {
            return true;
        }
    }
    path.file_name()
        .is_some_and(|name| name.as_encoded_bytes().starts_with(b"."))
}

fn is_locked(entry: &Entry) -> bool {
    !look::is_real_file(&entry.path)
        && entry.path.symlink_metadata().is_err_and(|error| {
            crate::skipped::is_closed(entry.path.parent().unwrap_or(&entry.path), &error)
        })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Languages {
    pub(crate) python: bool,
    pub(crate) scripts: bool,
}

#[derive(Debug)]
pub(crate) struct Survey {
    files: Vec<Entry>,
    named_dirs: Vec<Entry>,
    vendored: Vec<PathBuf>,
    tree: Option<Tree>,
    trail: Mutex<Option<Trail>>,
}

const FRESH: Duration = Duration::from_millis(200);

#[derive(Debug)]
struct Tree {
    walked: Instant,
    top: PathBuf,
    folders: Vec<PathBuf>,
    unentered: Vec<PathBuf>,
}

impl python::Listing for Survey {
    fn top(&self) -> Option<&Path> {
        let fresh = |tree: &&Tree| tree.walked.elapsed() < FRESH;
        self.tree.as_ref().filter(fresh).map(|tree| &*tree.top)
    }

    fn top_at_any_age(&self) -> Option<&Path> {
        self.tree.as_ref().map(|tree| &*tree.top)
    }

    fn folders(&self) -> Vec<&Path> {
        let folders = self.tree.iter().flat_map(|tree| &tree.folders);
        folders.map(PathBuf::as_path).collect()
    }

    fn paths(&self) -> Vec<&Path> {
        self.files.iter().map(Entry::path).collect()
    }

    fn unentered(&self) -> Vec<&Path> {
        let unentered = self.tree.iter().flat_map(|tree| &tree.unentered);
        unentered.map(PathBuf::as_path).collect()
    }
}

#[derive(Debug, Default)]
pub(crate) struct Trail {
    pub(crate) folders: Vec<(PathBuf, Stamp)>,
    pub(crate) files: Vec<(PathBuf, Stamp)>,
    pub(crate) packages: Vec<(PathBuf, bool)>,
    pub(crate) environments: Vec<(PathBuf, bool)>,
    pub(crate) configs: BTreeSet<PathBuf>,
}

impl Trail {
    pub(crate) fn ask(&mut self, folders: &[PathBuf]) {
        let above: HashSet<&Path> = folders
            .iter()
            .flat_map(|folder| folder.ancestors())
            .collect();
        self.configs.extend(above.into_iter().flat_map(|folder| {
            config::FILE_NAMES
                .iter()
                .chain(&[".git"])
                .map(|name| folder.join(name))
        }));
    }

    fn follow(&mut self, path: &Path, is_dir: bool) {
        if !is_dir {
            let probed = |name: &OsStr| {
                let mut hidden = memory::HIDDEN_BY_IGNORES.iter();
                hidden.any(|hidden| name == *hidden)
            };
            if path.file_name().is_some_and(probed) {
                return;
            }
            let stamp = std::fs::metadata(path)
                .map_or(Stamp::UNKNOWN, |meta| FileState::of(path, &meta).stamp);
            self.files.push((path.to_path_buf(), stamp));
            return;
        }
        let (stamp, hidden) =
            look_into(path, memory::HIDDEN_BY_IGNORES).unwrap_or((Stamp::UNKNOWN, Vec::new()));
        self.folders.push((path.to_path_buf(), stamp));
        if engine::has_vendored_name(path) || engine::asks_git(path) {
            self.packages
                .push((path.to_path_buf(), engine::is_jvm_package(path)));
        }
        if hidden.iter().any(|(name, _)| *name == engine::VIRTUALENV) {
            self.environments
                .push((path.to_path_buf(), engine::is_virtualenv(path)));
        }
        self.files.extend(
            hidden
                .into_iter()
                .map(|(name, stamp)| (path.join(name), stamp)),
        );
    }

    pub(crate) fn sizes(&self) -> HashMap<&OsStr, u64> {
        let files = self.files.iter();
        files
            .map(|(path, stamp)| (path.as_os_str(), stamp.size()))
            .collect()
    }

    pub(crate) fn folder_names(&self) -> HashSet<&OsStr> {
        let names = self.folders.iter().map(|(path, _)| path.as_os_str());
        names.collect()
    }

    fn append(&mut self, other: &mut Self) {
        self.folders.append(&mut other.folders);
        self.files.append(&mut other.files);
        self.packages.append(&mut other.packages);
        self.environments.append(&mut other.environments);
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) enum Follow {
    #[default]
    Nothing,
    LikeGit,
    PastGlobalIgnores,
}

#[derive(Default)]
struct Walked {
    files: Vec<Entry>,
    named_dirs: Vec<Entry>,
    folders: Vec<PathBuf>,
    errors: Vec<ignore::Error>,
    trail: Option<Trail>,
}

impl Walked {
    fn new(followed: bool) -> Self {
        Self {
            trail: followed.then(Trail::default),
            ..Self::default()
        }
    }
}

#[derive(Default)]
struct LeftOut {
    git: Vec<PathBuf>,
    vendored: Vec<PathBuf>,
}

struct Visitor<'a> {
    walked: Walked,
    all: &'a Mutex<Walked>,
}

impl walking::ParallelVisitor for Visitor<'_> {
    fn visit(&mut self, entry: Result<DirEntry, walking::Error>) -> WalkState {
        match entry {
            Ok(entry) if engine::is_special(&entry) => {}
            Ok(entry) => {
                let kind = entry.file_type();
                if let Some(trail) = &mut self.walked.trail {
                    trail.follow(entry.path(), kind.is_some_and(|kind| kind.is_dir()));
                }
                let found = Entry {
                    regular: kind.is_some_and(engine::is_regular_file),
                    depth: entry.depth(),
                    path: entry.into_path(),
                };
                let is_dir = kind.is_some_and(|kind| kind.is_dir());
                if is_dir && found.depth > 0 {
                    self.walked.folders.push(found.path.clone());
                }
                if !is_dir {
                    self.walked.files.push(found);
                } else if python::is_python(&found.path)
                    || oxlint::is_lintable(&found.path)
                    || engine::has_vendored_name(&found.path)
                {
                    self.walked.named_dirs.push(found);
                }
            }
            Err(error) => {
                let error = crate::skipped::of_our_walk(error);
                self.walked.errors.push(error);
            }
        }
        WalkState::Continue
    }
}

impl Drop for Visitor<'_> {
    fn drop(&mut self) {
        let mut all = self.all.lock().unwrap_or_else(PoisonError::into_inner);
        all.files.append(&mut self.walked.files);
        all.named_dirs.append(&mut self.walked.named_dirs);
        all.folders.append(&mut self.walked.folders);
        all.errors.append(&mut self.walked.errors);
        if let Some((all, own)) = all.trail.as_mut().zip(self.walked.trail.as_mut()) {
            all.append(own);
        }
    }
}

struct Visitors<'a> {
    all: &'a Mutex<Walked>,
    followed: bool,
}

impl<'a> walking::ParallelVisitorBuilder<'a> for Visitors<'a> {
    fn build(&mut self) -> Box<dyn walking::ParallelVisitor + 'a> {
        Box::new(Visitor {
            walked: Walked::new(self.followed),
            all: self.all,
        })
    }
}

const MOST_WALKERS: usize = 12;

pub(crate) fn files_below(
    walk: &WalkBuilder,
    is_wanted: impl Fn(&DirEntry) -> bool + Sync,
) -> Vec<PathBuf> {
    files_below_with(walk, is_wanted, |error| crate::skipped::walk_error(&error))
}

pub(crate) fn files_below_with(
    walk: &WalkBuilder,
    is_wanted: impl Fn(&DirEntry) -> bool + Sync,
    mut failed: impl FnMut(ignore::Error),
) -> Vec<PathBuf> {
    let is_wanted =
        |entry: &DirEntry| entry.file_type().is_some_and(|kind| !kind.is_dir()) && is_wanted(entry);
    at_once(walk, &is_wanted, &mut failed).unwrap_or_else(|| {
        let found = crate::skipped::walked_with(walk, failed).into_iter();
        found.filter(is_wanted).map(DirEntry::into_path).collect()
    })
}

pub(crate) fn can_walk_at_once() -> bool {
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    rasp_write::can_start(cores.min(MOST_WALKERS)).is_ok()
}

fn at_once(
    walk: &WalkBuilder,
    is_wanted: &(impl Fn(&DirEntry) -> bool + Sync),
    name: &mut impl FnMut(ignore::Error),
) -> Option<Vec<PathBuf>> {
    if !can_walk_at_once() {
        return None;
    }
    let (found, files) = crossbeam_channel::unbounded();
    let (failed, errors) = crossbeam_channel::unbounded();
    walk.build_parallel().run(|| {
        Box::new(|entry| {
            let unread = entry.as_ref().ok().and_then(DirEntry::error);
            if let Some(error) = unread.filter(|error| error.refusal().is_some()) {
                drop(failed.send(error.clone()));
            }
            match entry {
                Ok(entry) if is_wanted(&entry) => drop(found.send(entry.into_path())),
                Ok(_) => {}
                Err(error) => drop(failed.send(error)),
            }
            WalkState::Continue
        })
    });
    drop((found, failed));
    let errors: Vec<walking::Error> = errors.into_iter().collect();
    if errors.iter().any(|error| error.refusal().is_some()) {
        return None;
    }
    errors
        .into_iter()
        .map(crate::skipped::of_our_walk)
        .for_each(name);
    Some(files.into_iter().collect())
}

fn expected(dirs: &[PathBuf]) -> usize {
    let [dir] = dirs else {
        return usize::MAX;
    };
    let count = || {
        let mut header = [0; 12];
        let index = dir.join(".git/index");
        if !index.is_file() {
            return None;
        }
        let mut index = rasp_write::once_let_go(&index, || std::fs::File::open(&index)).ok()?;
        index.read_exact(&mut header).ok()?;
        let [b'D', b'I', b'R', b'C', _, _, _, _, count @ ..] = header else {
            return None;
        };
        usize::try_from(u32::from_be_bytes(count)).ok()
    };
    count().unwrap_or(usize::MAX)
}

fn walk(dirs: &[PathBuf], vendored: bool, followed: bool, globally: bool) -> (Walked, LeftOut) {
    let mut found = None;
    let mut threads = python::walkers(expected(dirs));
    drop(rasp_write::once_a_file_is_free(|| {
        let (seen, _) = &*found.insert(walk_with(threads, dirs, vendored, followed, globally));
        threads = 1;
        seen.errors
            .iter()
            .find_map(rasp_write::refusal_in_walk)
            .map_or(Ok(()), Err)
    }));
    found.unwrap_or_default()
}

fn walk_with(
    threads: usize,
    dirs: &[PathBuf],
    vendored: bool,
    followed: bool,
    globally: bool,
) -> (Walked, LeftOut) {
    let all = Mutex::new(Walked::new(followed));
    let skipped = Arc::new(Mutex::new(LeftOut::default()));
    if let Some((first, rest)) = dirs.split_first() {
        let mut builder = WalkBuilder::new(first);
        for dir in rest {
            _ = builder.add(dir);
        }
        let left_out = Arc::clone(&skipped);
        _ = builder
            .threads(threads)
            .hidden(false)
            .git_global(globally)
            .filter_entry(move |entry| {
                let git = entry.file_name() == ".git";
                let out = git
                    || (!vendored
                        && entry.depth() > 0
                        && entry.file_type().is_some_and(|kind| kind.is_dir())
                        && engine::is_vendored(entry.path()));
                if out {
                    let mut left_out = left_out.lock().unwrap_or_else(PoisonError::into_inner);
                    let list = if git {
                        &mut left_out.git
                    } else {
                        &mut left_out.vendored
                    };
                    list.push(entry.path().to_path_buf());
                }
                !out
            });
        let mut visitors = Visitors {
            all: &all,
            followed,
        };
        let most = if threads == 0 { MOST_WALKERS } else { threads };
        if rasp_write::can_start(most).is_ok() {
            builder.build_parallel().visit(&mut visitors);
        } else {
            let mut visitor = visitors.build();
            for entry in builder.build() {
                _ = visitor.visit(entry);
            }
        }
    }
    let seen = all.into_inner().unwrap_or_else(PoisonError::into_inner);
    let left_out = std::mem::take(&mut *skipped.lock().unwrap_or_else(PoisonError::into_inner));
    (seen, left_out)
}

fn set_aside_kept_texts(files: &mut Vec<Entry>) -> bool {
    let mut has_kept_texts = false;
    files.retain(|entry| {
        let is_ours = entry.path.file_name().is_some_and(rasp_write::is_staged);
        if is_ours {
            rasp_write::forget(&entry.path);
            has_kept_texts |= entry.path.symlink_metadata().is_ok();
        }
        !is_ours
    });
    has_kept_texts
}

impl Survey {
    fn take(targets: &[PathBuf], vendored: bool, follow: Follow) -> Self {
        let (named, dirs): (Vec<PathBuf>, Vec<PathBuf>) = targets
            .iter()
            .cloned()
            .partition(|target| look::is_file(target));
        let wider = matches!(follow, Follow::PastGlobalIgnores)
            && !walking::gitignore::Gitignore::global().0.is_empty();
        let followed = !matches!(follow, Follow::Nothing);
        let (mut seen, mut left_out) = walk(&dirs, vendored, followed && !wider, true);
        let has_kept_texts = set_aside_kept_texts(&mut seen.files);
        seen.errors.sort_by_cached_key(ToString::to_string);
        for error in &seen.errors {
            crate::skipped::walk_error(error);
        }
        let named_vendored = left_out.vendored.clone();
        let tree = match &*dirs {
            [top] if named.is_empty() && seen.errors.is_empty() => Some(Tree {
                walked: Instant::now(),
                top: top.clone(),
                folders: std::mem::take(&mut seen.folders),
                unentered: [&*left_out.git, &left_out.vendored].concat(),
            }),
            _ => None,
        };
        if wider {
            let more = walk(&dirs, vendored, true, false);
            seen.trail = more.0.trail.filter(|_| more.0.errors.is_empty());
            left_out = more.1;
        }
        let trail = seen
            .trail
            .filter(|_| seen.errors.is_empty() && named.is_empty() && !has_kept_texts)
            .map(|mut trail| {
                trail
                    .packages
                    .extend(left_out.vendored.into_iter().map(|dir| (dir, false)));
                trail
            });
        seen.files.extend(named.into_iter().map(|path| Entry {
            regular: look::is_real_file(&path) || !path.is_symlink(),
            path,
            depth: 0,
        }));
        engine::sort_by_path(&mut seen.files);
        let links = seen.files.iter().filter(|entry| !entry.regular);
        crate::skipped::name_dead_configs(links.map(|entry| &*entry.path));
        Self {
            vendored: named_vendored,
            trail: Mutex::new(trail),
            files: seen.files,
            named_dirs: seen.named_dirs,
            tree,
        }
    }

    pub(crate) fn take_trail(&self) -> Option<Trail> {
        self.trail
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }

    pub(crate) fn files(&self) -> &[Entry] {
        &self.files
    }

    pub(crate) fn holds(&self, path: &Path) -> bool {
        self.files.iter().any(|entry| entry.path == path)
    }

    pub(crate) fn files_within_reach(&self) -> impl Iterator<Item = &Entry> {
        self.files
            .chunk_by(|a, b| a.folder() == b.folder())
            .filter(|folder| !folder.first().is_some_and(is_locked))
            .flatten()
            .filter(|entry| entry.is_file())
    }

    pub(crate) fn left_out(&self) -> &[PathBuf] {
        &self.vendored
    }

    pub(crate) fn named_dirs(&self) -> &[Entry] {
        &self.named_dirs
    }

    pub(crate) fn languages(&self) -> Option<Languages> {
        let holds = |wanted: fn(&Path) -> bool, leaves_out: fn(&Path) -> bool| {
            let mut candidates = self
                .files
                .iter()
                .chain(&self.named_dirs)
                .filter(|entry| wanted(&entry.path))
                .filter(|entry| !entry.below_target().skip(1).any(leaves_out))
                .peekable();
            if candidates.peek().is_none() && self.vendored.is_empty() {
                return Some(false);
            }
            candidates.any(Entry::surely_visible).then_some(true)
        };
        Some(Languages {
            python: holds(python::is_python, crate::left_out::is_hidden_from_ruff)?,
            scripts: holds(oxlint::is_lintable, engine::is_installed)?,
        })
    }
}

type Taken = (Vec<PathBuf>, bool, Arc<Survey>);

#[derive(Debug, Clone, Default)]
pub(crate) struct Surveys {
    taken: Arc<Mutex<Vec<Taken>>>,
    follow: Follow,
}

impl Surveys {
    pub(crate) fn followed(follow: Follow) -> Self {
        Self {
            follow,
            ..Self::default()
        }
    }

    pub(crate) fn of(&self, targets: &[PathBuf], vendored: bool) -> Arc<Survey> {
        let mut taken = self.taken.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, _, survey)) = taken
            .iter()
            .find(|(of, with, _)| of == targets && *with == vendored)
        {
            return Arc::clone(survey);
        }
        let survey = Arc::new(Survey::take(targets, vendored, self.follow));
        python::expect_files(survey.files.len());
        taken.push((targets.to_vec(), vendored, Arc::clone(&survey)));
        survey
    }
}

impl Surveys {
    pub(crate) fn listing(&self) -> Option<Arc<dyn python::Listing>> {
        Some(self.first()?)
    }

    fn first(&self) -> Option<Arc<Survey>> {
        let taken = self.taken.lock().unwrap_or_else(PoisonError::into_inner);
        taken.first().map(|(_, _, survey)| Arc::clone(survey))
    }

    pub(crate) fn take_trail(&self) -> Option<Trail> {
        self.first()?.take_trail()
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{Entry, FRESH, Follow, Instant, Survey, Surveys};

    fn tree(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        for (rel, text) in files {
            let path = dir.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        dir
    }

    fn found(root: &Path, targets: &[PathBuf], vendored: bool) -> Vec<String> {
        Survey::take(targets, vendored, Follow::Nothing)
            .files()
            .iter()
            .filter(|entry| entry.is_file())
            .map(|entry| {
                let rel = entry.path().strip_prefix(root).unwrap();
                rel.to_string_lossy().replace('\\', "/")
            })
            .collect()
    }

    #[test]
    fn a_survey_lists_what_the_sequential_walk_lists() {
        let dir = tree(&[
            (".gitignore", "ignored/\n*.gen.py\n!kept.gen.py\n"),
            ("a.py", ""),
            ("b.gen.py", ""),
            ("kept.gen.py", ""),
            ("ignored/c.py", ""),
            (".hidden/d.py", ""),
            ("with space/e.js", ""),
            ("with space/.gitignore", "/f.js\n"),
            ("with space/f.js", ""),
            ("vendor/g.py", ""),
            (".git/h.py", ""),
        ]);
        let root = dir.path();
        let mut expected: Vec<String> = crate::tools::walk(&[root.to_path_buf()])
            .filter(|path| path.is_file())
            .map(|path| {
                let rel = path.strip_prefix(root).unwrap();
                rel.to_string_lossy().replace('\\', "/")
            })
            .collect();
        expected.sort();
        assert_eq!(found(root, &[root.to_path_buf()], true), expected);
        expected.retain(|path| path != "vendor/g.py");
        assert_eq!(found(root, &[root.to_path_buf()], false), expected);
        assert_eq!(
            found(root, &[root.join("a.py"), root.join("vendor")], false),
            ["a.py", "vendor/g.py"]
        );
        assert_eq!(found(root, &[], true), Vec::<String>::new());
    }

    #[test]
    fn a_survey_is_a_listing_until_the_tree_may_have_changed() {
        use crate::python::Listing as _;
        let dir = tree(&[("a/b.py", ""), ("vendor/c.py", "")]);
        let root = dir.path();
        let mut survey = Survey::take(&[root.to_path_buf()], false, Follow::Nothing);
        assert_eq!(survey.folders(), [root.join("a")]);
        assert_eq!(survey.paths(), [root.join("a/b.py")]);
        let mut unentered = survey.unentered();
        unentered.sort_unstable();
        assert_eq!(unentered, [root.join(".git"), root.join("vendor")]);
        survey.tree.as_mut().unwrap().walked = Instant::now() + FRESH;
        assert_eq!(survey.top(), Some(root));
        std::thread::sleep(2 * FRESH);
        assert_eq!(survey.top(), None);
        assert_eq!(survey.top_at_any_age(), Some(root));
        let file = Survey::take(&[root.join("a/b.py")], false, Follow::Nothing);
        assert_eq!(file.top(), None);
        assert_eq!(file.top_at_any_age(), None);
    }

    #[cfg(all(feature = "python", feature = "js"))]
    #[test]
    fn languages_are_only_answered_when_the_survey_can_know() {
        use super::Languages;
        let of = |files: &[(&str, &str)], vendored| {
            let dir = tree(files);
            Survey::take(&[dir.path().to_path_buf()], vendored, Follow::Nothing).languages()
        };
        let languages = |python, scripts| Some(Languages { python, scripts });
        assert_eq!(of(&[("a.txt", "")], false), languages(false, false));
        assert_eq!(of(&[("a.py", "")], false), languages(true, false));
        assert_eq!(
            of(&[("a.py", ""), ("b.js", "")], false),
            languages(true, true)
        );
        assert_eq!(of(&[("a.py/b.txt", "")], false), languages(true, false));
        assert_eq!(of(&[("a.js/b.py", "")], false), languages(true, true));
        assert_eq!(of(&[(".tools/a.py", "")], false), None);
        assert_eq!(of(&[("b.js", ""), ("vendor/a.py", "")], false), None);
        assert_eq!(
            of(&[("b.js", ""), ("vendor/a.py", "")], true),
            languages(true, true)
        );
    }

    #[test]
    fn a_file_that_vanishes_takes_no_other_file_with_it() {
        let dir = tree(&[("s/.swp", ""), ("s/a.sh", ""), ("s/b.py", ""), ("t.py", "")]);
        let survey = Survey::take(&[dir.path().to_path_buf()], false, Follow::Nothing);
        std::fs::remove_file(dir.path().join("s/.swp")).unwrap();
        let found: Vec<&Path> = survey.files_within_reach().map(Entry::path).collect();
        for left in ["s/a.sh", "s/b.py", "t.py"] {
            assert!(found.contains(&dir.path().join(left).as_path()), "{left}");
        }
    }

    #[test]
    fn the_same_targets_are_walked_once() {
        let dir = tree(&[("a.py", "")]);
        let targets = [dir.path().to_path_buf()];
        let surveys = Surveys::default();
        let shared = surveys.clone();
        let first = surveys.of(&targets, false);
        assert!(std::sync::Arc::ptr_eq(&first, &shared.of(&targets, false)));
        assert!(!std::sync::Arc::ptr_eq(&first, &shared.of(&targets, true)));
    }
}
