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
    named_dirs: Vec<Entry>,
    skipped_vendored: bool,
}

#[derive(Default)]
struct Seen {
    files: Vec<Entry>,
    named_dirs: Vec<Entry>,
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
                let found = Entry {
                    regular: kind.is_some_and(engine::is_regular_file),
                    depth: entry.depth(),
                    path: entry.into_path(),
                };
                if !kind.is_some_and(|kind| kind.is_dir()) {
                    self.seen.files.push(found);
                } else if python::is_python(&found.path)
                    || oxlint::is_lintable(&found.path)
                    || engine::has_vendored_name(&found.path)
                {
                    self.seen.named_dirs.push(found);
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
        all.named_dirs.append(&mut self.seen.named_dirs);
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
            named_dirs: seen.named_dirs,
            skipped_vendored,
        }
    }

    pub(crate) fn files(&self) -> &[Entry] {
        &self.files
    }

    pub(crate) fn named_dirs(&self) -> &[Entry] {
        &self.named_dirs
    }

    pub(crate) fn languages(&self) -> Option<Languages> {
        let holds = |wanted: fn(&Path) -> bool| {
            let mut candidates = self
                .files
                .iter()
                .chain(&self.named_dirs)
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

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{Survey, Surveys};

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
        Survey::take(targets, vendored)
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

    #[cfg(all(feature = "python", feature = "js"))]
    #[test]
    fn languages_are_only_answered_when_the_survey_can_know() {
        use super::Languages;
        let of = |files: &[(&str, &str)], vendored| {
            let dir = tree(files);
            Survey::take(&[dir.path().to_path_buf()], vendored).languages()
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
