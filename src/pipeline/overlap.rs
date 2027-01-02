use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use sha2::{Digest as _, Sha256};

use super::cache::{Reads, Record, plain};
use super::graph::{Node, with_outputs};
use crate::config::Config;
use crate::output::hex;

#[derive(Debug)]
struct Group {
    levels_up: usize,
    top: PathBuf,
    wanted: Rc<Reads>,
}

#[derive(Debug)]
struct Area {
    node: usize,
    wanted: Rc<Reads>,
}

#[derive(Debug, Default)]
struct Producers {
    nodes: Vec<Node>,
    users: Vec<Vec<usize>>,
    areas: HashMap<PathBuf, Vec<Area>>,
}

fn with_its_folder(output: &str) -> ((usize, PathBuf), String) {
    let (sign, pattern) = output
        .strip_prefix('!')
        .map_or(("", output), |rest| ("!", rest));
    let pattern = plain(pattern);
    let path = Path::new(&pattern);
    if path.has_root() {
        let top = path.ancestors().last().unwrap_or(path).to_path_buf();
        let below = pattern.trim_start_matches(&*top.to_string_lossy());
        return ((0, top), format!("{sign}{}", plain(below)));
    }
    let mut below = pattern.as_str();
    let mut levels_up = 0;
    while let Some(rest) = below.strip_prefix("../") {
        below = rest;
        levels_up += 1;
    }
    if below == ".." {
        below = "**";
        levels_up += 1;
    }
    ((levels_up, PathBuf::new()), format!("{sign}{below}"))
}

fn groups(outputs: &[String]) -> Vec<Group> {
    let mut groups: BTreeMap<(usize, PathBuf), Vec<String>> = BTreeMap::new();
    for output in outputs {
        let (folder, pattern) = with_its_folder(output);
        groups.entry(folder).or_default().push(pattern);
    }
    groups
        .into_iter()
        .filter_map(|((levels_up, top), patterns)| {
            Some(Group {
                levels_up,
                top,
                wanted: Rc::new(Reads::new(&patterns, &[], false).ok()?),
            })
        })
        .collect()
}

fn real(folder: &Path) -> PathBuf {
    dunce::canonicalize(folder).unwrap_or_else(|_| crate::canonical::without_parents(folder))
}

fn follow<'a>(
    own: usize,
    next: impl Fn(usize) -> Option<&'a Vec<usize>>,
    related: &mut BTreeSet<usize>,
) {
    let mut queue = vec![own];
    while let Some(index) = queue.pop() {
        let found = next(index).into_iter().flatten().copied();
        queue.extend(found.filter(|found| related.insert(*found)));
    }
}

impl Producers {
    fn new(root: &Path, config: &Config) -> Self {
        let mut producers = config
            .tasks
            .values()
            .filter(|task| !task.outputs.is_empty());
        let has_others = match (producers.next(), producers.next()) {
            (Some(only), None) => only.per_package(),
            (only, _) => only.is_some(),
        };
        if !has_others {
            return Self::default();
        }
        let nodes = with_outputs(root, config);
        let mut users = vec![Vec::new(); nodes.len()];
        let mut areas: HashMap<PathBuf, Vec<Area>> = HashMap::new();
        let mut folders: HashMap<&Path, PathBuf> = HashMap::new();
        let mut known: HashMap<&str, Vec<Group>> = HashMap::new();
        for (index, node) in nodes.iter().enumerate() {
            for dep in &node.deps {
                if let Some(users) = users.get_mut(*dep) {
                    users.push(index);
                }
            }
            if node.spec.outputs.is_empty() {
                continue;
            }
            let folder = folders.entry(&node.dir).or_insert_with(|| real(&node.dir));
            let groups = known
                .entry(&node.task)
                .or_insert_with(|| groups(&node.spec.outputs));
            for group in groups {
                if let Some(above) = folder.ancestors().nth(group.levels_up) {
                    areas.entry(above.join(&group.top)).or_default().push(Area {
                        node: index,
                        wanted: Rc::clone(&group.wanted),
                    });
                }
            }
        }
        Self {
            nodes,
            users,
            areas,
        }
    }

    fn related(&self, own: usize) -> BTreeSet<usize> {
        let mut related = BTreeSet::from([own]);
        let deps = |index| self.nodes.get(index).map(|node: &Node| &node.deps);
        follow(own, deps, &mut related);
        follow(own, |index| self.users.get(index), &mut related);
        related
    }

    fn others(&self, folder: &Path, related: &BTreeSet<usize>) -> Vec<(String, &Area)> {
        let mut others = Vec::new();
        for above in folder.ancestors() {
            let Some(areas) = self.areas.get(above) else {
                continue;
            };
            let below = folder.strip_prefix(above).unwrap_or(folder);
            let mut below = below.to_string_lossy().replace('\\', "/");
            if !below.is_empty() {
                below.push('/');
            }
            let areas = areas.iter().filter(|area| !related.contains(&area.node));
            others.extend(areas.map(|area| (below.clone(), area)));
        }
        others
    }

    fn why_not_stored(&self, node: &Node, record: &Record) -> Option<String> {
        let own = self.nodes.iter().position(|known| known.id == node.id)?;
        let related = self.related(own);
        let top = real(&node.dir);
        let mut last = None;
        let (name, other) = record
            .outputs
            .iter()
            .chain(record.links.keys())
            .chain(&record.empty_folders)
            .find_map(|name| {
                let (folder, file) = name.rsplit_once('/').unwrap_or(("", name));
                let others = match &mut last {
                    Some((known, others)) if *known == folder => others,
                    last => {
                        let others = self.others(&top.join(folder), &related);
                        &mut last.insert((folder, others)).1
                    }
                };
                let (_, area) = others
                    .iter()
                    .find(|(below, area)| area.wanted.file(&format!("{below}{file}")))?;
                Some((name, self.nodes.get(area.node)?))
            })?;
        let way_out = if other.task == node.task {
            "leave it out of `outputs` with a pattern that starts with `!`"
        } else {
            "name one of them in the `deps` of the other, or let them write different files"
        };
        Some(format!(
            "{} is not cached: its output {name} also matches the `outputs` of {}; {way_out}",
            node.id, other.id
        ))
    }
}

#[derive(Debug)]
pub(super) struct Overlaps<'a> {
    root: &'a Path,
    config: &'a Config,
    neighbours: OnceCell<String>,
    producers: OnceCell<Producers>,
}

impl<'a> Overlaps<'a> {
    pub(super) const fn new(root: &'a Path, config: &'a Config) -> Self {
        Self {
            root,
            config,
            neighbours: OnceCell::new(),
            producers: OnceCell::new(),
        }
    }

    pub(super) fn neighbours(&self) -> &str {
        self.neighbours.get_or_init(|| {
            let mut hasher = Sha256::new();
            for (name, task) in &self.config.tasks {
                let of_task = (name, &task.outputs, &task.deps, &task.workspaces);
                hasher.update(format!("{of_task:?}\n"));
            }
            hex(&hasher.finalize())
        })
    }

    pub(super) fn why_not_stored(&self, node: &Node, record: &Record) -> Option<String> {
        if node.spec.outputs.is_empty() {
            return None;
        }
        self.producers
            .get_or_init(|| Producers::new(self.root, self.config))
            .why_not_stored(node, record)
    }

    pub(super) fn is_outdated(&self, node: &Node, record: &Record) -> bool {
        !node.spec.outputs.is_empty()
            && record.neighbours != self.neighbours()
            && self.why_not_stored(node, record).is_some()
    }
}
