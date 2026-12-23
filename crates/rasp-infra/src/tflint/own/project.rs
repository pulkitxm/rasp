use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use crate::Error;
use crate::limit;
use crate::tflint::Report as LintReport;
use crate::tflint::module::{Module, Store, normal};
use crate::tflint::pool::Pool;

const PIPELINES: &[&str] = &[".buildkite", ".circleci", ".github", ".gitlab"];
const MAX_FILE: u64 = 1 << 22;

type Kept<T> = Mutex<Option<Arc<T>>>;
type Names = HashSet<String>;

#[derive(Debug, Default)]
pub(super) struct Facts {
    called: HashSet<PathBuf>,
    linked: HashSet<PathBuf>,
}

#[derive(Debug)]
pub struct Project {
    root: PathBuf,
    facts: Kept<Facts>,
    locals: Kept<Names>,
    declared: Mutex<HashMap<PathBuf, Option<Arc<Names>>>>,
}

fn ends(name: &str, all: &[&str]) -> bool {
    all.iter().any(|end| name.ends_with(end))
}

pub(super) fn is_module_file(name: &str) -> bool {
    ends(name, &[".tf", ".tf.json"])
}

fn is_test(name: &str) -> bool {
    ends(name, &[".tftest.hcl", ".tftest.json"])
}

fn is_beside(name: &str) -> bool {
    let is_generated = name.contains(".tf.") && !name.ends_with(".tf.json");
    is_generated || is_test(name) || ends(name, &[".tofu", ".tofu.json", ".hcl"])
}

