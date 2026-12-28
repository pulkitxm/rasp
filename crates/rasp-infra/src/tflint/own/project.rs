use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::ffi::OsStr;
use std::io::{ErrorKind, Read as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use crate::Error;
use crate::limit;
use crate::tflint::Report as LintReport;
use crate::tflint::module::{Module, Store, is_partial, normal};
use crate::tflint::pool::Pool;

const SKIPPED: &[&str] = &[".git", ".terraform", ".terragrunt-cache", "node_modules"];
const MAX_LINE: usize = 4096;
const MAX_SPACE: usize = 1024;
const MAX_FILE: u64 = 1 << 22;

type Names = HashSet<String>;

#[derive(Debug, Default)]
pub(super) struct Facts {
    root: PathBuf,
    called: HashSet<PathBuf>,
    linked: HashSet<PathBuf>,
    locals: HashMap<String, HashSet<PathBuf>>,
    named: Names,
    unsure: bool,
}

#[derive(Debug)]
pub struct Project {
    root: PathBuf,
    facts: Mutex<Option<Known>>,
    around: Mutex<Option<Known>>,
    declared: Mutex<HashMap<PathBuf, Option<Arc<Names>>>>,
}

fn ends(name: &str, all: &[&str]) -> bool {
    all.iter().any(|end| name.ends_with(end))
}

pub(super) fn is_module_file(name: &str) -> bool {
    ends(name, &[".tf", ".tf.json"])
}

fn is_test(name: &str) -> bool {
    ends(
        name,
        &[
            ".tftest.hcl",
            ".tftest.json",
            ".tofutest.hcl",
            ".tofutest.json",
        ],
    )
}

fn is_template(name: &str) -> bool {
    ends(name, &[".tftpl", ".tpl", ".tmpl"])
}

fn is_beside(name: &str) -> bool {
    let is_generated = name.contains(".tf.") && !name.ends_with(".tf.json");
    is_generated
        || is_test(name)
        || is_template(name)
        || ends(name, &[".tofu", ".tofu.json", ".hcl"])
}

fn is_script(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let ends_as = [
        ".sh", ".bash", ".zsh", ".mk", ".ps1", ".py", ".rb", ".yml", ".yaml",
    ];
    ends(&name, &ends_as)
        || !name.contains('.')
        || ["makefile", "dockerfile"]
            .iter()
            .any(|start| name.starts_with(start))
}

fn asks_a_console(text: &str) -> bool {
    text.contains("terraform") && text.contains("console") || text.contains("tofu console")
}

fn read_whole(path: &Path) -> Option<String> {
    let data = match path.metadata() {
        Ok(data) => data,
        Err(error) if error.kind() == ErrorKind::NotFound => return Some(String::new()),
        Err(_) => return None,
    };
    if !data.is_file() {
        return Some(String::new());
    }
    if data.len() > MAX_FILE {
        return None;
    }
    let bytes = rasp_write::own_file(path)?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn read_script(path: &Path) -> String {
    let is_text = || {
        let mut first = Vec::new();
        let read = rasp_write::once_let_go(path, || {
            first.clear();
            std::fs::File::open(path)?
                .take(1024)
                .read_to_end(&mut first)
        });
        _ = read.ok()?;
        Some(!first.contains(&0))
    };
    let is_file = path.metadata().is_ok_and(|data| data.is_file());
    if is_file && is_text() == Some(true) {
        read(path)
    } else {
        String::new()
    }
}

pub(super) fn read(path: &Path) -> String {
    read_whole(path).unwrap_or_default()
}

fn unescape(text: &str) -> Cow<'_, str> {
    if !text.contains('\\') {
        return Cow::Borrowed(text);
    }
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('\\') {
        output.push_str(before);
        let coded = || {
            let digits = after.strip_prefix('u')?.get(..4)?;
            char::from_u32(u32::from_str_radix(digits, 16).ok()?)
        };
        let Some(next) = after.chars().next() else {
            break;
        };
        let (found, length) = match next {
            'n' | 'r' => ('\n', 1),
            't' | 'b' | 'f' => (' ', 1),
            'u' => coded().map_or((char::REPLACEMENT_CHARACTER, 1), |found| (found, 5)),
            other => (other, other.len_utf8()),
        };
        output.push(found);
        rest = after.get(length..).unwrap_or_default();
    }
    output.push_str(rest);
    Cow::Owned(output)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Walked {
    Whole,
    Partly,
    Stopped,
}

pub(super) fn walk(root: &Path, meet: impl FnMut(&Path, &str, bool)) -> Walked {
    let before = limit::place();
    let walked = walk_all(root, meet);
    limit::at(&before);
    walked
}

fn walk_all(root: &Path, mut meet: impl FnMut(&Path, &str, bool)) -> Walked {
    let mut walked = Walked::Whole;
    let mut waiting = vec![PathBuf::new()];
    while let Some(dir) = waiting.pop() {
        limit::at(&crate::tflint::slashed(&dir));
        let entries = rasp_write::list(&root.join(&dir));
        if entries.is_err() {
            walked = Walked::Partly;
        }
        for entry in entries.into_iter().flatten() {
            if limit::step() {
                return Walked::Stopped;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !kind.is_dir() {
                meet(&dir, &name, kind.is_symlink());
            } else if !SKIPPED.contains(&&*name) {
                waiting.push(dir.join(entry.file_name()));
            }
        }
        if limit::look() {
            return Walked::Stopped;
        }
    }
    walked
}

fn is_commented(before: &[u8]) -> bool {
    let start = before.len().saturating_sub(MAX_LINE);
    let line = before.get(start..).unwrap_or_default();
    let line = line.rsplit(|byte| *byte == b'\n').next();
    let line = line.unwrap_or_default().trim_ascii_start();
    line.starts_with(b"#") || line.starts_with(b"//")
}

pub(super) fn sources(text: &str) -> impl Iterator<Item = Cow<'_, str>> {
    let words = text.match_indices("source");
    let words = words.take_while(|_| !limit::step());
    words.filter_map(|(at, word)| {
        let rest = text.get(at + word.len()..)?;
        let rest = after_space(rest.strip_prefix('"').unwrap_or(rest))?;
        let rest = after_space(rest.strip_prefix(['=', ':'])?)?;
        let (source, _) = rest.strip_prefix('"')?.split_once('"')?;
        (!is_commented(text.as_bytes().get(..at)?)).then(|| unescape(source))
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

fn start_of(text: &str, length: usize) -> &str {
    let end = text.len().min(length);
    text.get(..text.floor_char_boundary(end)).unwrap_or(text)
}

fn after_space(text: &str) -> Option<&str> {
    let near = start_of(text, MAX_SPACE);
    let mut rest = near;
    loop {
        rest = rest.trim_start();
        let after = if rest.starts_with('#') || rest.starts_with("//") {
            rest.split_once('\n')
        } else if rest.starts_with("/*") {
            rest.split_once("*/")
        } else if rest.is_empty() && near.len() < text.len() {
            None
        } else {
            return text.get(near.len() - rest.len()..);
        };
        (_, rest) = after?;
    }
}

enum Used<'t> {
    Name(&'t str),
    Unclear,
}

fn locals_in(text: &str) -> impl Iterator<Item = Used<'_>> {
    let words = text.match_indices("local");
    let words = words.take_while(|_| !limit::step());
    words.filter_map(|(at, word)| {
        let Some(rest) = after_space(text.get(at + word.len()..)?) else {
            return Some(Used::Unclear);
        };
        let Some(rest) = after_space(rest.strip_prefix('.')?) else {
            return Some(Used::Unclear);
        };
        let end = rest
            .find(|c: char| !c.is_alphanumeric() && !matches!(c, '_' | '-'))
            .unwrap_or(rest.len());
        rest.get(..end).map(Used::Name)
    })
}

fn real(root: &Path, dir: &Path) -> PathBuf {
    let path = root.join(dir);
    path.canonicalize().unwrap_or(path)
}

type Known = Option<Arc<Facts>>;

fn scanned(known: &Mutex<Option<Known>>, root: &Path) -> Known {
    let mut known = limit::wait(|| known.lock()).unwrap_or_else(PoisonError::into_inner);
    let found = known.get_or_insert_with(|| limit::alone(|| scan(root)).map(Arc::new));
    let found = found.clone();
    drop(known);
    if found.is_none() {
        limit::stop();
    }
    found
}

fn scan(root: &Path) -> Option<Facts> {
    let mut called = HashSet::new();
    let mut facts = Facts {
        root: root.to_path_buf(),
        ..Facts::default()
    };
    let top = real(root, Path::new(""));
    let leads_out = |path: &Path| {
        let real = path.canonicalize();
        path.is_dir() && real.is_ok_and(|real| !real.starts_with(&top))
    };
    let walked = walk(root, |dir, name, is_link| {
        if is_link && !SKIPPED.contains(&name) && leads_out(&root.join(dir).join(name)) {
            facts.unsure = true;
            return;
        }
        let is_module = is_module_file(name);
        let path = root.join(dir).join(name);
        if !is_module && !is_beside(name) {
            if is_script(name) {
                let text = read_script(&path);
                if asks_a_console(&text) {
                    facts
                        .named
                        .extend(locals_in(&text).filter_map(|used| match used {
                            Used::Name(name) => Some(name.to_owned()),
                            Used::Unclear => None,
                        }));
                }
            }
            return;
        }
        if is_link
            && let Ok(real) = path.canonicalize()
            && let Some(folder) = real.parent()
        {
            _ = facts.linked.insert(folder.to_path_buf());
        }
        let Some(text) = read_whole(&path) else {
            facts.unsure = true;
            return;
        };
        let base = match dir.parent() {
            Some(parent) if is_test(name) && dir.ends_with("tests") => parent,
            _ => dir,
        };
        if is_module || is_test(name) {
            called.extend(
                sources(&text).filter_map(|source| match target(base, &source)? {
                    Target::Here(dir) => Some(dir),
                    Target::There(_) => None,
                }),
            );
        }
        let text = if ends(name, &[".json"]) {
            unescape(&text)
        } else {
            Cow::Borrowed(&*text)
        };
        for used in locals_in(&text) {
            let Used::Name(name) = used else {
                facts.unsure = true;
                continue;
            };
            if !is_module {
                _ = facts.named.insert(name.to_owned());
            } else if let Some(folders) = facts.locals.get_mut(name) {
                if !folders.contains(dir) {
                    _ = folders.insert(dir.to_path_buf());
                }
            } else {
                let folders = HashSet::from([dir.to_path_buf()]);
                _ = facts.locals.insert(name.to_owned(), folders);
            }
        }
    });
    facts.called = called.iter().map(|dir| real(root, dir)).collect();
    facts.unsure |= walked == Walked::Partly;
    (walked != Walked::Stopped).then_some(facts)
}

#[must_use]
pub fn called_outside(root: &Path, folders: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
    let root = real(root, Path::new(""));
    let mut waiting: Vec<PathBuf> = folders.iter().map(|dir| real(&root, dir)).collect();
    let mut seen: HashSet<PathBuf> = waiting.iter().cloned().collect();
    let mut outside = BTreeSet::new();
    while let Some(dir) = waiting.pop() {
        for entry in rasp_write::own_folder(&dir) {
            let name = entry.file_name();
            if !is_module_file(&name.to_string_lossy()) && !is_partial(&name.to_string_lossy()) {
                continue;
            }
            if !dir.starts_with(&root) {
                _ = outside.insert(entry.path());
            }
            for source in sources(&read(&entry.path())) {
                if let Some(Target::Here(called)) = target(&dir, &source) {
                    let called = real(&root, &called);
                    if seen.insert(called.clone()) {
                        waiting.push(called);
                    }
                }
            }
        }
    }
    outside
}

impl Project {
    #[must_use]
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            facts: Mutex::default(),
            around: Mutex::default(),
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
        _ = walk(&self.root, |dir, name, _| {
            let is_hidden = has_part(dir, |part| part.starts_with('.'));
            if is_module_file(name) && !is_hidden {
                _ = folders.insert(dir.to_path_buf());
            }
        });
        folders.into_iter().collect()
    }

    pub(super) fn real(&self, dir: &Path) -> PathBuf {
        real(&self.root, dir)
    }

    fn facts(&self) -> Option<Arc<Facts>> {
        scanned(&self.facts, &self.root)
    }

    fn around(&self) -> Option<Arc<Facts>> {
        let root = std::path::absolute(&self.root).ok()?;
        let Some(top) = root.ancestors().find(|dir| dir.join(".git").exists()) else {
            return self.facts();
        };
        if top == root {
            return self.facts();
        }
        scanned(&self.around, top)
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
        let dir = self.real(dir);
        self.root.join(path).is_symlink()
            || !dir.starts_with(self.real(Path::new("")))
            || self
                .around()
                .is_none_or(|facts| facts.linked.contains(&dir))
    }

    pub(super) fn names_local(&self, name: &str) -> bool {
        self.around().is_none_or(|facts| {
            let uses_another = |dir: &PathBuf| {
                self.declares(&facts.root, dir, &format!("local.{name}")) != Some(true)
            };
            let folders = facts.locals.get(name);
            facts.unsure
                || facts.named.contains(name)
                || folders.is_some_and(|folders| folders.iter().any(uses_another))
        })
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
            .any(|above| self.declares(&self.root, above, name) != Some(false))
    }

    fn declares(&self, root: &Path, dir: &Path, name: &str) -> Option<bool> {
        let place = root.join(dir);
        let known = self
            .declared
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&place)
            .cloned();
        let known = known.unwrap_or_else(|| {
            let found = declared_in(root, dir).map(Arc::new);
            if !limit::look() {
                _ = self
                    .declared
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(place, found.clone());
            }
            found
        });
        Some(known?.contains(name))
    }
}

fn declared_in(root: &Path, dir: &Path) -> Option<Names> {
    let (sources, files, modules) = (Pool::default(), Pool::default(), Pool::default());
    let store = Store {
        sources: &sources,
        files: &files,
        modules: &modules,
    };
    let module = store.load(root, dir).ok()?;
    Some(super::references::declared(module))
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
