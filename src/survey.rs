use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use ignore::{DirEntry, WalkState};

use crate::{engine, oxlint, python, tools};

#[derive(Debug)]
pub(crate) struct Entry {
    path: PathBuf,
    regular: bool,
    depth: usize,
}

impl Entry {
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn is_file(&self) -> bool {
        self.regular || self.path.is_file()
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Languages {
    pub(crate) python: bool,
    pub(crate) scripts: bool,
}

#[derive(Debug)]
pub(crate) struct Survey {
    files: Vec<Entry>,
    skipped_vendored: bool,
}

#[derive(Default)]
struct Seen {
    files: Vec<Entry>,
    errors: Vec<ignore::Error>,
}

struct Visitor<'a> {
    seen: Seen,
    all: &'a Mutex<Seen>,
}

impl ignore::ParallelVisitor for Visitor<'_> {
    fn visit(&mut self, entry: Result<DirEntry, ignore::Error>) -> WalkState {
        match entry {
            Ok(entry) => {
                let kind = entry.file_type();
                if !kind.is_some_and(|kind| kind.is_dir()) {
                    self.seen.files.push(Entry {
                        regular: kind.is_some_and(engine::is_regular_file),
                        depth: entry.depth(),
                        path: entry.into_path(),
                    });
                }
            }
            Err(error) => self.seen.errors.push(error),
        }
        WalkState::Continue
    }
}

impl Drop for Visitor<'_> {
    fn drop(&mut self) {
        let mut all = self.all.lock().unwrap_or_else(PoisonError::into_inner);
        all.files.append(&mut self.seen.files);
        all.errors.append(&mut self.seen.errors);
    }
}

struct Visitors<'a>(&'a Mutex<Seen>);

impl<'a> ignore::ParallelVisitorBuilder<'a> for Visitors<'a> {
    fn build(&mut self) -> Box<dyn ignore::ParallelVisitor + 'a> {
        Box::new(Visitor {
            seen: Seen::default(),
            all: self.0,
        })
    }
}

fn walk(dirs: &[PathBuf], vendored: bool) -> (Seen, bool) {
    let all = Mutex::new(Seen::default());
    let skipped = Arc::new(AtomicBool::new(false));
    if let Some(mut builder) = tools::walk_builder(dirs) {
        let left_out = Arc::clone(&skipped);
        _ = builder.hidden(false).filter_entry(move |entry| {
            if entry.file_name() == ".git" {
                return false;
            }
            let out = !vendored
                && entry.depth() > 0
                && entry.file_type().is_some_and(|kind| kind.is_dir())
                && engine::is_vendored(entry.path());
            if out {
                left_out.store(true, Ordering::Relaxed);
            }
            !out
        });
        builder.build_parallel().visit(&mut Visitors(&all));
    }
    let seen = all.into_inner().unwrap_or_else(PoisonError::into_inner);
    (seen, skipped.load(Ordering::Relaxed))
}

impl Survey {
    fn take(targets: &[PathBuf], vendored: bool) -> Self {
        let (named, dirs): (Vec<PathBuf>, Vec<PathBuf>) =
            targets.iter().cloned().partition(|target| target.is_file());
        let (mut seen, skipped_vendored) = walk(&dirs, vendored);
        seen.errors.sort_by_cached_key(ToString::to_string);
        for error in &seen.errors {
            crate::skipped::walk_error(error);
        }
        seen.files.extend(named.into_iter().map(|path| Entry {
            path,
            regular: true,
            depth: 0,
        }));
        seen.files.sort_unstable_by(|a, b| a.path.cmp(&b.path));
        Self {
            files: seen.files,
            skipped_vendored,
        }
    }

    pub(crate) fn files(&self) -> &[Entry] {
        &self.files
    }

    pub(crate) fn languages(&self) -> Option<Languages> {
        let holds = |wanted: fn(&Path) -> bool| {
            let mut candidates = self
                .files
                .iter()
                .filter(|entry| wanted(&entry.path))
                .peekable();
            if candidates.peek().is_none() && !self.skipped_vendored {
                return Some(false);
            }
            candidates.any(Entry::surely_visible).then_some(true)
        };
        Some(Languages {
            python: holds(python::is_python)?,
            scripts: holds(oxlint::is_lintable)?,
        })
    }
}

type Taken = (Vec<PathBuf>, bool, Arc<Survey>);

#[derive(Debug, Clone, Default)]
pub(crate) struct Surveys(Arc<Mutex<Vec<Taken>>>);

impl Surveys {
    pub(crate) fn of(&self, targets: &[PathBuf], vendored: bool) -> Arc<Survey> {
        let mut taken = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, _, survey)) = taken
            .iter()
            .find(|(of, with, _)| of == targets && *with == vendored)
        {
            return Arc::clone(survey);
        }
        let survey = Arc::new(Survey::take(targets, vendored));
        taken.push((targets.to_vec(), vendored, Arc::clone(&survey)));
        survey
    }
}
