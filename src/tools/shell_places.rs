use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, PoisonError};

const LONGEST_PATH: usize = 4096;

const SEPARATORS: &[char] = if cfg!(windows) { &['/', '\\'] } else { &['/'] };

const UP: &str = "..";

pub(super) struct Places {
    root: PathBuf,
    rels: HashSet<String>,
    tree: Mutex<Tree>,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Place {
    Folder(usize),
    Script(usize),
    Outside(PathBuf),
}

#[derive(Default)]
struct Folder {
    real: PathBuf,
    above: Option<usize>,
    entries: HashMap<String, Vec<(String, Entry)>>,
    listed: bool,
    is_closed: bool,
    has_letters_beyond_ascii: bool,
}

#[derive(Clone, PartialEq, Eq)]
enum Entry {
    Known(Place),
    Link,
}

#[derive(Default)]
struct Part {
    ends: bool,
    below: BTreeMap<String, BTreeMap<String, usize>>,
    unusual: BTreeSet<String>,
}

struct Wanted {
    parts: Vec<Part>,
}

struct Tree {
    folders: Vec<Folder>,
    by_real_path: HashMap<PathBuf, usize>,
    asked: HashMap<PathBuf, Option<Place>>,
}

fn folded(name: &str) -> String {
    name.to_lowercase()
}

fn is_unusual(name: &str) -> bool {
    !name.is_ascii() || cfg!(windows) && (name.contains('~') || name.ends_with(['.', ' ']))
}

impl Wanted {
    fn new() -> Self {
        Self {
            parts: vec![Part::default()],
        }
    }

    fn add(&mut self, path: &str) {
        let below = path.trim_start_matches(SEPARATORS);
        if below.len() > LONGEST_PATH || (cfg!(windows) && below.contains(':')) {
            return;
        }
        let mut parts: Vec<&str> = Vec::new();
        for part in Path::new(below).components() {
            match part {
                Component::ParentDir if cfg!(windows) && parts.last().is_some_and(|p| *p != UP) => {
                    _ = parts.pop();
                }
                Component::ParentDir => parts.push(UP),
                Component::Normal(name) => parts.extend(name.to_str()),
                _ => {}
            }
        }
        let last = parts.into_iter().fold(0, |at, part| self.below(at, part));
        if let Some(last) = self.parts.get_mut(last) {
            last.ends = true;
        }
    }

    fn below(&mut self, at: usize, name: &str) -> usize {
        let new = self.parts.len();
        let Some(part) = self.parts.get_mut(at) else {
            return at;
        };
        let key = folded(name);
        if is_unusual(name) {
            _ = part.unusual.insert(key.clone());
        }
        let same = part.below.entry(key).or_default();
        let below = *same.entry(name.to_owned()).or_insert(new);
        if below == new {
            self.parts.push(Part::default());
        }
        below
    }
}

impl Tree {
    fn new(root: &Path, rels: &[&str]) -> Self {
        let real = |path: &Path| crate::canonical::simple(path).ok();
        let mut tree = Self {
            folders: vec![Folder {
                real: real(root).unwrap_or_else(|| root.to_path_buf()),
                ..Folder::default()
            }],
            by_real_path: HashMap::new(),
            asked: HashMap::new(),
        };
        for (at, rel) in rels.iter().enumerate() {
            let (folder, name) = rel.rsplit_once('/').unwrap_or(("", rel));
            let folder = tree.folder_at(Path::new(folder));
            tree.add(folder, name, Entry::Known(Place::Script(at)));
            if let Some(path) = real(&root.join(rel)) {
                _ = tree.by_real_path.insert(path, at);
            }
        }
        tree
    }

    fn add(&mut self, folder: usize, name: &str, entry: Entry) {
        if let Some(folder) = self.folders.get_mut(folder) {
            folder.has_letters_beyond_ascii |= !name.is_ascii();
            let same = folder.entries.entry(folded(name)).or_default();
            let added = (name.to_owned(), entry);
            if !same.contains(&added) {
                same.push(added);
            }
        }
    }

    fn folder_in(&mut self, above: usize, name: &str) -> usize {
        let folder = self.folders.get(above);
        let same = folder.and_then(|folder| folder.entries.get(&folded(name)));
        let known = same.into_iter().flatten().find_map(|entry| match entry {
            (other, Entry::Known(Place::Folder(at))) if other == name => Some(*at),
            _ => None,
        });
        let real = folder.map(|folder| folder.real.join(name));
        if let Some(at) = known {
            return at;
        }
        let at = self.folders.len();
        self.folders.push(Folder {
            real: real.unwrap_or_default(),
            above: Some(above),
            ..Folder::default()
        });
        self.add(above, name, Entry::Known(Place::Folder(at)));
        at
    }

