use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use rasp_infra::buf::{self, Absent, Memory};
use rayon::prelude::*;

use super::proto::{LINTER, is_proto};
use super::proto_names::{self, Import, Source, stays_inside};

const OWN: &str = "own";
const BORROWED: &str = "imports";

enum Missing {
    Nowhere,
    Outside,
    Several(Vec<String>),
}

pub(super) struct Lost {
    file: PathBuf,
    line: usize,
    import: String,
    missing: Missing,
}

impl Lost {
    pub(super) fn reason(&self, root: &Path, target: &Path) -> String {
        let (line, import) = (self.line, &self.import);
        let place = if self.file == target {
            format!("line {line} imports {import}")
        } else {
            let file = crate::engine::relative(root, &self.file);
            format!("it needs {file}, where line {line} imports {import}")
        };
        match &self.missing {
            Missing::Nowhere => format!("{place}, which is not in the project"),
            Missing::Outside => format!("{place}, which is not a path below an import folder"),
            Missing::Several(files) => format!(
                "{place}, which could be any of {}; a buf.yaml says which",
                files.join(", ")
            ),
        }
    }
}

type Names = BTreeMap<String, PathBuf>;

pub(super) struct Needs {
    names: Names,
    reached: HashMap<PathBuf, BTreeSet<PathBuf>>,
    borrowed: bool,
    absent: Vec<Lost>,
}

impl Needs {
    pub(super) fn first_absent(&self) -> Option<&Lost> {
        self.absent.first()
    }

    fn reaches(&self, from: &Path, to: &Path) -> bool {
        let mut seen = BTreeSet::from([from]);
        let mut queue = vec![from];
        while let Some(file) = queue.pop() {
            for next in self.reached.get(file).into_iter().flatten() {
                if next == to {
                    return true;
                }
                if seen.insert(next) {
                    queue.push(next);
                }
            }
        }
        false
    }

    pub(super) fn copies(&self, roots: &Roots) -> Option<[&Path; 2]> {
        let mut held: HashMap<String, &Path> = HashMap::new();
        for file in self.names.values() {
            for name in roots.read(file).names() {
                let first = *held.entry(name.clone()).or_insert(file);
                if first.parent() != file.parent()
                    && !self.reaches(first, file)
                    && !self.reaches(file, first)
                {
                    return Some([first, file]);
                }
            }
        }
        None
    }
}

#[derive(Default)]
pub(super) struct Group {
    targets: BTreeSet<String>,
    borrowing: BTreeSet<String>,
    names: Names,
    files: BTreeMap<PathBuf, String>,
    declared: BTreeMap<String, PathBuf>,
    absent: BTreeMap<PathBuf, BTreeSet<String>>,
}

impl Group {
    pub(super) fn of(roots: &Roots, target: String, needs: Needs) -> Self {
        let mut group = Self::default();
        for lost in needs.absent {
            let absent = group.absent.entry(lost.file).or_default();
            _ = absent.insert(lost.import);
        }
        for (name, file) in needs.names {
            for declared in roots.read(&file).names() {
                _ = group
                    .declared
                    .entry(declared.clone())
                    .or_insert_with(|| file.clone());
            }
            drop(group.files.insert(file.clone(), name.clone()));
            drop(group.names.insert(name, file));
        }
        if needs.borrowed {
            _ = group.borrowing.insert(target.clone());
        }
        _ = group.targets.insert(target);
        group
    }

    fn takes(&self, other: &Self) -> bool {
        other.names.iter().all(|(name, file)| {
            self.names.get(name).is_none_or(|held| held == file)
                && self.files.get(file).is_none_or(|held| held == name)
        }) && other.declared.iter().all(|(name, file)| {
            self.declared.get(name).is_none_or(|held| {
                held.parent() == file.parent()
                    || self.files.contains_key(file)
                    || other.files.contains_key(held)
            })
        })
    }

    fn add(&mut self, other: Self) {
        self.targets.extend(other.targets);
        self.borrowing.extend(other.borrowing);
        self.names.extend(other.names);
        self.files.extend(other.files);
        for (file, imports) in other.absent {
            self.absent.entry(file).or_default().extend(imports);
        }
        for (name, file) in other.declared {
            _ = self.declared.entry(name).or_insert(file);
        }
    }

    pub(super) const fn targets(&self) -> &BTreeSet<String> {
        &self.targets
    }

    pub(super) fn borrows(&self, target: &str) -> bool {
        self.borrowing.contains(target)
    }

    pub(super) fn original(&self, staged: &str) -> Option<&Path> {
        let name = [OWN, BORROWED]
            .into_iter()
            .find_map(|folder| staged.strip_prefix(folder)?.strip_prefix('/'))?;
        self.names.get(name).map(PathBuf::as_path)
    }

