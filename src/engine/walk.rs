use std::ffi::{OsStr, OsString};
use std::fs::{File, FileType};
use std::io::{BufRead as _, BufReader};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use ignore::gitignore::{Gitignore, GitignoreBuilder};
use ignore::{Match, gitignore};
use rayon::prelude::*;

use super::{IgnoreRules, WalkEntry, is_regular_file};

pub(crate) const VIRTUALENV: &str = "pyvenv.cfg";
const VIRTUALENV_PARTS: &[&str] = &[
    "bin/python",
    "bin/python3",
    "bin/python.exe",
    "bin/activate",
    "Scripts/python.exe",
    "Scripts/activate",
    "Lib/site-packages",
];

pub(crate) fn is_virtualenv(dir: &Path) -> bool {
    dir.join(VIRTUALENV).is_file()
        && (VIRTUALENV_PARTS
            .iter()
            .any(|part| dir.join(part).symlink_metadata().is_ok())
            || holds_site_packages(&dir.join("lib")))
}

fn holds_site_packages(lib: &Path) -> bool {
    rasp_write::own_folder(lib)
        .iter()
        .any(|entry| entry.path().join("site-packages").is_dir())
}
pub(crate) const RASPIGNORE: &str = ".raspignore";
const DOT_IGNORE: &str = ".ignore";
const GITIGNORE: &str = ".gitignore";
const GIT: &str = ".git";
const KINDS: usize = 4;
const MAX_THREADS: usize = 12;

static WALKERS: LazyLock<Option<rayon::ThreadPool>> = LazyLock::new(|| {
    let threads = std::thread::available_parallelism().map_or(1, NonZeroUsize::get);
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads.min(MAX_THREADS))
        .build()
        .ok()
});

pub(crate) fn spread<T: Sync, R: Send>(items: &[T], each: impl Fn(&T) -> R + Sync) -> Vec<R> {
    WALKERS.as_ref().map_or_else(
        || items.iter().map(&each).collect(),
        |walkers| walkers.install(|| items.par_iter().map(&each).collect()),
    )
}

#[derive(Debug)]
struct Layer {
    up: Option<Arc<Self>>,
    above_start: bool,
    by_kind: [Gitignore; KINDS],
}

struct Found {
    name: OsString,
    kind: FileType,
    hidden: bool,
}

struct Folder {
    path: PathBuf,
    layer: Option<Arc<Layer>>,
}

struct Listed {
    entries: Vec<WalkEntry>,
    notable: Vec<String>,
    layer: Option<Arc<Layer>>,
}

pub(crate) type PassesBy<'a> = &'a (dyn Fn(&Path) -> bool + Sync);
pub(crate) type Ignored<'a> = &'a (dyn Fn(&Path, bool, &Path) + Sync);

#[derive(Clone, Copy)]
enum Verdict<'a> {
    Kept,
    Hidden,
    Ignored(&'a gitignore::Glob),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Entries {
    Folders,
    Files,
    ChosenFiles,
}

pub(super) struct Walk<'a> {
    pub(super) start: &'a Path,
    pub(super) rules: IgnoreRules,
    pub(super) is_whole: bool,
    pub(super) looks_at: Entries,
    pub(super) raspignore: bool,
    pub(super) enters: &'a (dyn Fn(&Path) -> bool + Sync),
    pub(super) passes_by: PassesBy<'a>,
    pub(super) wants: &'a (dyn Fn(&Path) -> bool + Sync),
    pub(super) configured: &'a (dyn Fn(&Path) + Sync),
    pub(super) ignored: Option<Ignored<'a>>,
}

