use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, mpsc};

use ignore::{DirEntry, WalkBuilder, WalkState};

use crate::canonical::Canonical;
use crate::{engine, oxlint, python, skipped, tools};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    File,
    Unknown,
}

#[derive(Debug)]
pub(crate) struct Walked {
    path: PathBuf,
    kind: Kind,
}

impl Walked {
    pub(crate) const fn unknown(path: PathBuf) -> Self {
        Self {
            path,
            kind: Kind::Unknown,
        }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn is_file(&self) -> bool {
        self.kind == Kind::File || self.path.is_file()
    }

    pub(crate) fn real(&self, canonical: &mut Canonical) -> PathBuf {
        let real = match self.kind {
            Kind::File => canonical.entry(&self.path),
            Kind::Unknown => canonical.path(&self.path),
        };
        real.unwrap_or_else(|_| self.path.clone())
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Languages {
    pub(crate) python: bool,
    pub(crate) scripts: bool,
}

impl Languages {
    pub(crate) fn of(path: &Path) -> Self {
        Self {
            python: python::is_python(path),
            scripts: oxlint::is_lintable(path),
        }
    }

    pub(crate) const fn with(self, other: Self) -> Self {
        Self {
            python: self.python || other.python,
            scripts: self.scripts || other.scripts,
        }
    }

    const fn any(self) -> bool {
        self.python || self.scripts
    }

    const fn all(self) -> bool {
        self.python && self.scripts
    }

    fn walk(targets: &[PathBuf]) -> Self {
        let mut found = Self::default();
        for path in tools::paths(targets, |_| {}) {
            found = found.with(Self::of(&path));
            if found.all() {
                break;
            }
        }
        found
    }
}

#[derive(Debug, Default)]
pub(crate) struct Tree {
    files: Vec<Walked>,
    shown: Languages,
    is_certain: bool,
}

enum What {
    LeftOut,
    Folder,
    File(Kind),
}

struct Seen {
    path: PathBuf,
    is_root: bool,
    is_hidden: bool,
    what: What,
}

impl Seen {
    fn of(entry: &DirEntry) -> Self {
        let file_type = entry.file_type();
        Self {
            path: entry.path().to_path_buf(),
            is_root: entry.depth() == 0,
            is_hidden: entry.depth() > 0 && is_hidden(entry),
            what: if file_type.is_some_and(|kind| kind.is_dir()) {
                What::Folder
            } else if file_type.is_some_and(engine::is_regular_file) {
                What::File(Kind::File)
            } else {
                What::File(Kind::Unknown)
            },
        }
    }

    fn left_out(entry: &DirEntry) -> Self {
        Self {
            what: What::LeftOut,
            ..Self::of(entry)
        }
    }
}

#[derive(Default)]
struct Entered {
    folder: PathBuf,
    is_locked: bool,
}

impl Entered {
    fn check(&mut self, seen: &mut Seen) -> Option<ignore::Error> {
        let What::File(kind) = &mut seen.what else {
            return None;
        };
        let folder = seen.path.parent()?;
        let mut denied = None;
        if self.folder != folder {
            folder.clone_into(&mut self.folder);
            denied = seen
                .path
                .symlink_metadata()
                .err()
                .filter(|error| error.kind() == ErrorKind::PermissionDenied);
            self.is_locked = denied.is_some();
        }
        if self.is_locked {
            *kind = Kind::Unknown;
        }
        denied.map(|error| ignore::Error::WithPath {
            path: self.folder.clone(),
            err: Box::new(ignore::Error::Io(error)),
        })
    }
}

#[cfg(windows)]
fn is_hidden(entry: &DirEntry) -> bool {
    use std::os::windows::fs::MetadataExt as _;
    const HIDDEN: u32 = 2;
    starts_with_dot(entry)
        || entry
            .metadata()
            .is_ok_and(|meta| meta.file_attributes() & HIDDEN != 0)
}

#[cfg(not(windows))]
fn is_hidden(entry: &DirEntry) -> bool {
    starts_with_dot(entry)
}

fn starts_with_dot(entry: &DirEntry) -> bool {
    entry.file_name().as_encoded_bytes().starts_with(b".")
}

impl Tree {
    fn walk(targets: &[PathBuf], vendored: bool) -> Self {
        let mut tree = Self {
            is_certain: true,
            ..Self::default()
        };
        let mut dirs = Vec::new();
        for path in targets {
            let Ok(found) = path.symlink_metadata() else {
                continue;
            };
            let kind = if found.is_file() {
                Kind::File
            } else if path.is_file() {
                Kind::Unknown
            } else {
                if path.exists() {
                    dirs.push(path.clone());
                }
                continue;
            };
            tree.shown = tree.shown.with(Languages::of(path));
            tree.files.push(Walked {
                path: path.clone(),
                kind,
            });
        }
        tree.enter(&dirs, vendored);
        tree
    }

    fn enter(&mut self, dirs: &[PathBuf], vendored: bool) {
        let Some((first, rest)) = dirs.split_first() else {
            return;
        };
        let mut builder = WalkBuilder::new(first);
        for dir in rest {
            _ = builder.add(dir);
        }
        let (send, receive) = mpsc::channel();
        let left_out = send.clone();
        _ = builder.hidden(false).filter_entry(move |entry| {
            if entry.file_name() == ".git" {
                return false;
            }
            let is_left_out = !vendored
                && entry.depth() > 0
                && entry.file_type().is_some_and(|kind| kind.is_dir())
                && engine::is_vendored(entry.path());
            !is_left_out || left_out.send(Ok(Seen::left_out(entry))).is_err()
        });
        builder.build_parallel().run(|| {
            let send = send.clone();
            let mut folder = Entered::default();
            Box::new(move |entry| {
                let mut seen = entry.map(|entry| Seen::of(&entry));
                if let Ok(seen) = &mut seen
                    && let Some(error) = folder.check(seen)
                    && send.send(Err(error)).is_err()
                {
                    return WalkState::Quit;
                }
                match send.send(seen) {
                    Ok(()) => WalkState::Continue,
                    Err(_) => WalkState::Quit,
                }
            })
        });
        drop(send);
        drop(builder);
        self.keep(receive.into_iter().collect());
    }

    fn keep(&mut self, seen: Vec<Result<Seen, ignore::Error>>) {
        let mut errors = Vec::new();
        let mut roots = HashSet::new();
        let mut hidden = HashSet::new();
        let mut code = Vec::new();
        let mut left_out = Vec::new();
        for entry in seen {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    errors.push((error.to_string(), error));
                    continue;
                }
            };
            if entry.is_root {
                _ = roots.insert(entry.path.clone());
            }
            if entry.is_hidden {
                _ = hidden.insert(entry.path.clone());
            }
            let languages = Languages::of(&entry.path);
            if languages.any() {
                code.push((entry.path.clone(), languages));
            }
            match entry.what {
                What::LeftOut => left_out.push(entry.path),
                What::Folder => {}
                What::File(kind) => self.files.push(Walked {
                    path: entry.path,
                    kind,
                }),
            }
        }
        errors.sort_by(|(a, _), (b, _)| a.cmp(b));
        for (_, error) in &errors {
            skipped::walk_error(error);
        }
        let mut all = self.shown;
        for (path, languages) in code {
            all = all.with(languages);
            if self.shown.with(languages) != self.shown && is_shown(&path, &roots, &hidden) {
                self.shown = self.shown.with(languages);
            }
        }
        self.is_certain &= all == self.shown;
        if self.is_certain && !self.shown.all() {
            self.is_certain = left_out.iter().all(|path| is_shown(path, &roots, &hidden));
            if self.is_certain && !left_out.is_empty() {
                self.shown = self.shown.with(Languages::walk(&left_out));
            }
        }
    }

    pub(crate) fn files(&self) -> &[Walked] {
        &self.files
    }
}

fn is_shown(path: &Path, roots: &HashSet<PathBuf>, hidden: &HashSet<PathBuf>) -> bool {
    path.ancestors()
        .take_while(|at| !roots.contains(*at))
        .all(|at| !hidden.contains(at))
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Trees {
    vendored: bool,
    known: Arc<Mutex<HashMap<Vec<PathBuf>, Known>>>,
}

#[derive(Debug, Clone)]
struct Known {
    tree: Arc<Tree>,
    languages: Option<Languages>,
}

impl Trees {
    pub(crate) fn new(vendored: bool) -> Self {
        Self {
            vendored,
            known: Arc::default(),
        }
    }

    fn known(&self, targets: &[PathBuf]) -> Known {
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(found) = known.get(targets) {
            return found.clone();
        }
        let tree = Tree::walk(targets, self.vendored);
        let found = Known {
            languages: (tree.is_certain || tree.shown.all()).then_some(tree.shown),
            tree: Arc::new(tree),
        };
        drop(known.insert(targets.to_vec(), found.clone()));
        found
    }

    pub(crate) fn tree(&self, targets: &[PathBuf]) -> Arc<Tree> {
        self.known(targets).tree
    }

    pub(crate) fn languages(&self, targets: &[PathBuf]) -> Languages {
        if let Some(languages) = self.known(targets).languages {
            return languages;
        }
        let languages = Languages::walk(targets);
        if let Some(found) = self
            .known
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_mut(targets)
        {
            found.languages = Some(languages);
        }
        languages
    }
}

#[cfg(test)]
#[cfg(all(feature = "js", feature = "python"))]
mod tests {
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    use super::{Languages, Trees};
    use crate::canonical::Canonical;
    use crate::{engine, tools};

    fn tree(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap().join("the project");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        for (path, text) in files {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        (dir, root)
    }

    fn walked_alone(targets: &[PathBuf], vendored: bool) -> BTreeSet<PathBuf> {
        tools::paths(targets, move |builder| {
            _ = builder.hidden(false).filter_entry(move |entry| {
                entry.file_name() != ".git"
                    && (vendored
                        || entry.depth() == 0
                        || !entry.path().is_dir()
                        || !engine::is_vendored(entry.path()))
            });
        })
        .filter(|path| path.is_file())
        .collect()
    }

    fn assert_same(targets: &[PathBuf]) {
        let shown = tools::paths(targets, |_| {})
            .map(|path| Languages::of(&path))
            .fold(Languages::default(), Languages::with);
        for vendored in [false, true] {
            let trees = Trees::new(vendored);
            assert_eq!(trees.languages(targets), shown, "{targets:?} {vendored}");
            assert_eq!(trees.languages(targets), shown, "{targets:?} again");
            let tree = trees.tree(targets);
            let files: BTreeSet<PathBuf> = tree
                .files()
                .iter()
                .filter(|file| file.is_file())
                .map(|file| file.path().to_path_buf())
                .collect();
            assert_eq!(files, walked_alone(targets, vendored), "{vendored}");
            let mut canonical = Canonical::default();
            for file in tree.files().iter().filter(|file| file.is_file()) {
                assert_eq!(
                    file.real(&mut canonical),
                    file.path().canonicalize().unwrap(),
                    "{targets:?}"
                );
            }
        }
    }

    #[test]
    fn one_walk_finds_what_a_walk_of_each_kind_finds() {
        let trees: [&[(&str, &str)]; 17] = [
            &[],
            &[("a.ts", ""), ("b/c.ts", ""), ("b/d.sh", "")],
            &[("a.ts", ""), ("b/c.py", "")],
            &[("a.ts", ""), (".hidden/c.py", "")],
            &[(".a.py", ""), ("b/.c.js", "")],
            &[("a.ts", ""), (".b.py", ""), (".gitignore", "!.b.py\n")],
            &[
                ("vendor/a.py", ""),
                ("b/third_party/c.js", ""),
                ("d.md", ""),
            ],
            &[("vendor/a.py", ""), ("b.py", ""), ("c.js", "")],
            &[("vendor/a.md", ""), ("b/vendor/c.js", ""), ("d.py", "")],
            &[("b/.c/vendor/a.py", ""), ("vendor/.d.py", ""), ("d.js", "")],
            &[
                ("vendor/a.py", ""),
                ("b.js", ""),
                (".gitignore", "vendor/*.py\n"),
            ],
            &[
                ("vendor/.a.py", ""),
                ("b.js", ""),
                ("vendor/.gitignore", "!.a.py\n"),
            ],
            &[
                ("external/vendor/a.py", ""),
                ("b.js", ""),
                (".ignore", "/external/vendor\n"),
            ],
            &[("out/a.py", ""), ("b.ts", ""), (".gitignore", "out/\n")],
            &[
                (".c/vendor/a.py", ""),
                ("b.ts", ""),
                (".gitignore", "!.c\n"),
            ],
            &[("next.js/readme.md", ""), ("m.py/readme.md", "")],
            &[("a \u{e9}/b c.ts", ""), ("a \u{e9}/.x/b c.py", "")],
        ];
        for files in trees {
            let (_dir, root) = tree(files);
            let mut targets: Vec<PathBuf> = files.iter().map(|(path, _)| root.join(path)).collect();
            assert_same(&targets);
            assert_same(std::slice::from_ref(&root));
            targets.push(root.clone());
            targets.extend(files.iter().map(|(path, _)| {
                let path = root.join(path);
                path.parent()
                    .map_or_else(|| path.clone(), Path::to_path_buf)
            }));
            assert_same(&targets);
        }
    }

    #[cfg(unix)]
    #[test]
    fn links_are_followed_like_before() {
        use std::os::unix::fs::symlink;
        let (_dir, root) = tree(&[("real/a.ts", ""), ("b.py", "")]);
        symlink(root.join("real/a.ts"), root.join("link.ts")).unwrap();
        symlink(root.join("real"), root.join("folder")).unwrap();
        symlink(root.join("gone.ts"), root.join("broken.ts")).unwrap();
        symlink(&root, root.join("loop")).unwrap();
        assert_same(std::slice::from_ref(&root));
        assert_same(&[root.join("folder"), root.join("link.ts")]);
    }
}