    fn staged(&self, name: &str) -> String {
        let folder = if self.targets.contains(name) {
            OWN
        } else {
            BORROWED
        };
        format!("{folder}/{name}")
    }

    pub(super) fn absent(&self) -> Absent {
        let absent = self.absent.iter();
        absent
            .filter_map(|(file, imports)| {
                Some((self.staged(self.files.get(file)?), imports.clone()))
            })
            .collect()
    }

    pub(super) fn stage(&self) -> Result<(Memory, &'static str), (&Path, std::io::Error)> {
        let mut memory = Memory::default();
        let mut folders = BTreeSet::new();
        for (name, file) in &self.names {
            let folder = if self.targets.contains(name) {
                OWN
            } else {
                BORROWED
            };
            _ = folders.insert(folder);
            let text = rasp_write::read(file).map_err(|error| (file.as_path(), error))?;
            memory.add(self.staged(name), text);
        }
        let folders: Vec<&str> = folders.into_iter().collect();
        let work = format!("version: v1\ndirectories: [{}]\n", folders.join(", "));
        memory.add("buf.work.yaml", work);
        Ok((memory, OWN))
    }
}

fn first_fit(groups: &mut Vec<Group>, group: Group) {
    match groups.iter_mut().find(|held| held.takes(&group)) {
        Some(held) => held.add(group),
        None => groups.push(group),
    }
}

pub(super) fn grouped(targets: Vec<(PathBuf, Group)>) -> Vec<Group> {
    let mut folders: BTreeMap<PathBuf, Vec<Group>> = BTreeMap::new();
    for (file, group) in targets {
        let folder = file.parent().unwrap_or(&file).to_path_buf();
        folders.entry(folder).or_default().push(group);
    }
    let mut groups = Vec::new();
    for members in folders.into_values() {
        let mut folder = Vec::new();
        for group in members {
            first_fit(&mut folder, group);
        }
        for group in folder {
            first_fit(&mut groups, group);
        }
    }
    groups
}

#[derive(Default)]
struct Sources {
    of_file: HashMap<PathBuf, PathBuf>,
    of_folder: HashMap<PathBuf, PathBuf>,
}

fn most_named<T: Ord>(counts: BTreeMap<T, usize>) -> Option<T> {
    counts
        .into_iter()
        .rev()
        .max_by_key(|(_, count)| *count)
        .map(|(name, _)| name)
}

pub(super) struct Roots {
    root: PathBuf,
    files: OnceLock<BTreeMap<String, Vec<PathBuf>>>,
    sources: OnceLock<Sources>,
    read: Mutex<HashMap<PathBuf, Arc<Source>>>,
}

