use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::around::Around;
use super::cache::{Content, Reads};
use super::graph::Node;
use super::programs::{self, listed, name_of};
use crate::canonical::without_parents;

const MOST: usize = 10_000;
const SOURCES: [&str; 4] = [".ts", ".tsx", ".mts", ".cts"];
const SCRIPTS: [&str; 4] = [".js", ".jsx", ".mjs", ".cjs"];
const NEVER: [&str; 3] = [".git", ".rasp", "node_modules"];
const OF_A_FOLDER: &str = "tsconfig.json";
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

fn named_beside(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .filter_map(|line| line.trim_start().strip_prefix("///"))
        .filter_map(|line| line.trim_start().strip_prefix("<reference"))
        .filter_map(|line| line.split_once("path=")?.1.split(['"', '\'']).nth(1))
}

struct Search<'a> {
    dir: &'a Path,
    folders: &'a mut BTreeMap<PathBuf, Vec<(PathBuf, bool)>>,
    known: HashSet<&'a str>,
    made: Option<&'a Reads>,
    found: BTreeSet<PathBuf>,
    read: BTreeMap<PathBuf, bool>,
}

impl Search<'_> {
    fn is_new(&self, path: &Path) -> bool {
        let Ok(name) = path.strip_prefix(self.dir) else {
            return false;
        };
        let name = name.to_string_lossy().replace('\\', "/");
        !self.known.contains(name.as_str()) && !self.made.is_some_and(|made| made.file(&name))
    }

    fn take(&mut self, path: PathBuf) {
        let mut left = vec![path];
        while let Some(path) = left.pop() {
            if self.found.len() >= MOST || !self.is_new(&path) || !self.found.insert(path.clone()) {
                continue;
            }
            if name_of(&path).ends_with(".d.ts") {
                let text = rasp_write::read_to_string(&path).unwrap_or_default();
                let beside = path.parent().unwrap_or(self.dir);
                let named = named_beside(&text).map(|name| without_parents(&beside.join(name)));
                left.extend(named.filter(|path| path.is_file()));
            }
        }
    }

    fn sources_in(&mut self, folder: PathBuf, without: &BTreeSet<PathBuf>, takes_scripts: bool) {
        let mut left = vec![folder];
        while let Some(folder) = left.pop() {
            if without.contains(&folder) {
                continue;
            }
            let inside = self.folders.entry(folder).or_insert_with_key(|folder| {
                let paths = listed(folder).into_iter();
                let paths = paths
                    .filter(|path| !NEVER.contains(&name_of(path).as_str()) && !path.is_symlink());
                paths.map(|path| (path.clone(), path.is_dir())).collect()
            });
            let mut sources = Vec::new();
            for (path, is_folder) in inside {
                let name = name_of(path);
                let ends = |all: &[&str]| all.iter().any(|end| name.ends_with(end));
                if *is_folder {
                    left.push(path.clone());
                } else if ends(&SOURCES) || takes_scripts && ends(&SCRIPTS) {
                    sources.push(path.clone());
                }
            }
            for path in sources {
                self.take(path);
            }
        }
    }

    fn settings(&mut self, path: &Path) -> bool {
        if let Some(known) = self.read.get(path) {
            return *known;
        }
        _ = self.read.insert(path.to_path_buf(), false);
        let text = rasp_write::read_to_string(path).unwrap_or_default();
        let Some(json) = crate::lenient_json::parse(&text) else {
            return false;
        };
        let beside = path.parent().unwrap_or(self.dir);
        let at = |name: &str| without_parents(&beside.join(name));
        let references = json.get("references").and_then(Value::as_array);
        let references = references.into_iter().flatten();
        let references = references.filter_map(|one| one.get("path")?.as_str());
        let extended = strings(&json, "extends");
        let extended = extended.into_iter().map(|name| (name, true));
        let mut takes_scripts = name_of(path).starts_with("jsconfig");
        for (name, is_base) in extended.chain(references.map(|name| (name, false))) {
            let places = [
                at(name),
                at(&format!("{name}.json")),
                at(name).join(OF_A_FOLDER),
            ];
            let other = places.into_iter().find(|path| path.is_file());
            let Some(other) = other.filter(|_| !is_base || name.starts_with('.')) else {
                continue;
            };
            if self.is_new(&other) {
                _ = self.found.insert(other.clone());
            }
            takes_scripts |= self.settings(&other) && is_base;
        }
        let options = json.get("compilerOptions");
        let option = |name: &str| options.and_then(|options| options.get(name));
        let is_on = |name: &str| option(name).and_then(Value::as_bool);
        takes_scripts = is_on("allowJs")
            .or_else(|| is_on("checkJs"))
            .unwrap_or(takes_scripts);
        let excluded = strings(&json, "exclude");
        let made = ["outDir", "declarationDir"].into_iter();
        let made = made.filter_map(|name| Some(at(option(name)?.as_str()?)));
        let without: BTreeSet<PathBuf> = made
            .chain(excluded.into_iter().filter_map(whole_folder).map(at))
            .filter(|folder| folder != beside)
            .collect();
        let base = option("baseUrl").and_then(Value::as_str).unwrap_or(".");
        let mapped = option("paths").and_then(Value::as_object);
        let mapped = mapped.into_iter().flat_map(serde_json::Map::values);
        let mapped = mapped.filter_map(Value::as_array).flatten();
        let mapped = mapped.filter_map(Value::as_str);
        let mapped = mapped.map(|name| at(base).join(before_a_star(name)));
        let named = ["files", "include"]
            .into_iter()
            .flat_map(|part| strings(&json, part))
            .map(|name| at(before_a_star(name)))
            .chain(mapped.map(|path| without_parents(&path)));
        for name in named {
            if beside.starts_with(&name) || !name.starts_with(self.dir) {
                continue;
            }
            if name.is_file() {
                self.take(name);
            } else {
                self.sources_in(name, &without, takes_scripts);
            }
        }
        _ = self.read.insert(path.to_path_buf(), takes_scripts);
        takes_scripts
    }
}

fn of_prisma(folder: &Path) -> Option<PathBuf> {
    let client = dunce::canonicalize(folder.join("node_modules/@prisma/client")).ok()?;
    let types = client.parent()?.parent()?.join(OF_PRISMA);
    types.is_file().then_some(types)
}

fn writes_the_client(node: &Node) -> bool {
    let spec = &node.spec;
    let mut made = spec.outputs.iter().chain(&spec.creates);
    made.any(|path| {
        path.split('/')
            .any(|part| matches!(part, ".prisma" | "@prisma"))
    }) || spec
        .run
        .as_deref()
        .is_some_and(|run| run.contains("prisma generate"))
}

pub(super) fn add(around: &Around, all: &mut Vec<u8>, node: &Node, read: &[(&Path, &Content)]) {
    let made = Reads::new(&node.spec.outputs, &[], false).ok();
    let made = made.as_ref().filter(|_| !node.spec.outputs.is_empty());
    let mut folders = BTreeMap::new();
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
            folders: &mut folders,
            known: content.files.iter().map(String::as_str).collect(),
            made: made.filter(|_| *dir == node.dir),
            found: BTreeSet::new(),
            read: BTreeMap::new(),
        };
        for path in settings {
            _ = search.settings(path);
        }
        for path in search.found {
            programs::add_file(around, all, &path);
        }
    }
    if writes_the_client(node) {
        return;
    }
    let above = node.dir.ancestors();
    let above = above.take_while(|folder| folder.starts_with(around.top()));
    for types in above.filter_map(of_prisma) {
        programs::add_file(around, all, &types);
    }
}