    fn folder_at(&mut self, rel: &Path) -> usize {
        rel.iter()
            .fold(0, |at, name| self.folder_in(at, &name.to_string_lossy()))
    }

    fn real_place(&mut self, path: PathBuf) -> Option<Place> {
        if let Some(place) = self.asked.get(&path) {
            return place.clone();
        }
        let place = crate::canonical::simple(&path).ok().and_then(|real| {
            if let Some(at) = self.by_real_path.get(&real) {
                return Some(Place::Script(*at));
            }
            if !real.is_dir() {
                return None;
            }
            let root = self.folders.first().map(|root| root.real.clone());
            let inside =
                root.and_then(|root| Some(real.strip_prefix(root).ok()?.to_str()?.to_owned()));
            Some(inside.map_or(Place::Outside(real), |rel| {
                Place::Folder(self.folder_at(Path::new(&rel)))
            }))
        });
        drop(self.asked.insert(path, place.clone()));
        place
    }

    fn list(&mut self, at: usize) {
        let Some(folder) = self.folders.get_mut(at).filter(|folder| !folder.listed) else {
            return;
        };
        folder.listed = true;
        let real = folder.real.clone();
        let entries = match rasp_write::list(&real) {
            Ok(entries) => entries,
            Err(error) => {
                folder.is_closed = error.kind() != std::io::ErrorKind::NotFound;
                return;
            }
        };
        for entry in entries {
            let name = entry.file_name();
            let (Some(name), Ok(kind)) = (name.to_str(), entry.file_type()) else {
                continue;
            };
            if kind.is_symlink() {
                self.add(at, name, Entry::Link);
            } else if kind.is_dir() {
                _ = self.folder_in(at, name);
            } else if let Some(script) = self.by_real_path.get(&real.join(name)) {
                self.add(at, name, Entry::Known(Place::Script(*script)));
            }
        }
    }

    fn next(&mut self, at: usize, part: &Part) -> Vec<(usize, Place)> {
        self.list(at);
        let Some(folder) = self.folders.get(at) else {
            return Vec::new();
        };
        let by_part = part.below.len() < folder.entries.len();
        let keys: Vec<&String> = if by_part {
            part.below.keys().collect()
        } else {
            folder.entries.keys().collect()
        };
        let mut entries = Vec::new();
        for key in keys {
            if let (Some(same), Some(names)) = (folder.entries.get(key), part.below.get(key)) {
                entries.extend(same.iter().map(|entry| (names, entry.clone())));
            }
        }
        let (real, above, is_closed) = (folder.real.clone(), folder.above, folder.is_closed);
        let beyond_ascii = folder.has_letters_beyond_ascii;
        let mut next = Vec::new();
        for (names, (name, entry)) in entries {
            let place = match entry {
                Entry::Known(place) => Some(place),
                Entry::Link => self.real_place(real.join(&name)),
            };
            if let Some(place) = place {
                next.extend(names.values().map(|below| (*below, place.clone())));
            }
        }
        for below in part.below.get(UP).into_iter().flat_map(BTreeMap::values) {
            let place = above.map(Place::Folder);
            let place = place.or_else(|| self.real_place(real.join(UP)));
            next.extend(place.map(|place| (*below, place)));
        }
        let unusual = |key: &String| part.unusual.contains(key) && (key.is_ascii() || beyond_ascii);
        let asked = part.below.iter();
        let asked = asked.filter(|(key, _)| *key != UP && (is_closed || unusual(key)));
        for (name, below) in asked.flat_map(|(_, names)| names) {
            let place = self.real_place(real.join(name));
            next.extend(place.map(|place| (*below, place)));
        }
        next
    }

    fn follow(&mut self, wanted: &Wanted, starts: BTreeSet<Place>) -> BTreeSet<Place> {
        let mut found = BTreeSet::new();
        let mut pending: Vec<(usize, Place)> = starts.into_iter().map(|place| (0, place)).collect();
        let mut seen: HashSet<(usize, Place)> = pending.iter().cloned().collect();
        while let Some((at, place)) = pending.pop() {
            let Some(part) = wanted.parts.get(at) else {
                continue;
            };
            let next = match &place {
                Place::Script(_) => Vec::new(),
                Place::Folder(folder) => self.next(*folder, part),
                Place::Outside(folder) => {
                    let names = part.below.values().flatten();
                    names
                        .filter_map(|(name, below)| {
                            Some((*below, self.real_place(folder.join(name))?))
                        })
                        .collect()
                }
            };
            pending.extend(next.into_iter().filter(|step| seen.insert(step.clone())));
            if part.ends {
                _ = found.insert(place);
            }
        }
        found
    }