impl Roots {
    pub(super) fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            files: OnceLock::new(),
            sources: OnceLock::new(),
            read: Mutex::new(HashMap::new()),
        }
    }

    pub(super) fn read(&self, file: &Path) -> Arc<Source> {
        let held = || self.read.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(source) = held().get(file) {
            return Arc::clone(source);
        }
        let text = rasp_write::own_file(file).unwrap_or_default();
        let source = Arc::new(proto_names::read(&String::from_utf8_lossy(&text)));
        Arc::clone(held().entry(file.to_path_buf()).or_insert(source))
    }

    pub(super) fn holds(&self, folder: &Path, import: &str) -> bool {
        let imported = folder.join(import);
        stays_inside(import)
            && rasp_write::is_file(&imported)
            && (!self.read(&imported).imports_itself_as(import)
                || self.named(import).contains(&&imported))
    }

    pub(super) fn every(&self) -> impl Iterator<Item = &PathBuf> {
        self.files().values().flatten()
    }

    fn files(&self) -> &BTreeMap<String, Vec<PathBuf>> {
        self.files.get_or_init(|| {
            let mut files: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
            for file in super::every_file(std::slice::from_ref(&self.root)) {
                let name = file.file_name().map(|name| name.to_string_lossy());
                if let Some(name) = name.filter(|name| is_proto(name)) {
                    files.entry(name.into_owned()).or_default().push(file);
                }
            }
            for found in files.values_mut() {
                found.sort();
            }
            files
        })
    }

    pub(super) fn imported_from(&self, file: &Path) -> Option<PathBuf> {
        let sources = self.sources.get_or_init(|| self.sources());
        sources
            .of_file
            .get(file)
            .or_else(|| sources.of_folder.get(file.parent()?))
            .cloned()
    }

    fn sources(&self) -> Sources {
        let files: Vec<&PathBuf> = self.every().collect();
        let read: Vec<Arc<Source>> = files
            .par_iter()
            .map(|file| {
                let _reading = rasp_crash::reading(LINTER, file);
                self.read(file)
            })
            .collect();
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for import in read.iter().flat_map(|source| &source.imports) {
            *counts.entry(import.name.clone()).or_default() += 1;
        }
        let mut of_file: BTreeMap<PathBuf, BTreeMap<PathBuf, usize>> = BTreeMap::new();
        for (import, count) in counts {
            for file in self.named(&import) {
                let source = source_root(file, &import);
                if source.starts_with(&self.root) {
                    *of_file
                        .entry(file.clone())
                        .or_default()
                        .entry(source)
                        .or_default() += count;
                }
            }
        }
        let mut sources = Sources::default();
        let mut of_folder: BTreeMap<PathBuf, BTreeMap<PathBuf, usize>> = BTreeMap::new();
        for (file, counts) in of_file {
            let Some((folder, source)) = file.parent().zip(most_named(counts)) else {
                continue;
            };
            *of_folder
                .entry(folder.to_path_buf())
                .or_default()
                .entry(source.clone())
                .or_default() += 1;
            drop(sources.of_file.insert(file, source));
        }
        sources.of_folder = of_folder
            .into_iter()
            .filter_map(|(folder, counts)| Some((folder, most_named(counts)?)))
            .collect();
        sources
    }

    fn named(&self, import: &str) -> Vec<&PathBuf> {
        let name = import.rsplit('/').next().unwrap_or(import);
        let files = self.files().get(name).into_iter().flatten();
        let named: Vec<&PathBuf> = files.filter(|file| file.ends_with(import)).collect();
        let meant = named.iter().copied();
        let meant: Vec<&PathBuf> = meant
            .filter(|file| !self.read(file).imports_itself_as(import))
            .collect();
        if meant.is_empty() { named } else { meant }
    }

    fn find(&self, import: &str, wanted: &[Import]) -> Result<PathBuf, Missing> {
        let mut best: Vec<&PathBuf> = Vec::new();
        let mut most = 0;
        for file in self.named(import) {
            let source = source_root(file, import);
            let resolved = wanted
                .iter()
                .filter(|import| self.holds(&source, &import.name))
                .count();
            if resolved > most {
                best.clear();
                most = resolved;
            }
            if resolved == most {
                best.push(file);
            }
        }
        let Some((first, others)) = best.split_first() else {
            return Err(Missing::Nowhere);
        };
        let text = rasp_write::own_file(first);
        let is_same = |other: &&PathBuf| text.is_some() && rasp_write::own_file(other) == text;
        if others.iter().all(is_same) {
            return Ok((*first).clone());
        }
        Err(Missing::Several(
            best.into_iter()
                .map(|file| crate::engine::relative(&self.root, file))
                .collect(),
        ))
    }

    pub(super) fn needs(
        &self,
        dir: &Path,
        target: &str,
        build_adds_imports: impl Fn(&Path) -> bool,
    ) -> Result<Needs, Lost> {
        let first = dir.join(target);
        let mut needs = Needs {
            names: BTreeMap::from([(target.to_owned(), first.clone())]),
            reached: HashMap::new(),
            borrowed: false,
            absent: Vec::new(),
        };
        let mut queue = vec![(first, dir.to_path_buf())];
        while let Some((file, source)) = queue.pop() {
            let read = self.read(&file);
            for import in &read.imports {
                let name = &import.name;
                if let Some(known) = needs.names.get(name) {
                    let known = known.clone();
                    _ = needs.reached.entry(file.clone()).or_default().insert(known);
                    continue;
                }
                let inside = stays_inside(name);
                let near = [dir, &source]
                    .into_iter()
                    .find(|folder| inside && self.holds(folder, name));
                let found = match near {
                    Some(folder) => Ok(folder.join(name)),
                    None if buf::brings(name) => continue,
                    None if inside => self.find(name, &read.imports),
                    None => Err(Missing::Outside),
                };
                let found = match found {
                    Ok(found) => found,
                    Err(Missing::Nowhere | Missing::Outside) if !build_adds_imports(&file) => {
                        continue;
                    }
                    Err(missing) => {
                        let is_nowhere = matches!(missing, Missing::Nowhere);
                        let lost = Lost {
                            line: import.line,
                            import: name.clone(),
                            file: file.clone(),
                            missing,
                        };
                        if is_nowhere {
                            needs.absent.push(lost);
                            continue;
                        }
                        return Err(lost);
                    }
                };
                let folder = source_root(&found, name);
                needs.borrowed |= folder != dir;
                let reached = needs.reached.entry(file.clone()).or_default();
                _ = reached.insert(found.clone());
                drop(needs.names.insert(name.clone(), found.clone()));
                queue.push((found, folder));
            }
        }
        Ok(needs)
    }
}

fn source_root(file: &Path, import: &str) -> PathBuf {
    file.ancestors()
        .nth(Path::new(import).components().count())
        .unwrap_or(file)
        .to_path_buf()
}
