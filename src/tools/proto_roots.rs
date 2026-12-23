use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::Result;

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
}

impl Roots {
    pub(super) fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            files: OnceLock::new(),
        }
    }

    fn named(&self, import: &str) -> impl Iterator<Item = &PathBuf> {
        let files = self.files.get_or_init(|| {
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
        });
        let name = import.rsplit('/').next().unwrap_or(import);
        files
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
