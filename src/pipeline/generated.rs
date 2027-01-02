use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::around::Around;
use super::cache::{Content, Reads};
use super::graph::Node;
use super::programs::{self, listed, name_of};
use crate::canonical::without_parents;

const MOST: usize = 10_000;
const SOURCES: [&str; 4] = [".ts", ".tsx", ".mts", ".cts"];
const NEVER: [&str; 3] = [".git", ".rasp", "node_modules"];
const OF_PRISMA: &str = ".prisma/client/index.d.ts";

fn is_settings(path: &Path) -> bool {
    let name = name_of(path);
    let is_json = path.extension().is_some_and(|ending| ending == "json");
    is_json && (name.starts_with("tsconfig") || name.starts_with("jsconfig"))
}

fn strings<'a>(json: &'a Value, name: &str) -> Vec<&'a str> {
    match json.get(name) {
        Some(Value::Array(all)) => all.iter().filter_map(Value::as_str).collect(),
        Some(Value::String(one)) => vec![one],
        _ => Vec::new(),
    }
}

fn before_a_star(pattern: &str) -> &str {
    pattern.find(['*', '?']).map_or(pattern, |star| {
        let start = pattern.get(..star).unwrap_or_default();
        start
            .rfind('/')
            .map_or("", |end| start.get(..end).unwrap_or_default())
    })
}

fn whole_folder(pattern: &str) -> Option<&str> {
    let ends = ["/**/*", "/**", "/*"].iter();
    let folder = ends.fold(pattern, |folder, end| folder.trim_end_matches(end));
    (!folder.contains(['*', '?'])).then_some(folder)
}

struct Search<'a> {
    dir: &'a Path,
    known: HashSet<&'a str>,
    made: Option<&'a Reads>,
    found: BTreeSet<PathBuf>,
    read: BTreeSet<PathBuf>,
}

impl Search<'_> {
    fn is_new(&self, path: &Path) -> bool {
        let Ok(name) = path.strip_prefix(self.dir) else {
            return false;
        };
        let name = name.to_string_lossy().replace('\\', "/");
        !self.known.contains(name.as_str()) && !self.made.is_some_and(|made| made.file(&name))
    }

    fn sources_in(&mut self, folder: PathBuf, without: &BTreeSet<PathBuf>) {
        let mut left = vec![folder];
        while let Some(folder) = left.pop() {
            if without.contains(&folder) {
                continue;
            }
            for path in listed(&folder) {
                let name = name_of(&path);
                let is_source = SOURCES.iter().any(|end| name.ends_with(end));
                if self.found.len() >= MOST || NEVER.contains(&name.as_str()) || path.is_symlink() {
                    continue;
                }
                if is_source && self.is_new(&path) {
                    _ = self.found.insert(path);
                } else if !is_source && path.is_dir() {
                    left.push(path);
                }
            }
        }
    }

    fn settings(&mut self, path: &Path) {
        if !self.read.insert(path.to_path_buf()) {
            return;
        }
        let text = rasp_write::read_to_string(path).unwrap_or_default();
        let Some(json) = crate::lenient_json::parse(&text) else {
            return;
        };
        let beside = path.parent().unwrap_or(self.dir);
        let at = |name: &str| without_parents(&beside.join(name));
        for name in strings(&json, "extends") {
            let base = [at(name), at(&format!("{name}.json"))];
            let base = base.into_iter().find(|path| path.is_file());
            if let Some(base) = base.filter(|base| name.starts_with('.') && self.is_new(base)) {
                _ = self.found.insert(base.clone());
                self.settings(&base);
            }
        }
        let excluded = strings(&json, "exclude");
        let made = json.get("compilerOptions").into_iter().flat_map(|options| {
            let folders = ["outDir", "declarationDir"].into_iter();
            folders.filter_map(|name| Some(at(options.get(name)?.as_str()?)))
        });
        let without: BTreeSet<PathBuf> = made
            .chain(excluded.into_iter().filter_map(whole_folder).map(at))
            .filter(|folder| folder != beside)
            .collect();
        let named = ["files", "include"]
            .into_iter()
            .flat_map(|part| strings(&json, part));
        for name in named {
            let path = at(before_a_star(name));
            if path == self.dir || !path.starts_with(self.dir) {
                continue;
            }
            if path.is_file() {
                if self.is_new(&path) {
                    _ = self.found.insert(path);
                }
            } else {
                self.sources_in(path, &without);
            }
        }
    }
}

fn of_prisma(folder: &Path) -> Option<PathBuf> {
    let client = dunce::canonicalize(folder.join("node_modules/@prisma/client")).ok()?;
    let types = client.parent()?.parent()?.join(OF_PRISMA);
    types.is_file().then_some(types)
}

pub(super) fn add(around: &Around, all: &mut Vec<u8>, node: &Node, read: &[(&Path, &Content)]) {
    let made = Reads::new(&node.spec.outputs, &[], false).ok();
    for (dir, content) in read {
        let mut settings = content
            .manifests
            .iter()
            .filter(|path| is_settings(path))
            .peekable();
        if settings.peek().is_none() {
            continue;
        }
        let mut search = Search {
            dir,
            known: content.files.iter().map(String::as_str).collect(),
            made: made.as_ref().filter(|_| !node.spec.outputs.is_empty()),
            found: BTreeSet::new(),
            read: BTreeSet::new(),
        };
        settings.for_each(|path| search.settings(path));
        for path in search.found {
            programs::add_file(around, all, &path);
        }
    }
    let above = node.dir.ancestors();
    let above = above.take_while(|folder| folder.starts_with(around.top()));
    for types in above.filter_map(of_prisma) {
        programs::add_file(around, all, &types);
    }
}