pub(super) fn read(path: &Path) -> String {
    let is_small = path
        .metadata()
        .is_ok_and(|data| data.is_file() && data.len() <= MAX_FILE);
    if !is_small {
        return String::new();
    }
    std::fs::read(path).map_or_default(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

pub(super) fn walk(root: &Path, mut meet: impl FnMut(&Path, &str, bool)) -> bool {
    let mut waiting = vec![PathBuf::new()];
    while let Some(dir) = waiting.pop() {
        limit::at(&crate::tflint::slashed(&dir));
        for entry in std::fs::read_dir(root.join(&dir))
            .into_iter()
            .flatten()
            .flatten()
        {
            if limit::step() {
                return false;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !kind.is_dir() {
                meet(&dir, &name, kind.is_symlink());
            } else if (!name.starts_with('.') || PIPELINES.contains(&&*name))
                && name != "node_modules"
            {
                waiting.push(dir.join(&*name));
            }
        }
        if limit::look() {
            return false;
        }
    }
    true
}

pub(super) fn sources(text: &str) -> impl Iterator<Item = &str> {
    text.match_indices("source").filter_map(|(at, word)| {
        _ = limit::step();
        let rest = text.get(at + word.len()..)?;
        let rest = rest.strip_prefix('"').unwrap_or(rest).trim_start();
        let rest = rest.strip_prefix(['=', ':'])?.trim_start();
        let (source, _) = rest.strip_prefix('"')?.split_once('"')?;
        let line = text.get(..at)?.rsplit('\n').next()?.trim_start();
        (!line.starts_with('#') && !line.starts_with("//")).then_some(source)
    })
}

#[derive(Debug, Clone)]
pub(super) enum Target {
    Here(PathBuf),
    There(PathBuf),
}

pub(super) fn target(dir: &Path, source: &str) -> Option<Target> {
    if source.starts_with("./") || source.starts_with("../") {
        return Some(Target::Here(normal(&dir.join(source))));
    }
    let source = source.split_once("://").map_or(source, |(_, rest)| rest);
    let (_, tail) = source.split_once("//")?;
    let tail = tail.split('?').next()?.trim_matches('/');
    (!tail.is_empty()).then(|| Target::There(normal(Path::new(tail))))
}

const EXAMPLES: &[&str] = &[
    "example", "examples", "fixture", "fixtures", "sample", "samples", "test", "testdata", "tests",
];

fn has_part(dir: &Path, wanted: impl Fn(&str) -> bool) -> bool {
    dir.components()
        .any(|part| wanted(&part.as_os_str().to_string_lossy()))
}

pub(super) fn is_example(dir: &Path) -> bool {
    has_part(dir, |name| {
        EXAMPLES.contains(&name) || name.ends_with("-fixture") || name.ends_with("-fixtures")
    })
}

pub(super) fn is_below_modules(dir: &Path) -> bool {
    let above = dir.parent().unwrap_or(dir);
    has_part(above, |name| name == "modules") && !is_example(dir)
}

fn words_after<'t>(text: &'t str, start: &'t str) -> impl Iterator<Item = &'t str> {
    text.match_indices(start).filter_map(|(at, word)| {
        _ = limit::step();
        let rest = text.get(at + word.len()..)?;
        let end = rest
            .find(|c: char| !c.is_alphanumeric() && !matches!(c, '_' | '-'))
            .unwrap_or(rest.len());
        rest.get(..end)
    })
}

fn assigned(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter_map(|line| {
        _ = limit::step();
        let (name, _) = line.split_once(['=', ':'])?;
        Some(name.trim_matches(|c: char| c.is_whitespace() || c == '"'))
    })
}

fn kept<T>(place: &Kept<T>, make: impl FnOnce() -> Option<T>) -> Option<Arc<T>> {
    let mut place = place.lock().unwrap_or_else(PoisonError::into_inner);
    if place.is_none() {
        *place = make().map(Arc::new);
    }
    place.clone()
}

impl Project {
    #[must_use]
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            facts: Mutex::default(),
            locals: Mutex::default(),
            declared: Mutex::default(),
        }
    }

    pub(in crate::tflint) fn root(&self) -> &Path {
        &self.root
    }

    pub fn lint(
        &self,
        modules: &[PathBuf],
        config: Option<(&Path, &str)>,
    ) -> Result<LintReport, Error> {
        crate::tflint::lint_in(self, modules, config)
    }

    #[must_use]
    pub fn folders(&self) -> Vec<PathBuf> {
        let mut folders = BTreeSet::new();
        walk(&self.root, |dir, name, _| {
            let is_hidden = has_part(dir, |part| part.starts_with('.'));
            if is_module_file(name) && !is_hidden {
                _ = folders.insert(dir.to_path_buf());
            }
        });
        folders.into_iter().collect()
    }

    pub(super) fn real(&self, dir: &Path) -> PathBuf {
        let path = self.root.join(dir);
        path.canonicalize().unwrap_or(path)
    }

    fn facts(&self) -> Option<Arc<Facts>> {
        kept(&self.facts, || {
            let mut called = HashSet::new();
            let mut linked = HashSet::new();
            let is_done = walk(&self.root, |dir, name, is_link| {
                if !is_module_file(name) && !is_test(name) {
                    return;
                }
                let path = self.root.join(dir).join(name);
                if is_link
                    && let Ok(real) = path.canonicalize()
                    && let Some(folder) = real.parent()
                {
                    _ = linked.insert(folder.to_path_buf());
                }
                let base = match dir.parent() {
                    Some(parent) if is_test(name) && dir.ends_with("tests") => parent,
                    _ => dir,
                };
                let text = read(&path);
                called.extend(
                    sources(&text).filter_map(|source| match target(base, source)? {
                        Target::Here(dir) => Some(dir),
                        Target::There(_) => None,
                    }),
                );
            });
            is_done.then(|| Facts {
                called: called.iter().map(|dir| self.real(dir)).collect(),
                linked,
            })
        })
    }

    pub(super) fn is_called(&self, dir: &Path) -> bool {
        self.facts()
            .is_some_and(|facts| facts.called.contains(&self.real(dir)))
    }

    pub(super) fn is_linked(&self, dir: &Path) -> bool {
        self.facts()
            .is_none_or(|facts| facts.linked.contains(&self.real(dir)))
    }

    pub(super) fn is_shared(&self, dir: &Path, path: &str) -> bool {
        self.root.join(path).is_symlink() || self.is_linked(dir)
    }

    pub(super) fn names_local(&self, name: &str) -> bool {
        let locals = kept(&self.locals, || {
            let mut beside = Names::new();
            let mut folders: BTreeMap<PathBuf, (Names, Names)> = BTreeMap::new();
            let is_done = walk(&self.root, |dir, name, _| {
                let is_module = is_module_file(name);
                if !is_module && !is_beside(name) {
                    return;
                }
                let text = read(&self.root.join(dir).join(name));
                let used = words_after(&text, "local.").map(str::to_owned);
                if is_module {
                    let folder = folders.entry(dir.to_path_buf()).or_default();
                    folder.0.extend(used);
                    folder.1.extend(assigned(&text).map(str::to_owned));
                } else {
                    beside.extend(used);
                }
            });
            for (used, assigned) in folders.into_values() {
                beside.extend(used.into_iter().filter(|name| !assigned.contains(name)));
            }
            is_done.then_some(beside)
        });
        locals.is_none_or(|locals| locals.contains(name))
    }

    pub(super) fn is_declared_above(&self, dir: &Path, name: &str) -> bool {
        let inside = |dir: &&Path| {
            dir.components()
                .next()
                .is_none_or(|part| part.as_os_str() != OsStr::new(".."))
        };
        dir.ancestors()
            .skip(1)
            .filter(inside)
            .any(|above| self.declares(above, name))
    }

    fn declares(&self, dir: &Path, name: &str) -> bool {
        let known = self
            .declared
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(dir)
            .cloned();
        let known = known.unwrap_or_else(|| {
            let found = self.declared_in(dir).map(Arc::new);
            if !limit::look() {
                _ = self
                    .declared
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(dir.to_path_buf(), found.clone());
            }
            found
        });
        known.is_none_or(|known| known.contains(name))
    }

    fn declared_in(&self, dir: &Path) -> Option<Names> {
        let (sources, files, modules) = (Pool::default(), Pool::default(), Pool::default());
        let store = Store {
            sources: &sources,
            files: &files,
            modules: &modules,
        };
        let module = store.load(&self.root, dir).ok()?;
        Some(super::references::declared(module))
    }
}

pub(super) fn is_run(module: &Module<'_, '_>) -> bool {
    module.units().iter().any(|unit| {
        matches!(unit.block.name.text, "variable" | "module")
            || unit
                .blocks
                .iter()
                .any(|(_, block)| matches!(block.name.text, "backend" | "cloud"))
    })
}

const DOCUMENTED: &[&str] = &[
    "actions",
    "data-sources",
    "ephemeral-resources",
    "functions",
    "guides",
    "list-resources",
    "provider",
    "resources",
];

pub(super) fn is_document(dir: &Path) -> bool {
    dir.components()
        .skip_while(|part| part.as_os_str() != OsStr::new("examples"))
        .skip(1)
        .any(|part| {
            let name = part.as_os_str().to_string_lossy();
            DOCUMENTED.contains(&&*name)
        })
}
