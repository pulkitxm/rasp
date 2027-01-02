use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsString;
use std::hash::Hash;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, PoisonError};

use serde_json::Value as Json;

use super::above::{expanded, keys_of};
use super::manifests::{self, Format, Project};
use super::names::Names;
use super::{
    Alias, Direct, Known, Listed, Mentions, every_file, folder_of, found_at, holds_a_package,
    package_of, read, real,
};
use crate::workspaces::{self, Upstream, Workspace, detect};

#[derive(Debug)]
pub(super) struct Aliases {
    pub(super) manifest: PathBuf,
    is_of_another: bool,
    pub(super) all: Vec<Alias>,
}

impl Aliases {
    pub(super) fn of(manifest: &Path, is_of_another: bool, aliases: &[Alias]) -> Self {
        let resolved = aliases.iter().filter_map(|alias| {
            let text = alias.target.to_string_lossy().into_owned();
            let target = found_at(Path::new(""), &text)?;
            Some(Alias {
                target,
                ..alias.clone()
            })
        });
        Self {
            manifest: manifest.to_path_buf(),
            is_of_another,
            all: resolved.collect(),
        }
    }
}

#[derive(Debug)]
pub(super) struct Understood {
    text: String,
    depth: Option<usize>,
    pub(super) mentions: Mentions,
    pub(super) patches: Option<String>,
}

impl Understood {
    fn of(format: Format, (path, depth): (&Path, Option<usize>), text: &str) -> Self {
        let mut mentions = Mentions::at(&folder_of(path));
        mentions.is_outside = depth.is_none();
        mentions.depth = depth.unwrap_or_default();
        manifests::read(format, text, &mut mentions);
        let may_patch =
            matches!(format, Format::Node) && manifests::leads_out(text, mentions.depth);
        Self {
            text: text.to_owned(),
            depth,
            patches: may_patch.then(|| manifests::patch_folder(text)).flatten(),
            mentions,
        }
    }
}

#[derive(Debug)]
pub(super) struct Whole {
    pub(super) workspace: Workspace,
    pub(super) names: BTreeMap<String, usize>,
    pub(super) folders: Vec<Arc<Upstream>>,
    pub(super) at: BTreeMap<PathBuf, usize>,
    pub(super) shared: Vec<PathBuf>,
}