    fn start(&mut self, folder: &str) -> BTreeSet<Place> {
        if names_a_machine(folder) && cfg!(windows) {
            return BTreeSet::new();
        }
        let path = Path::new(folder);
        if path.has_root() || path.is_absolute() {
            return self.real_place(path.to_path_buf()).into_iter().collect();
        }
        let mut wanted = Wanted::new();
        wanted.add(folder);
        self.follow(&wanted, BTreeSet::from([Place::Folder(0)]))
    }
}

impl Places {
    pub(super) fn new<'a>(root: &Path, rels: impl Iterator<Item = &'a str>) -> Self {
        let rels: Vec<&str> = rels.collect();
        Self {
            root: root.to_path_buf(),
            tree: Mutex::new(Tree::new(root, &rels)),
            rels: rels.into_iter().map(str::to_owned).collect(),
        }
    }

    pub(super) fn holds(&self, rel: &str) -> bool {
        self.rels.contains(rel)
    }

    pub(super) fn named<'a>(
        &self,
        folders: impl IntoIterator<Item = &'a str>,
        paths: impl IntoIterator<Item = &'a str>,
    ) -> BTreeSet<usize> {
        let mut wanted = Wanted::new();
        let mut found = BTreeSet::new();
        let mut climbs = Vec::new();
        let mut tree = self.tree.lock().unwrap_or_else(PoisonError::into_inner);
        for path in paths {
            wanted.add(path);
            if cfg!(windows) && path.starts_with(UP) {
                climbs.push(path);
            }
            if cfg!(unix) && path.starts_with('/') && path.len() <= LONGEST_PATH {
                found.extend(tree.real_place(PathBuf::from(path)));
            }
        }
        let mut joined = Wanted::new();
        let mut starts = BTreeSet::new();
        for folder in folders {
            starts.extend(tree.start(folder));
            if !Path::new(folder).has_root() {
                for path in &climbs {
                    joined.add(&format!("{folder}/{path}"));
                }
            }
        }
        found.extend(tree.follow(&wanted, starts));
        found.extend(tree.follow(&joined, BTreeSet::from([Place::Folder(0)])));
        drop(tree);
        let script = |place| match place {
            Place::Script(at) => Some(at),
            Place::Folder(_) | Place::Outside(_) => None,
        };
        found.into_iter().filter_map(script).collect()
    }

    pub(super) fn is_on_disk(&self, path: &str) -> bool {
        let below = Path::new(path.trim_start_matches(SEPARATORS));
        let leaves =
            below.has_root() || matches!(below.components().next(), Some(Component::Prefix(_)));
        let absolute = (cfg!(unix) && path.starts_with('/')).then(|| PathBuf::from(path));
        let paths = absolute
            .into_iter()
            .chain((!leaves).then(|| self.root.join(below)));
        let mut tree = self.tree.lock().unwrap_or_else(PoisonError::into_inner);
        paths
            .filter(|path| rasp_write::is_file(path))
            .any(|path| matches!(tree.real_place(path), Some(Place::Script(_))))
    }
}

fn names_a_machine(path: &str) -> bool {
    let after = path.trim_start().strip_prefix(['/', '\\']);
    after.is_some_and(|rest| rest.starts_with(['/', '\\']))
}

#[cfg(test)]
mod tests {
    use super::{Places, names_a_machine};

    #[test]
    fn a_path_in_a_comment_never_leads_to_another_machine() {
        let places = Places::new(".".as_ref(), ["Cargo.toml"].into_iter());
        for path in ["//host/share/x.sh", "\\\\host\\share\\x.sh", "/x.sh"] {
            assert!(!places.is_on_disk(path), "{path}");
            assert!(places.named([""], [path]).is_empty(), "{path}");
        }
        assert!(places.is_on_disk("/Cargo.toml"));
        for folder in ["//host/share", "\\\\host\\share", "/\\host"] {
            assert!(names_a_machine(folder), "{folder}");
        }
        let plain = ["/usr/lib", "lib//x", "", "/"];
        assert!(!plain.into_iter().any(names_a_machine));
    }

    #[test]
    fn a_very_long_path_leads_nowhere() {
        let places = Places::new(".".as_ref(), ["Cargo.toml"].into_iter());
        let up_and_down = format!("{}Cargo.toml", "src/../".repeat(500));
        assert_eq!(places.named([""], [&*up_and_down]).len(), 1);
        let long = format!("{}Cargo.toml", "src/../".repeat(100_000));
        assert!(places.named([""], [&*long]).is_empty());
    }