impl Walk<'_> {
    fn is_quiet(&self) -> bool {
        self.looks_at == Entries::Folders
    }

    fn is_told_again(&self) -> bool {
        self.ignored.is_some()
    }

    fn report(&self, path: &Path, error: &std::io::Error) {
        if !self.is_quiet() && !self.is_told_again() {
            crate::skipped::read_error(path, error);
        }
    }

    pub(super) fn run(&self) -> Vec<WalkEntry> {
        rasp_write::sweep(self.start);
        let real = self.start.canonicalize().ok();
        let above = real.as_deref().and_then(|real| self.above(real));
        let inside = Inside {
            walk: self,
            real,
            start: self.start.strip_prefix("./").unwrap_or(self.start),
        };
        if rayon::current_thread_index().is_some() {
            return inside.levels(above, in_parallel);
        }
        match &*WALKERS {
            Some(walkers) => walkers.install(|| inside.levels(above, in_parallel)),
            None => inside.levels(above, one_by_one),
        }
    }

    fn above(&self, real: &Path) -> Option<Arc<Layer>> {
        if !self.rules.parents {
            return None;
        }
        let mut folders: Vec<&Path> = real.ancestors().skip(1).collect();
        folders.reverse();
        let repository = repository_around(real);
        folders.into_iter().fold(None, |up, folder| {
            let is_beyond = is_beyond(repository, folder);
            let has = |name: &str| !is_beyond || name != GITIGNORE && name != GIT;
            let (layer, errors) = self.layer(folder, has, up, true);
            let is_new = !self.is_quiet() && !self.is_told_again();
            for error in errors.iter().filter(|_| is_new) {
                crate::skipped::walk_error(error);
            }
            layer
        })
    }

    fn layer(
        &self,
        dir: &Path,
        has: impl Fn(&str) -> bool,
        up: Option<Arc<Layer>>,
        above_start: bool,
    ) -> (Option<Arc<Layer>>, Vec<ignore::Error>) {
        let mut errors = Vec::new();
        let by_kind = [
            (self.raspignore, RASPIGNORE),
            (self.rules.dot_ignore, DOT_IGNORE),
            (self.rules.git, GITIGNORE),
            (self.rules.git, GIT),
        ]
        .map(|(on, name)| {
            if !on || !has(name) {
                return Gitignore::empty();
            }
            let file = if name == GIT {
                exclude_file(dir).unwrap_or_else(|error| {
                    errors.push(error);
                    None
                })
            } else {
                Some(dir.join(name))
            };
            file.filter(|file| file.is_file() || file.is_dir())
                .map_or_else(Gitignore::empty, |file| matcher(dir, &file, &mut errors))
        });
        if by_kind.iter().all(Gitignore::is_empty) {
            return (up, errors);
        }
        let layer = Layer {
            up,
            above_start,
            by_kind,
        };
        (Some(Arc::new(layer)), errors)
    }
}

pub(super) fn repository_around(folder: &Path) -> Option<&Path> {
    let holds_one = |dir: &&Path| dir.join(GIT).exists() || dir.join(".jj").exists();
    folder.ancestors().find(holds_one)
}

pub(super) fn is_beyond(repository: Option<&Path>, folder: &Path) -> bool {
    repository.is_some_and(|top| folder != top && top.starts_with(folder))
}

fn is_of_raspignore(error: &ignore::Error) -> bool {
    match error {
        ignore::Error::Partial(errors) => errors.iter().any(is_of_raspignore),
        ignore::Error::WithPath { path, err } => !err.is_io() && path.ends_with(RASPIGNORE),
        _ => false,
    }
}

fn matcher(dir: &Path, file: &Path, errors: &mut Vec<ignore::Error>) -> Gitignore {
    let mut builder = GitignoreBuilder::new(dir);
    let added = rasp_write::once_let_go(file, || match builder.add(file) {
        Some(error) if error.is_io() => error.into_io_error().map_or(Ok(None), Err),
        added => Ok(added),
    });
    errors.extend(rasp_write::named(file, added).flatten());
    builder.build().unwrap_or_else(|error| {
        errors.push(error);
        Gitignore::empty()
    })
}

fn first_line(file: &Path) -> Result<Option<String>, ignore::Error> {
    let read = || BufReader::new(File::open(file)?).lines().next().transpose();
    rasp_write::once_let_go(file, read).map_err(|error| ignore::Error::WithPath {
        path: file.to_path_buf(),
        err: Box::new(ignore::Error::Io(error)),
    })
}

