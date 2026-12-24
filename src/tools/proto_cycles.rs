use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::proto_names::{self, stays_inside};
use super::proto_roots;

pub(super) struct Link {
    pub(super) path: String,
    pub(super) line: usize,
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) import: String,
}

struct Import {
    line: usize,
    name: String,
    file: PathBuf,
}

type Imports = BTreeMap<PathBuf, Vec<Import>>;

pub(super) struct Cycle {
    dir: PathBuf,
    folders: Vec<PathBuf>,
    files: BTreeSet<PathBuf>,
}

impl Cycle {
    pub(super) fn through(dir: &Path, start: &Path) -> Option<(Self, Link)> {
        let mut cycle = Self {
            dir: dir.to_path_buf(),
            folders: proto_roots::named_folders(dir),
            files: BTreeSet::new(),
        };
        let reached = cycle.reached(start);
        cycle.files = importers(start, &reached);
        let link = cycle.first_link(&reached)?;
        Some((cycle, link))
    }

    pub(super) fn holds(&self, file: &Path) -> bool {
        self.files.contains(file)
    }

    pub(super) fn is_needed_by(&self, file: &Path) -> bool {
        self.holds(file) || self.reached(file).keys().any(|file| self.holds(file))
    }

    fn imports(&self, file: &Path) -> Vec<Import> {
        let text = std::fs::read(file).unwrap_or_default();
        proto_names::read(&String::from_utf8_lossy(&text))
            .imports
            .into_iter()
            .filter(|import| stays_inside(&import.name))
            .filter_map(|import| {
                let file = proto_roots::imported(&self.dir, &self.folders, file, &import.name)?;
                Some(Import {
                    line: import.line,
                    name: import.name,
                    file,
                })
            })
            .collect()
    }

    fn reached(&self, start: &Path) -> Imports {
        let mut reached = Imports::new();
        let mut queue = vec![start.to_path_buf()];
        while let Some(file) = queue.pop() {
            if let Entry::Vacant(place) = reached.entry(file) {
                let imports = self.imports(place.key());
                queue.extend(imports.iter().map(|import| import.file.clone()));
                _ = place.insert(imports);
            }
        }
        reached
    }

    fn first_link(&self, reached: &Imports) -> Option<Link> {
        let (file, import) = self.files.iter().find_map(|file| {
            let mut imports = reached.get(file)?.iter();
            Some((file, imports.find(|import| self.holds(&import.file))?))
        })?;
        let bytes = std::fs::read(file).ok()?;
        let text = String::from_utf8_lossy(&bytes);
        let line = text.lines().nth(import.line.checked_sub(1)?)?;
        let line = line.trim_start_matches('\u{feff}');
        let (before, after) = line.split_once(&*import.name)?;
        let keyword = before.rfind("import").and_then(|at| before.get(..at));
        let rest = after.split_inclusive(';').next().unwrap_or(after);
        let start = keyword.unwrap_or("").chars().count() + 1;
        let shown = [before, &import.name, rest];
        Some(Link {
            path: crate::engine::relative(&self.dir, file),
            line: import.line,
            start,
            end: shown.iter().map(|part| part.chars().count()).sum::<usize>() + 1,
            import: import.name.clone(),
        })
    }
}

fn importers(start: &Path, reached: &Imports) -> BTreeSet<PathBuf> {
    let mut importers: BTreeMap<&Path, Vec<&PathBuf>> = BTreeMap::new();
    for (file, imports) in reached {
        for import in imports {
            importers.entry(&import.file).or_default().push(file);
        }
    }
    let mut found = BTreeSet::new();
    let mut queue = vec![start.to_path_buf()];
    while let Some(file) = queue.pop() {
        let above = importers.get(&*file).into_iter().flatten();
        let above: Vec<PathBuf> = above.map(|file| (*file).clone()).collect();
        if found.insert(file) {
            queue.extend(above);
        }
    }
    found
}