    #[test]
    fn a_script_is_found_whatever_the_case_or_the_separators() {
        let places = Places::new(
            "nowhere".as_ref(),
            ["z/l/Lib.sh", "na\u{ef}ve/x.sh"].into_iter(),
        );
        assert_eq!(places.named(["z"], ["L//./lib.SH"]).len(), 1);
        assert_eq!(places.named(["", "z"], ["na\u{ef}ve/x.sh"]).len(), 1);
        let windows = [
            ("z\\l", "lib.sh"),
            ("z\\none\\..\\l", "lib.sh"),
            ("", "z\\l\\lib.sh"),
        ];
        for (folder, path) in windows {
            assert_eq!(
                places.named([folder], [path]).len(),
                usize::from(cfg!(windows))
            );
        }
    }

    #[test]
    fn a_climb_out_of_a_missing_folder_counts_only_where_the_system_allows_it() {
        let places = Places::new("nowhere".as_ref(), ["z/lib.sh"].into_iter());
        let found = places.named(["none"], ["../z/lib.sh"]);
        assert_eq!(found.len(), usize::from(cfg!(windows)));
    }

    #[cfg(unix)]
    #[test]
    fn a_place_reached_in_many_ways_is_walked_once() {
        let dir = tempfile::tempdir().unwrap();
        let deep = "\u{e9}/".repeat(100);
        let rels = ["z/lib.sh".to_owned(), format!("{deep}x.sh")];
        for rel in &rels {
            std::fs::create_dir_all(dir.path().join(rel).parent().unwrap()).unwrap();
            std::fs::write(dir.path().join(rel), "").unwrap();
        }
        for name in ["a", "A"] {
            drop(std::os::unix::fs::symlink(".", dir.path().join(name)));
        }
        let places = Places::new(dir.path(), rels.iter().map(String::as_str));
        let circle = format!("{}z/lib.sh", "a/".repeat(1000));
        assert_eq!(places.named([""], [&*circle]).len(), 1);
        assert_eq!(places.named([&*deep], ["x.sh"]).len(), 1);
        assert_eq!(places.named([""], [&*format!("{deep}x.sh")]).len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn links_are_followed_as_the_disk_does() {
        let dir = tempfile::tempdir().unwrap();
        let above = dunce::canonicalize(dir.path()).unwrap();
        let root = above.join("project");
        for folder in ["z/l", "p", "links", "vendor", "../out"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        let rels = ["p/a.sh", "z/l/lib.sh"];
        for file in rels {
            std::fs::write(root.join(file), "").unwrap();
        }
        for (target, link) in [
            ("z/l", "k"),
            ("k", "kk"),
            ("../z/l/lib.sh", "p/other.sh"),
            ("../z/l/lib.sh", "links/x.sh"),
            ("../z/l/lib.sh", "links/lib.sh"),
            ("../z", "vendor/current"),
            ("../project/z/l/lib.sh", "../out/x.sh"),
            ("../project", "../out/back"),
            ("missing", "broken"),
            ("circle", "circle"),
        ] {
            std::os::unix::fs::symlink(target, root.join(link)).unwrap();
        }
        let places = Places::new(&root, rels.into_iter());
        let at = |path: &str| root.join(path).to_str().unwrap().to_owned();
        let found = vec![
            (String::new(), "./z/l/lib.sh".to_owned()),
            ("z".to_owned(), "/l//lib.sh".to_owned()),
            ("p".to_owned(), "../z/l/../l/lib.sh".to_owned()),
            ("k".to_owned(), "lib.sh".to_owned()),
            (String::new(), "kk/lib.sh".to_owned()),
            (String::new(), "k/../l/lib.sh".to_owned()),
            ("p".to_owned(), "other.sh".to_owned()),
            (String::new(), "links/x.sh".to_owned()),
            (String::new(), "links/lib.sh".to_owned()),
            (String::new(), "vendor/current/l/lib.sh".to_owned()),
            (String::new(), "../project/z/l/lib.sh".to_owned()),
            (String::new(), "../out/x.sh".to_owned()),
            ("../out".to_owned(), "back/z/l/lib.sh".to_owned()),
            (at("z/l"), "lib.sh".to_owned()),
            (at("../out"), "x.sh".to_owned()),
            ("nowhere".to_owned(), at("k/lib.sh")),
            ("nowhere".to_owned(), at("../out/x.sh")),
        ];
        for (folder, path) in found {
            let named = places.named([&*folder], [&*path]);
            assert_eq!(
                named.into_iter().collect::<Vec<_>>(),
                [1],
                "{folder} {path}"
            );
        }
        for (folder, path) in [
            ("p", "lib.sh"),
            ("", "broken"),
            ("circle", "lib.sh"),
            ("", "z/none/../l/lib.sh"),
        ] {
            assert!(places.named([folder], [path]).is_empty(), "{folder} {path}");
        }
    }
}