#[derive(Debug, Default)]
pub(super) struct Members {
    pub(super) known: BTreeMap<String, (PathBuf, Vec<String>)>,
    pub(super) nameless: Vec<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Group {
    Node,
    NodeOutside,
    Composer,
}

type Shelf<K, V> = HashMap<K, V>;
type Tree = BTreeMap<String, Vec<PathBuf>>;

pub(super) type KeyOfFolder = (OsString, Option<OsString>, Listed);

#[derive(Debug, Default)]
pub(super) struct Memory {
    pub(super) folders: Shelf<KeyOfFolder, Arc<Direct>>,
    pub(super) manifests: Shelf<PathBuf, Arc<[PathBuf]>>,
    pub(super) names: Shelf<PathBuf, Arc<Names>>,
    files: Shelf<PathBuf, Arc<[PathBuf]>>,
    texts: Shelf<PathBuf, Option<Arc<str>>>,
    tables: Shelf<PathBuf, Option<Arc<toml::Table>>>,
    scripts: Shelf<PathBuf, (Arc<Understood>, Arc<Aliases>)>,
    modules: Shelf<PathBuf, Arc<Aliases>>,
    carried: Shelf<PathBuf, Arc<[PathBuf]>>,
    used: Shelf<(PathBuf, PathBuf, bool), Arc<[usize]>>,
    packages: Shelf<(PathBuf, PathBuf), PathBuf>,
    workspaces: Shelf<PathBuf, Option<Arc<Whole>>>,
    declared: Shelf<PathBuf, bool>,
    members: Shelf<(PathBuf, Group), Arc<Members>>,
    dart: Shelf<PathBuf, Arc<[(String, PathBuf)]>>,
    gradle: Shelf<PathBuf, Arc<BTreeMap<String, PathBuf>>>,
    maven: Shelf<PathBuf, Arc<Tree>>,
    solutions: Shelf<PathBuf, bool>,
}

fn whole(folder: &Path) -> Option<Whole> {
    let workspace = Workspace::rooted_at(folder.to_path_buf()).ok()?;
    let packages = || workspace.packages.iter().enumerate();
    Some(Whole {
        names: packages()
            .map(|(index, package)| (package.name.clone(), index))
            .collect(),
        at: packages()
            .map(|(index, package)| (workspace.abs(package), index))
            .collect(),
        folders: workspace.folders(),
        shared: workspaces::global_files(&workspace.root)
            .into_iter()
            .map(|(_, path)| path)
            .collect(),
        workspace,
    })
}

fn members(paths: Vec<PathBuf>, manifest: &str, parts: &[&str]) -> Members {
    let mut found = Members::default();
    for path in paths {
        let Some(text) = read(&path.join(manifest)) else {
            if manifest == "composer.json" && holds_a_package(&path) {
                found.nameless.push(path);
            }
            continue;
        };
        let json = crate::lenient_json::parse(&text);
        let name = json.as_ref().and_then(|json| json.get("name")?.as_str());
        match (&json, name) {
            (Some(json), Some(name)) => {
                let needs = keys_of(json, parts);
                drop(found.known.insert(name.to_owned(), (path, needs)));
            }
            _ => found.nameless.push(path),
        }
    }
    found
}

fn project_at(path: &Path) -> Option<(PathBuf, Project)> {
    let path = if path.is_dir() {
        path.join("pom.xml")
    } else {
        path.to_path_buf()
    };
    let path = real(&path)?;
    let project = manifests::project_of_maven(&read(&path)?);
    Some((path, project))
}

fn tree_of_maven(start: &Path) -> Tree {
    let mut found = Tree::new();
    let mut left = vec![start.to_path_buf()];
    let mut seen = BTreeSet::new();
    while let Some(path) = left.pop() {
        let Some((path, project)) = project_at(&path) else {
            continue;
        };
        if seen.insert(path.clone()) {
            let folder = path.parent().map_or_default(Path::to_path_buf);
            left.extend(project.modules.iter().map(|module| folder.join(module)));
            found.entry(project.artifact).or_default().push(folder);
        }
    }
    found
}

pub(super) const PARTS_OF_NODE: [&str; 4] = [
    "dependencies",
    "devDependencies",
    "peerDependencies",
    "optionalDependencies",
];

pub(super) const PARTS_OF_COMPOSER: [&str; 2] = ["require", "require-dev"];

impl Known {
    fn once<K: Clone + Eq + Hash, V: Clone>(
        &self,
        place: fn(&mut Memory) -> &mut Shelf<K, V>,
        key: &K,
        make: impl FnOnce() -> V,
    ) -> V {
        if let Some(known) = self.memory(|memory| place(memory).get(key).cloned()) {
            return known;
        }
        let value = make();
        drop(self.memory(|memory| place(memory).insert(key.clone(), value.clone())));
        value
    }

    pub(super) fn files_of(&self, folder: &Path) -> Arc<[PathBuf]> {
        self.once(
            |memory| &mut memory.files,
            &folder.to_path_buf(),
            || every_file(folder, &BTreeSet::new()).into(),
        )
    }

    pub(super) fn text(&self, path: &Path) -> Option<Arc<str>> {
        let path = path.to_path_buf();
        self.once(
            |memory| &mut memory.texts,
            &path,
            || read(&path).map(Arc::from),
        )
    }

    pub(super) fn table(&self, path: &Path) -> Option<Arc<toml::Table>> {
        let path = path.to_path_buf();
        self.once(
            |memory| &mut memory.tables,
            &path,
            || Some(Arc::new(self.text(&path)?.parse().ok()?)),
        )
    }

    pub(super) fn understood(
        &self,
        format: Format,
        (path, depth): (&Path, Option<usize>),
        text: &str,
    ) -> Arc<Understood> {
        let kept = || {
            self.understood
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
        };
        let before = kept().get(path).cloned();
        if let Some(before) = before.filter(|known| known.depth == depth && known.text == text) {
            return before;
        }
        let found = Arc::new(Understood::of(format, (path, depth), text));
        drop(kept().insert(path.to_path_buf(), Arc::clone(&found)));
        found
    }