fn exclude_file(dir: &Path) -> Result<Option<PathBuf>, ignore::Error> {
    let git = dir.join(GIT);
    if !git.is_file() {
        return Ok(Some(git.join("info/exclude")));
    }
    let line = first_line(&git)?;
    let Some(own) = line
        .as_deref()
        .and_then(|line| line.strip_prefix("gitdir: "))
    else {
        return Ok(None);
    };
    let own = dir.join(own);
    let common = own.join("commondir");
    if !common.is_file() {
        return Ok(None);
    }
    Ok(first_line(&common)?.map(|common| own.join(common).join("info/exclude")))
}

type Listing = Vec<Option<Listed>>;
type List<'a> = &'a (dyn Fn(&Folder) -> Option<Listed> + Sync);

fn in_parallel(folders: &[Folder], list: List<'_>) -> Listing {
    folders.par_iter().map(list).collect()
}

fn one_by_one(folders: &[Folder], list: List<'_>) -> Listing {
    folders.iter().map(list).collect()
}

struct Inside<'a> {
    walk: &'a Walk<'a>,
    real: Option<PathBuf>,
    start: &'a Path,
}

impl Inside<'_> {
    fn levels(
        &self,
        above: Option<Arc<Layer>>,
        each: fn(&[Folder], List<'_>) -> Listing,
    ) -> Vec<WalkEntry> {
        let mut levels = Vec::new();
        let mut walked = Vec::new();
        let mut folders = vec![Folder {
            path: self.walk.start.to_path_buf(),
            layer: above,
        }];
        while !folders.is_empty() {
            let is_start = levels.is_empty();
            let mut listing = each(&folders, &|folder| self.list(folder, is_start));
            let notable = listing.iter_mut().map(|listed| {
                let listed = listed.as_mut();
                listed.map(|listed| std::mem::take(&mut listed.notable))
            });
            let paths = folders.into_iter().map(|folder| folder.path);
            walked.extend(
                paths
                    .zip(notable)
                    .filter_map(|(path, notable)| Some((path, notable?))),
            );
            folders = listing
                .iter()
                .flatten()
                .flat_map(|listed| {
                    let folders = listed.entries.iter().filter(|entry| entry.is_dir);
                    folders.map(|folder| Folder {
                        path: folder.path.clone(),
                        layer: listed.layer.clone(),
                    })
                })
                .collect();
            levels.push(listing.into_iter());
        }
        if !self.walk.is_told_again() {
            crate::keep::walked(crate::keep::Walked {
                folders: walked,
                is_whole: self.walk.is_whole,
            });
        }
        in_order(levels)
    }

    fn leaves_out(&self, layer: Option<&Arc<Layer>>, path: &Path, found: &Found) -> bool {
        match self.verdict(layer, path, found) {
            Verdict::Kept => false,
            Verdict::Hidden => true,
            Verdict::Ignored(rule) => {
                if let Some(tell) = self.walk.ignored
                    && let Some(file) = rule.from()
                {
                    tell(path, found.kind.is_dir(), file);
                }
                true
            }
        }
    }

    fn verdict<'l>(
        &self,
        layer: Option<&'l Arc<Layer>>,
        path: &Path,
        found: &Found,
    ) -> Verdict<'l> {
        let is_dir = found.kind.is_dir();
        let path = path.strip_prefix("./").unwrap_or(path);
        let mut outside = None;
        for kind in 0..KINDS {
            let mut next = layer;
            while let Some(at) = next {
                next = at.up.as_ref();
                let Some(rules) = at.by_kind.get(kind).filter(|rules| !rules.is_empty()) else {
                    continue;
                };
                let matched = if at.above_start {
                    let Some(real) = &self.real else { continue };
                    let path = outside.get_or_insert_with(|| {
                        real.join(path.strip_prefix(self.start).unwrap_or(path))
                    });
                    rules.matched(path, is_dir)
                } else {
                    rules.matched(path, is_dir)
                };
                match matched {
                    Match::None => {}
                    Match::Ignore(rule) => return Verdict::Ignored(rule),
                    Match::Whitelist(_) => return Verdict::Kept,
                }
            }
        }
        if found.hidden {
            Verdict::Hidden
        } else {
            Verdict::Kept
        }
    }

    fn list(&self, folder: &Folder, is_start: bool) -> Option<Listed> {
        let dir = folder.path.as_path();
        let is_environment = || !is_start && is_virtualenv(dir);
        let names = match self.names(dir) {
            Ok(names) => names,
            Err(_) if is_environment() => {
                self.leave_out(dir);
                return None;
            }
            Err(error) if !is_start && crate::skipped::was_removed(dir, &error) => return None,
            Err(error) => {
                self.walk.report(dir, &error);
                Vec::new()
            }
        };
        if names
            .iter()
            .any(|found| found.name.eq_ignore_ascii_case(VIRTUALENV))
            && is_environment()
        {
            self.leave_out(dir);
            return None;
        }
        let has = |name: &str| names.iter().any(|found| found.name == name);
        if names
            .iter()
            .any(|found| crate::config::names_a_file(&found.name))
        {
            (self.walk.configured)(dir);
        }
        let layer = if [RASPIGNORE, DOT_IGNORE, GITIGNORE, GIT]
            .into_iter()
            .any(has)
        {
            let (layer, errors) = self.walk.layer(dir, has, folder.layer.clone(), false);
            let own = errors.iter().filter(|error| is_of_raspignore(error));
            for error in own.filter(|_| !self.walk.is_quiet()) {
                crate::skipped::walk_error(error);
            }
            layer
        } else {
            folder.layer.clone()
        };
        if self.walk.looks_at == Entries::ChosenFiles {
            names
                .iter()
                .filter(|found| found.kind.is_symlink())
                .map(|found| (dir.join(&found.name), found))
                .filter(|(path, found)| {
                    (self.walk.wants)(path) && !self.leaves_out(layer.as_ref(), path, found)
                })
                .for_each(|(path, _)| super::dashes::add_link(path));
        }
        let entries = names
            .iter()
            .filter(|found| {
                found.kind.is_dir() || !self.walk.is_quiet() && is_regular_file(found.kind)
            })
            .map(|found| (dir.join(&found.name), found))
            .filter(|(path, found)| {
                (self.walk.wants)(path)
                    && !self.leaves_out(layer.as_ref(), path, found)
                    && (!found.kind.is_dir() || (!(self.walk.passes_by)(path) && self.enters(path)))
            })
            .map(|(path, found)| WalkEntry {
                path,
                is_dir: found.kind.is_dir(),
            })
            .collect();
        let notable = names.iter().map(|found| found.name.as_os_str());
        let notable = notable.filter(|name| crate::keep::is_notable(name.as_encoded_bytes()));
        let notable = notable.filter_map(OsStr::to_str);
        Some(Listed {
            entries,
            notable: notable.map(str::to_owned).collect(),
            layer,
        })
    }

    fn enters(&self, folder: &Path) -> bool {
        let enters = (self.walk.enters)(folder);
        if !enters {
            self.leave_out(folder);
        }
        enters
    }

    fn leave_out(&self, folder: &Path) {
        if self.walk.looks_at == Entries::ChosenFiles {
            crate::left_out::add(folder);
            super::releases::add(folder);
        }
    }

    fn names(&self, dir: &Path) -> std::io::Result<Vec<Found>> {
        let mut names = Vec::new();
        for entry in rasp_write::once_let_go(dir, || std::fs::read_dir(dir))? {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    self.walk.report(dir, &error);
                    continue;
                }
            };
            let name = entry.file_name();
            if rasp_write::is_staged(&name) {
                rasp_write::forget(&entry.path());
                continue;
            }
            if name == ".git" {
                rasp_write::sweep(dir);
            }
            match entry.file_type() {
                Ok(kind) => names.push(Found {
                    kind,
                    hidden: self.walk.rules.hidden && is_hidden(&entry),
                    name,
                }),
                Err(error) => self.walk.report(&entry.path(), &error),
            }
        }
        if !self.walk.is_quiet() {
            names.sort_unstable_by(|a, b| order(&a.name).cmp(order(&b.name)));
        }
        Ok(names)
    }
}

