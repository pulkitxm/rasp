use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use anyhow::Result;
use rayon::prelude::*;

use super::proto::is_proto;
use super::proto_names::{self, Import, Memo, Source, stays_inside};

const BUILT_IN: [&str; 11] = [
    "google/protobuf/any.proto",
    "google/protobuf/api.proto",
    "google/protobuf/compiler/plugin.proto",
    "google/protobuf/descriptor.proto",
    "google/protobuf/duration.proto",
    "google/protobuf/empty.proto",
    "google/protobuf/field_mask.proto",
    "google/protobuf/source_context.proto",
    "google/protobuf/struct.proto",
    "google/protobuf/timestamp.proto",
    "google/protobuf/wrappers.proto",
];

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
            Missing::Outside => {
                format!("{place}, which is not a path below an import folder")
            }
            Missing::Several(files) => format!(
                "{place}, which could be any of {}; a buf.yaml says which",
                files.join(", ")
            ),
        }
    }

    pub(super) fn elsewhere(&self, target: &Path) -> bool {
        self.file != target
    }
}

pub(super) struct Needs {
    names: Names,
    pub(super) borrowed: bool,
    pub(super) lost: Option<Lost>,
}

type Names = BTreeMap<String, PathBuf>;

#[derive(Default)]
pub(super) struct Group {
    members: Vec<(String, Names)>,
    names: Names,
    files: BTreeMap<PathBuf, String>,
}

impl Group {
    fn takes(&self, names: &Names) -> bool {
        names.iter().all(|(name, file)| {
            self.names.get(name).is_none_or(|held| held == file)
                && self.files.get(file).is_none_or(|held| held == name)
        })
    }

    fn add(&mut self, target: String, names: Names) {
        for (name, file) in &names {
            drop(self.names.insert(name.clone(), file.clone()));
            drop(self.files.insert(file.clone(), name.clone()));
        }
        self.members.push((target, names));
    }

    fn of(members: Vec<(String, Names)>) -> Self {
        let mut group = Self::default();
        for (target, names) in members {
            group.add(target, names);
        }
        group
    }

    pub(super) fn halves(mut self) -> [Self; 2] {
        let rest = self.members.split_off(self.members.len().div_ceil(2));
        [Self::of(self.members), Self::of(rest)]
    }

    pub(super) fn without(self, settled: &BTreeSet<String>) -> Self {
        let mut members = self.members;
        members.retain(|(target, _)| !settled.contains(target));
        Self::of(members)
    }

    pub(super) fn needs(&self, target: &str, broken: &BTreeSet<String>) -> Option<String> {
        let (_, names) = self.members.iter().find(|(member, _)| member == target)?;
        broken
            .iter()
            .find(|name| *name != target && names.contains_key(*name))
            .cloned()
    }

    pub(super) fn targets(&self) -> Vec<String> {
        self.members
            .iter()
            .map(|(target, _)| target.clone())
            .collect()
    }

    pub(super) fn original(&self, name: &str) -> Option<&Path> {
        self.names.get(name).map(PathBuf::as_path)
    }

    pub(super) fn stage(&self) -> Result<tempfile::TempDir> {
        let dir = tempfile::tempdir()?;
        for (name, file) in self.names.iter().filter(|(name, _)| stays_inside(name)) {
            let staged = dir.path().join(name);
            if let Some(folder) = staged.parent() {
                std::fs::create_dir_all(folder)?;
            }
            std::fs::write(&staged, std::fs::read(file)?)?;
        }
        Ok(dir)
    }
}

pub(super) fn grouped(targets: Vec<(String, Needs)>) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for (target, needs) in targets {
        match groups.iter_mut().find(|group| group.takes(&needs.names)) {
            Some(group) => group.add(target, needs.names),
            None => groups.push(Group::of(vec![(target, needs.names)])),
        }
    }
    groups
}

