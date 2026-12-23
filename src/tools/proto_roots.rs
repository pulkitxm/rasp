use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::Result;
use rayon::prelude::*;

use super::proto::{imports, is_proto};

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

pub(super) enum Missing {
    Nowhere,
    Several(Vec<String>),
}

pub(super) struct Needs {
    names: Names,
    pub(super) borrowed: bool,
    pub(super) complete: bool,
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

    fn alone(target: String, names: Names) -> Self {
        let mut group = Self::default();
        group.add(target, names);
        group
    }

    pub(super) fn apart(&self) -> impl Iterator<Item = Self> {
        self.members
            .iter()
            .map(|(target, names)| Self::alone(target.clone(), names.clone()))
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
        for (name, file) in &self.names {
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
            None => groups.push(Group::alone(target, needs.names)),
        }
    }
    groups
}

pub(super) struct Roots {
    root: PathBuf,
    files: OnceLock<HashMap<String, Vec<PathBuf>>>,
    sources: OnceLock<Sources>,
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
        }
    }

    fn files(&self) -> &HashMap<String, Vec<PathBuf>> {
        self.files.get_or_init(|| {
            let mut files: HashMap<String, Vec<PathBuf>> = HashMap::new();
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
        let imported: Vec<Vec<String>> = files
            .par_iter()
            .map(|file| {
                let text = std::fs::read(file).unwrap_or_default();
                imports(&String::from_utf8_lossy(&text))
                    .map(str::to_owned)
                    .collect()
            })
            .collect();
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for import in imported.into_iter().flatten() {
            *counts.entry(import).or_default() += 1;
        }
        let mut of_file: HashMap<PathBuf, BTreeMap<PathBuf, usize>> = HashMap::new();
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
        let mut of_folder: HashMap<PathBuf, BTreeMap<PathBuf, usize>> = HashMap::new();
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

    pub(super) fn find(&self, import: &str, wanted: &[&str]) -> Result<PathBuf, Missing> {
        let mut best: Vec<&PathBuf> = Vec::new();
        let mut most = 0;
        for file in self.named(import) {
            let source = source_root(file, import);
            let resolved = wanted
                .iter()
                .filter(|import| source.join(import).is_file())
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
            complete: true,
        };
        let mut queue = vec![(dir.join(target), dir.to_path_buf())];
        while let Some((file, source)) = queue.pop() {
            let text = std::fs::read(&file).unwrap_or_default();
            let text = String::from_utf8_lossy(&text);
            let wanted: Vec<&str> = imports(&text).collect();
            for import in &wanted {
                if needs.names.contains_key(*import) {
                    continue;
                }
                let near = [dir, &source]
                    .into_iter()
                    .find(|folder| folder.join(import).is_file());
                let (found, folder) = if let Some(folder) = near {
                    (folder.join(import), folder.to_path_buf())
                } else if BUILT_IN.contains(import) {
                    continue;
                } else if let Ok(found) = self.find(import, &wanted) {
                    let folder = source_root(&found, import);
                    (found, folder)
                } else {
                    needs.complete = false;
                    continue;
                };
                needs.borrowed |= folder != dir;
                drop(needs.names.insert((*import).to_owned(), found.clone()));
                queue.push((found, folder));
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