    pub(super) fn script(
        &self,
        path: &Path,
        make: impl FnOnce() -> Arc<Understood>,
    ) -> (Arc<Understood>, Arc<Aliases>) {
        self.once(
            |memory| &mut memory.scripts,
            &path.to_path_buf(),
            || {
                let understood = make();
                let aliases = Aliases::of(path, true, &understood.mentions.aliases);
                (understood, Arc::new(aliases))
            },
        )
    }

    pub(super) fn modules(&self, path: &Path, make: impl FnOnce() -> Vec<Alias>) -> Arc<Aliases> {
        self.once(
            |memory| &mut memory.modules,
            &path.to_path_buf(),
            || Arc::new(Aliases::of(path, true, &make())),
        )
    }

    pub(super) fn carried(
        &self,
        folder: &Path,
        make: impl FnOnce() -> Arc<[PathBuf]>,
    ) -> Arc<[PathBuf]> {
        self.once(|memory| &mut memory.carried, &folder.to_path_buf(), make)
    }

    pub(super) fn used(&self, folder: &Path, aliases: &Aliases) -> Arc<[usize]> {
        let key = (
            folder.to_path_buf(),
            aliases.manifest.clone(),
            aliases.is_of_another,
        );
        self.once(
            |memory| &mut memory.used,
            &key,
            || {
                let names = self.names_in(folder);
                let all = aliases.all.iter().enumerate();
                all.filter(|(_, alias)| names.has(alias))
                    .map(|(index, _)| index)
                    .collect()
            },
        )
    }

    pub(super) fn package(&self, target: &Path, base: &Path) -> PathBuf {
        let key = (target.to_path_buf(), base.to_path_buf());
        self.once(
            |memory| &mut memory.packages,
            &key,
            || package_of(target, base),
        )
    }

    pub(super) fn declares(&self, folder: &Path) -> bool {
        self.once(
            |memory| &mut memory.declared,
            &folder.to_path_buf(),
            || detect::declares(folder),
        )
    }

    pub(super) fn whole(&self, folder: &Path) -> Option<Arc<Whole>> {
        self.once(
            |memory| &mut memory.workspaces,
            &folder.to_path_buf(),
            || whole(folder).map(Arc::new),
        )
    }

    pub(super) fn members_of_node(&self, folder: &Path, group: Group) -> Arc<Members> {
        self.once(
            |memory| &mut memory.members,
            &(folder.to_path_buf(), group),
            || {
                let patterns = manifests::members_of_node(folder);
                let is_wanted = |pattern: &&String| {
                    group == Group::Node || pattern.split('/').any(|part| part == "..")
                };
                let wanted = patterns.iter().filter(is_wanted);
                let paths = wanted.flat_map(|pattern| expanded(folder, pattern));
                Arc::new(members(paths.collect(), "package.json", &PARTS_OF_NODE))
            },
        )
    }

    pub(super) fn members_of_composer(&self, folder: &Path, url: &str) -> Arc<Members> {
        self.once(
            |memory| &mut memory.members,
            &(folder.join(url), Group::Composer),
            || {
                let paths = expanded(folder, url);
                Arc::new(members(paths, "composer.json", &PARTS_OF_COMPOSER))
            },
        )
    }

    pub(super) fn members_of_dart(
        &self,
        folder: &Path,
        make: impl FnOnce() -> Vec<(String, PathBuf)>,
    ) -> Arc<[(String, PathBuf)]> {
        self.once(
            |memory| &mut memory.dart,
            &folder.to_path_buf(),
            || make().into(),
        )
    }

    pub(super) fn projects_of_gradle(
        &self,
        settings: &Path,
        make: impl FnOnce() -> BTreeMap<String, PathBuf>,
    ) -> Arc<BTreeMap<String, PathBuf>> {
        self.once(
            |memory| &mut memory.gradle,
            &settings.to_path_buf(),
            || Arc::new(make()),
        )
    }