pub(super) struct Roots {
    root: PathBuf,
    files: OnceLock<BTreeMap<String, Vec<PathBuf>>>,
    sources: OnceLock<Sources>,
    read: Memo<PathBuf, Source>,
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

impl Roots {
    pub(super) fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            files: OnceLock::new(),
            sources: OnceLock::new(),
            read: Memo::new(),
        }
    }

    pub(super) fn read(&self, file: &Path) -> Arc<Source> {
        self.read.get(&file.to_path_buf(), || {
            let text = std::fs::read(file).unwrap_or_default();
            proto_names::read(&String::from_utf8_lossy(&text))
        })
    }

    pub(super) fn closure(&self, dir: &Path, file: &Path) -> BTreeMap<PathBuf, Arc<Source>> {
        let mut closure = BTreeMap::new();
        let mut queue = vec![file.to_path_buf()];
        while let Some(file) = queue.pop() {
            if closure.contains_key(&file) {
                continue;
            }
            let source = self.read(&file);
            queue.extend(
                source
                    .imports
                    .iter()
                    .filter(|import| stays_inside(&import.name))
                    .map(|import| dir.join(&import.name))
                    .filter(|imported| imported.is_file()),
            );
            drop(closure.insert(file, source));
        }
        closure
    }

    pub(super) fn twice_in_folder(&self, file: &Path, name: &str) -> bool {
        let own = self.read(file);
        let siblings = file.parent().and_then(|folder| folder.read_dir().ok());
        siblings
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path != file && is_proto(&path.to_string_lossy()))
            .any(|path| own.declares_as_well(&self.read(&path), name))
    }

    pub(super) fn reaching_outside(&self, dir: &Path, files: &[PathBuf]) -> HashSet<PathBuf> {
        let mut importers: HashMap<PathBuf, Vec<PathBuf>> = HashMap::new();
        let mut seen: HashSet<PathBuf> = files.iter().cloned().collect();
        let mut queue = files.to_vec();
        let mut outside = Vec::new();
        while let Some(file) = queue.pop() {
            for import in &self.read(&file).imports {
                let imported = dir.join(&import.name);
                if stays_inside(&import.name) && imported.is_file() {
                    if seen.insert(imported.clone()) {
                        queue.push(imported.clone());
                    }
                    importers.entry(imported).or_default().push(file.clone());
                } else if !BUILT_IN.contains(&import.name.as_str()) {
                    outside.push(file.clone());
                }
            }
        }
        let mut reaching = HashSet::new();
        while let Some(file) = outside.pop() {
            if let Some(importers) = importers.remove(&file) {
                outside.extend(importers);
            }
            _ = reaching.insert(file);
        }
        reaching
    }

    pub(super) fn relative(&self, file: &Path) -> String {
        crate::engine::relative(&self.root, file)
    }

    fn files(&self) -> &BTreeMap<String, Vec<PathBuf>> {
        self.files.get_or_init(|| {
            let mut files: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
            for file in super::walk(std::slice::from_ref(&self.root)) {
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
        let files: Vec<&PathBuf> = self.files().values().flatten().collect();
        let read: Vec<Arc<Source>> = files.par_iter().map(|file| self.read(file)).collect();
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

    fn named(&self, import: &str) -> impl Iterator<Item = &PathBuf> {
        let name = import.rsplit('/').next().unwrap_or(import);
        self.files()
            .get(name)
            .into_iter()
            .flatten()
            .filter(move |file| file.ends_with(import))
    }

    fn find(&self, import: &str, wanted: &[Import]) -> Result<PathBuf, Missing> {
        let mut best: Vec<&PathBuf> = Vec::new();
        let mut most = 0;
        for file in self.named(import) {
            let source = source_root(file, import);
            let resolved = wanted
                .iter()
                .filter(|import| source.join(&import.name).is_file())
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
        let text = std::fs::read(first).ok();
        if others.iter().all(|other| std::fs::read(other).ok() == text) {
            return Ok((*first).clone());
        }
        Err(Missing::Several(
            best.into_iter()
                .map(|file| crate::engine::relative(&self.root, file))
                .collect(),
        ))
    }

    pub(super) fn needs(&self, dir: &Path, target: &str) -> Needs {
        let mut needs = Needs {
            names: BTreeMap::from([(target.to_owned(), dir.join(target))]),
            borrowed: false,
            lost: None,
        };
        let mut queue = vec![(dir.join(target), dir.to_path_buf())];
        while let Some((file, source)) = queue.pop() {
            let read = self.read(&file);
            for import in &read.imports {
                let name = &import.name;
                if needs.names.contains_key(name) {
                    continue;
                }
                let inside = stays_inside(name);
                let near = [dir, &source]
                    .into_iter()
                    .find(|folder| inside && folder.join(name).is_file());
                let found = match near {
                    Some(folder) => Ok(folder.join(name)),
                    None if BUILT_IN.contains(&name.as_str()) => continue,
                    None if inside => self.find(name, &read.imports),
                    None => Err(Missing::Outside),
                };
                match found {
                    Ok(found) => {
                        let folder = source_root(&found, name);
                        needs.borrowed |= folder != dir;
                        drop(needs.names.insert(name.clone(), found.clone()));
                        queue.push((found, folder));
                    }
                    Err(missing) => {
                        needs.lost = Some(Lost {
                            file,
                            line: import.line,
                            import: name.clone(),
                            missing,
                        });
                        return needs;
                    }
                }
            }
        }
        needs
    }
}

fn source_root(file: &Path, import: &str) -> PathBuf {
    file.ancestors()
        .nth(Path::new(import).components().count())
        .unwrap_or(file)
        .to_path_buf()
}