fn in_order(mut levels: Vec<std::vec::IntoIter<Option<Listed>>>) -> Vec<WalkEntry> {
    let mut next_at = |depth: usize| {
        let listed = levels.get_mut(depth)?.next()??;
        Some(listed.entries.into_iter())
    };
    let mut open: Vec<_> = next_at(0).into_iter().collect();
    let mut all = Vec::new();
    while let Some(entries) = open.last_mut() {
        let Some(entry) = entries.next() else {
            drop(open.pop());
            continue;
        };
        if !entry.is_dir {
            all.push(entry);
        } else if let Some(inside) = next_at(open.len()) {
            all.push(entry);
            open.push(inside);
        }
    }
    all
}

fn order(name: &OsStr) -> &[u8] {
    name.as_encoded_bytes()
}

fn is_hidden(entry: &std::fs::DirEntry) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt as _;
        const HIDDEN: u32 = 2;
        if entry
            .metadata()
            .is_ok_and(|meta| meta.file_attributes() & HIDDEN != 0)
        {
            return true;
        }
    }
    entry.file_name().as_encoded_bytes().starts_with(b".")
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::super::{is_excluded_dir, is_pruned_name, walk_by};
    use super::*;

    const NAMES: &[&str] = &[
        "a",
        "b",
        "src",
        "build",
        "dist",
        "node_modules",
        "vendor",
        "target",
        ".hidden",
        ".github",
        "x.log",
        "y.txt",
        "a b.txt",
        "\u{e4}.log",
        "a.b",
        "Makefile",
    ];

    const PATTERNS: &[&str] = &[
        "*.log",
        "!*.log",
        "/a",
        "a/",
        "b",
        "!b",
        "/src/a",
        "src/*",
        "!src/y.txt",
        "**/b",
        "a/**",
        "/build/",
        "!/build/",
        "*.txt",
        "!y.txt",
        "# a comment",
        "",
        "[ab].*",
        "a b.txt",
        "!.hidden",
        "/*",
        "!/a",
        "**",
        "\u{e4}*",
        "  ",
        "[",
    ];

    struct Dice(u64);

    impl Dice {
        fn below(&mut self, limit: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            usize::try_from(self.0 >> 33).unwrap() % limit
        }

        fn pick(&mut self, from: &[&'static str]) -> &'static str {
            from[self.below(from.len())]
        }
    }

    fn grow(dice: &mut Dice, dir: &Path, depth: usize) {
        std::fs::create_dir_all(dir).unwrap();
        for file in [".gitignore", ".ignore", ".raspignore", ".git/info/exclude"] {
            if dice.below(4) > 0 {
                continue;
            }
            let lines: Vec<&str> = (0..=dice.below(4)).map(|_| dice.pick(PATTERNS)).collect();
            let file = dir.join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, lines.join("\n")).unwrap();
        }
        if depth > 0 && dice.below(15) == 0 {
            std::fs::write(dir.join(VIRTUALENV), "").unwrap();
            if dice.below(3) > 0 {
                std::fs::create_dir_all(dir.join("bin")).unwrap();
                std::fs::write(dir.join("bin/python"), "").unwrap();
            }
        }
        for _ in 0..dice.below(7) {
            let path = dir.join(dice.pick(NAMES));
            if path.exists() {
                continue;
            }
            if depth < 4 && dice.below(2) == 0 {
                grow(dice, &path, depth + 1);
            } else {
                std::fs::write(path, "").unwrap();
            }
        }
    }

    fn reference(
        start: &Path,
        within: &[PathBuf],
        rules: IgnoreRules,
        raspignore: bool,
        vendored: bool,
    ) -> Vec<(PathBuf, bool)> {
        let mut builder = ignore::WalkBuilder::new(start);
        if raspignore {
            _ = builder.add_custom_ignore_filename(".raspignore");
        }
        let (within, from) = (within.to_vec(), start.to_path_buf());
        let found = Mutex::new(Vec::new());
        let repository = repository_around(start);
        let beyond = start.ancestors().filter(|dir| is_beyond(repository, dir));
        let beyond: Vec<PathBuf> = beyond
            .flat_map(|dir| [dir.join(GITIGNORE), dir.join(GIT)])
            .filter(|path| path.exists())
            .collect();
        let away = |path: &Path| path.with_extension("away");
        for path in &beyond {
            std::fs::rename(path, away(path)).unwrap();
        }
        builder
            .hidden(rules.hidden)
            .ignore(rules.dot_ignore)
            .git_ignore(rules.git)
            .git_exclude(rules.git)
            .parents(rules.parents)
            .git_global(false)
            .require_git(false)
            .filter_entry(move |entry| {
                let path = entry.path();
                let in_scope = within.is_empty()
                    || within
                        .iter()
                        .any(|target| target.starts_with(path) || path.starts_with(target));
                let is_dir = entry.file_type().is_some_and(|kind| kind.is_dir());
                in_scope
                    && !(is_dir && (is_pruned_name(&from, path, vendored) || is_virtualenv(path)))
            })
            .build_parallel()
            .run(|| {
                Box::new(|entry| {
                    if let Ok(entry) = entry
                        && entry.depth() > 0
                        && let Some(kind) = entry.file_type()
                        && (kind.is_dir() || is_regular_file(kind))
                    {
                        found
                            .lock()
                            .unwrap()
                            .push((entry.into_path(), kind.is_dir()));
                    }
                    ignore::WalkState::Continue
                })
            });
        for path in &beyond {
            std::fs::rename(away(path), path).unwrap();
        }
        let mut found = found.into_inner().unwrap();
        found.sort();
        found
    }

    fn walked(
        start: &Path,
        within: &[PathBuf],
        rules: IgnoreRules,
        raspignore: bool,
        vendored: bool,
    ) -> Vec<(PathBuf, bool)> {
        walk_by(&[start.to_path_buf()], within, rules, raspignore, vendored)
            .into_iter()
            .map(|entry| (entry.path, entry.is_dir))
            .collect()
    }

    #[test]
    fn random_trees_are_walked_like_the_ignore_crate_walks_them() {
        let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
        let mut seen = 0;
        for round in 0..400 {
            let dir = tempfile::tempdir().unwrap();
            grow(&mut dice, dir.path(), 0);
            let every = reference(
                dir.path(),
                &[],
                IgnoreRules {
                    hidden: false,
                    dot_ignore: false,
                    git: false,
                    parents: false,
                },
                false,
                true,
            );
            let folders: Vec<PathBuf> = every
                .iter()
                .filter(|(_, is_dir)| *is_dir)
                .map(|(path, _)| path.clone())
                .collect();
            let mut starts = vec![dir.path().to_path_buf()];
            if !folders.is_empty() {
                starts.push(folders[dice.below(folders.len())].clone());
            }
            let within: Vec<PathBuf> = if every.is_empty() || round % 3 > 0 {
                Vec::new()
            } else {
                (0..2)
                    .map(|_| every[dice.below(every.len())].0.clone())
                    .collect()
            };
            let mut flag = || dice.below(3) > 0;
            let rules = IgnoreRules {
                hidden: !flag(),
                dot_ignore: flag(),
                git: flag(),
                parents: flag(),
            };
            let (raspignore, vendored) = (flag(), !flag());
            for start in &starts {
                let wanted = reference(start, &within, rules, raspignore, vendored);
                seen += wanted.len();
                assert_eq!(
                    walked(start, &within, rules, raspignore, vendored),
                    wanted,
                    "round {round}, {}, {rules:?}, {within:?}",
                    start.display()
                );
            }
        }
        assert!(seen > 2000, "only {seen} entries were compared");
    }

    #[test]
    fn a_virtual_environment_is_left_out_wherever_it_is() {
        let dir = tempfile::tempdir().unwrap();
        for inside in ["env/lib", "deep/env/lib"] {
            std::fs::create_dir_all(dir.path().join(inside)).unwrap();
            std::fs::write(dir.path().join(inside).join("a.py"), "").unwrap();
        }
        std::fs::write(dir.path().join("env").join(VIRTUALENV), "").unwrap();
        std::fs::write(dir.path().join("deep/env").join(VIRTUALENV), "").unwrap();
        for part in ["env/bin/python", "deep/env/Scripts/python.exe"] {
            let part = dir.path().join(part);
            std::fs::create_dir_all(part.parent().unwrap()).unwrap();
            std::fs::write(part, "").unwrap();
        }
        std::fs::write(dir.path().join("kept.py"), "").unwrap();
        let rules = IgnoreRules {
            hidden: false,
            dot_ignore: true,
            git: true,
            parents: true,
        };
        let found = walked(dir.path(), &[], rules, true, false);
        let wanted = [("deep", true), ("kept.py", false)];
        assert_eq!(
            found,
            wanted.map(|(name, is_dir)| (dir.path().join(name), is_dir))
        );
        assert!(is_excluded_dir(dir.path(), &dir.path().join("env")));
        let inside = walked(&dir.path().join("env"), &[], rules, true, false);
        assert!(
            inside.contains(&(dir.path().join("env/lib/a.py"), false)),
            "a virtual environment named on the command line is walked"
        );
    }

    #[test]
    fn a_folder_removed_during_the_walk_is_passed_over() {
        let dir = tempfile::tempdir().unwrap();
        for folder in ["gone", "kept"] {
            std::fs::create_dir_all(dir.path().join(folder)).unwrap();
            std::fs::write(dir.path().join(folder).join("a.py"), "").unwrap();
        }
        let walk = Walk {
            start: dir.path(),
            rules: IgnoreRules {
                hidden: false,
                dot_ignore: true,
                git: true,
                parents: false,
            },
            is_whole: true,
            looks_at: Entries::ChosenFiles,
            raspignore: true,
            enters: &|folder| {
                if folder.ends_with("gone") {
                    std::fs::remove_dir_all(folder).unwrap();
                }
                true
            },
            passes_by: &|_| false,
            wants: &|_| true,
            configured: &|_| {},
            ignored: None,
        };
        let found: Vec<PathBuf> = walk.run().into_iter().map(|entry| entry.path).collect();
        let wanted = ["kept", "kept/a.py"].map(|path| dir.path().join(path));
        assert_eq!(found, wanted);
    }

    #[test]
    fn each_part_of_a_virtual_environment_marks_it() {
        const PARTS: &[&str] = &[
            "bin/python",
            "bin/python3",
            "bin/python.exe",
            "bin/activate",
            "Scripts/python.exe",
            "Scripts/activate",
            "Lib/site-packages",
            "lib/python3.13/site-packages",
        ];
        let dir = tempfile::tempdir().unwrap();
        let env = |name: &str| {
            let env = dir.path().join(name);
            std::fs::create_dir_all(&env).unwrap();
            std::fs::write(env.join(VIRTUALENV), "home = /usr/bin\n").unwrap();
            env
        };
        assert!(!is_virtualenv(&env("bare")));
        for (at, part) in PARTS.iter().enumerate() {
            let env = env(&format!("env{at}"));
            std::fs::create_dir_all(env.join(part)).unwrap();
            assert!(is_virtualenv(&env), "{part}");
            std::fs::remove_file(env.join(VIRTUALENV)).unwrap();
            assert!(!is_virtualenv(&env), "{part} without {VIRTUALENV}");
        }
        #[cfg(unix)]
        {
            let env = env("moved");
            std::fs::create_dir_all(env.join("bin")).unwrap();
            std::os::unix::fs::symlink("/no/such/python3", env.join("bin/python")).unwrap();
            assert!(is_virtualenv(&env), "the interpreter link leads nowhere");
        }
    }

    const EVERY_RULE: IgnoreRules = IgnoreRules {
        hidden: false,
        dot_ignore: true,
        git: true,
        parents: true,
    };

    #[test]
    fn the_exclude_file_of_a_worktree_is_the_one_of_its_repository() {
        let dir = tempfile::tempdir().unwrap();
        let own = dir.path().join("main/.git/worktrees/tree");
        std::fs::create_dir_all(dir.path().join("main/.git/info")).unwrap();
        std::fs::create_dir_all(&own).unwrap();
        std::fs::create_dir_all(dir.path().join("tree/part")).unwrap();
        std::fs::write(dir.path().join("main/.git/info/exclude"), "x.log\n").unwrap();
        for name in ["tree/x.log", "tree/part/x.log", "tree/part/y.txt"] {
            std::fs::write(dir.path().join(name), "").unwrap();
        }
        let part = dir.path().join("tree/part");
        let names = |start: &Path| {
            let found = walked(start, &[], EVERY_RULE, true, false);
            let files = found.into_iter().filter(|(_, is_dir)| !is_dir);
            files
                .map(|(path, _)| path.file_name().unwrap().to_str().unwrap().to_owned())
                .filter(|name| !name.starts_with('.'))
                .collect::<Vec<_>>()
        };
        for gitdir in [own.to_str().unwrap(), "../main/.git/worktrees/tree"] {
            std::fs::write(dir.path().join("tree/.git"), format!("gitdir: {gitdir}\n")).unwrap();
            std::fs::write(own.join("commondir"), "../..\n").unwrap();
            assert_eq!(names(&dir.path().join("tree")), ["y.txt"], "{gitdir}");
            assert_eq!(names(&part), ["y.txt"], "{gitdir}");
            std::fs::remove_file(own.join("commondir")).unwrap();
            assert_eq!(names(&part), ["x.log", "y.txt"], "{gitdir}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_very_deep_tree_is_walked_without_running_out_of_stack() {
        const DEPTH: usize = 1800;
        let dir = tempfile::tempdir().unwrap();
        let mut path = dir.path().to_path_buf();
        for _ in 0..DEPTH {
            std::fs::create_dir_all(path.join("e")).unwrap();
            path.push("d");
            std::fs::create_dir_all(&path).unwrap();
        }
        std::fs::write(path.join("last.txt"), "").unwrap();
        let found = walked(dir.path(), &[], EVERY_RULE, true, false);
        let status = std::process::Command::new("rm")
            .arg("-rf")
            .arg(dir.path().join("d"))
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(found.len(), 2 * DEPTH + 1);
        assert!(found.contains(&(path.join("last.txt"), false)));
    }

    #[cfg(unix)]
    #[test]
    fn a_start_that_is_neither_file_nor_folder_holds_nothing() {
        let found = walked(Path::new("/dev/null"), &[], EVERY_RULE, true, false);
        assert_eq!(found, []);
    }

    #[cfg(unix)]
    #[test]
    fn links_are_not_followed_below_the_start() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("real/inner")).unwrap();
        std::fs::write(dir.path().join("real/inner/a.py"), "").unwrap();
        std::os::unix::fs::symlink("real", dir.path().join("link")).unwrap();
        std::os::unix::fs::symlink("gone", dir.path().join("broken")).unwrap();
        std::os::unix::fs::symlink("real/inner/a.py", dir.path().join("a.py")).unwrap();
        let rules = IgnoreRules {
            hidden: false,
            dot_ignore: true,
            git: true,
            parents: true,
        };
        for start in [dir.path().to_path_buf(), dir.path().join("link")] {
            let wanted = reference(&start, &[], rules, true, false);
            assert_ne!(wanted, []);
            assert_eq!(walked(&start, &[], rules, true, false), wanted);
        }
    }
}
