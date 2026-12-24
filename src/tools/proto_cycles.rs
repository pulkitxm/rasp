use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::proto_names::{self, stays_inside};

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

fn imports(dir: &Path, file: &Path) -> Vec<Import> {
    let text = std::fs::read(file).unwrap_or_default();
    proto_names::read(&String::from_utf8_lossy(&text))
        .imports
        .into_iter()
        .filter(|import| stays_inside(&import.name))
        .filter_map(|import| {
            let file = std::iter::once(dir)
                .chain(file.ancestors().skip(1))
                .take_while(|folder| folder.starts_with(dir))
                .map(|folder| folder.join(&import.name))
                .find(|imported| imported.is_file())?;
            Some(Import {
                line: import.line,
                name: import.name,
                file,
            })
        })
        .collect()
}

fn reached(dir: &Path, start: &Path) -> Imports {
    let mut reached = Imports::new();
    let mut queue = vec![start.to_path_buf()];
    while let Some(file) = queue.pop() {
        if let Entry::Vacant(place) = reached.entry(file) {
            let imports = imports(dir, place.key());
            queue.extend(imports.iter().map(|import| import.file.clone()));
            _ = place.insert(imports);
        }
    }
    reached
}

fn cycle_of(start: &Path, reached: &Imports) -> BTreeSet<PathBuf> {
    let mut importers: BTreeMap<&Path, Vec<&PathBuf>> = BTreeMap::new();
    for (file, imports) in reached {
        for import in imports {
            importers.entry(&import.file).or_default().push(file);
        }
    }
    let mut cycle = BTreeSet::new();
    let mut queue = vec![start.to_path_buf()];
    while let Some(file) = queue.pop() {
        if cycle.insert(file.clone()) {
            queue.extend(
                importers
                    .get(&*file)
                    .into_iter()
                    .flatten()
                    .map(|file| (*file).clone()),
            );
        }
    }
    cycle
}

pub(super) fn first_link(dir: &Path, blamed: &str) -> Option<Link> {
    let start = dir.join(blamed);
    let reached = reached(dir, &start);
    let cycle = cycle_of(&start, &reached);
    let (file, import) = cycle.iter().find_map(|file| {
        let mut imports = reached.get(file)?.iter();
        Some((file, imports.find(|import| cycle.contains(&import.file))?))
    })?;
    let bytes = std::fs::read(file).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let line = text.lines().nth(import.line.checked_sub(1)?)?;
    let shown = line.trim_start_matches('\u{feff}').trim_end();
    Some(Link {
        path: crate::engine::relative(dir, file),
        line: import.line,
        start: shown.len() - shown.trim_start().len() + 1,
        end: shown.chars().count() + 1,
        import: import.name.clone(),
    })
}