    pub(super) fn tree_of_maven(&self, start: &Path) -> Arc<Tree> {
        self.once(
            |memory| &mut memory.maven,
            &start.to_path_buf(),
            || Arc::new(tree_of_maven(start)),
        )
    }

    pub(super) fn holds_a_solution(&self, folder: &Path) -> bool {
        self.once(
            |memory| &mut memory.solutions,
            &folder.to_path_buf(),
            || {
                let entries = rasp_write::folder_if_allowed(folder);
                let mut paths = entries.iter().map(std::fs::DirEntry::path);
                paths.any(|path| super::above::is_a_solution(&path))
            },
        )
    }
}

pub(super) fn needs_of(text: &str, parts: &[&str]) -> Option<Vec<String>> {
    let json: Json = crate::lenient_json::parse(text)?;
    Some(keys_of(&json, parts))
}

const SHARED_BY_ALL: [&str; 20] = [
    "/Applications",
    "/Library",
    "/Users",
    "/home",
    "/mnt",
    "/opt",
    "/private",
    "/private/tmp",
    "/private/var",
    "/root",
    "/run",
    "/snap",
    "/srv",
    "/tmp",
    "/usr/local",
    "/usr/local/include",
    "/usr/local/lib",
    "/var",
    "/var/lib",
    "/var/tmp",
];

const OF_THE_SYSTEM: [&str; 14] = [
    "/System",
    "/bin",
    "/boot",
    "/dev",
    "/etc",
    "/lib",
    "/lib32",
    "/lib64",
    "/nix",
    "/private/etc",
    "/proc",
    "/sbin",
    "/sys",
    "/usr",
];

fn named_by_windows(names: &[&str]) -> Vec<PathBuf> {
    let found = names.iter().filter_map(std::env::var_os);
    found
        .filter_map(|folder| real(Path::new(&folder)))
        .collect()
}

static PERSONAL: LazyLock<Vec<PathBuf>> = LazyLock::new(|| {
    let folders = [Some(std::env::temp_dir()), std::env::home_dir()];
    let named = folders
        .into_iter()
        .flatten()
        .filter_map(|folder| real(&folder));
    named
        .chain(named_by_windows(&["ProgramData", "PUBLIC"]))
        .collect()
});

static SYSTEM: LazyLock<Vec<PathBuf>> = LazyLock::new(|| {
    let fixed = OF_THE_SYSTEM
        .iter()
        .filter_map(|folder| real(Path::new(folder)));
    fixed
        .chain(named_by_windows(&[
            "ProgramFiles",
            "ProgramFiles(x86)",
            "SystemRoot",
        ]))
        .collect()
});

pub(super) fn holds_a_personal_folder(path: &Path) -> bool {
    PERSONAL.iter().any(|folder| folder.starts_with(path))
}

pub(super) fn is_of_the_system(path: &Path, base: &Path, is_absolute: bool) -> bool {
    if path.starts_with(base) {
        return false;
    }
    let is_shared = path.parent().is_none()
        || holds_a_personal_folder(path)
        || SHARED_BY_ALL.iter().any(|folder| path == Path::new(folder));
    let is_inside = |folder: &PathBuf| path.starts_with(folder) && !base.starts_with(folder);
    is_shared && (is_absolute || !base.starts_with(path))
        || !path.starts_with("/usr/local") && SYSTEM.iter().any(is_inside)
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use std::path::Path;

    use super::is_of_the_system;

    #[test]
    fn only_what_all_share_is_left_out() {
        let base = Path::new("/home/dev/shop");
        let is_left_out = |path: &str| is_of_the_system(Path::new(path), base, true);
        for path in [
            "/",
            "/home",
            "/opt",
            "/run",
            "/usr",
            "/usr/include",
            "/var",
            "/etc/x",
        ] {
            assert!(is_left_out(path), "{path}");
        }
        for path in [
            "/home/dev/far",
            "/home/dev/shop/far",
            "/mnt/far",
            "/opt/far",
            "/run/far",
            "/srv/far",
            "/usr/local/far",
            "/var/far",
        ] {
            assert!(!is_left_out(path), "{path}");
        }
        assert!(!is_of_the_system(
            Path::new("/opt"),
            Path::new("/opt/shop"),
            false
        ));
    }
}
