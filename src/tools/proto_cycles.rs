use std::collections::hash_map::Entry;
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};

use petgraph::Direction;
use petgraph::graph::{DiGraph, NodeIndex};
use petgraph::visit::EdgeRef as _;

use super::proto_names;
use super::proto_roots::Roots;

pub(super) struct Link {
    pub(super) path: String,
    pub(super) line: usize,
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) import: String,
}

#[derive(Default)]
pub(super) struct Cycles {
    pub(super) links: Vec<Link>,
    pub(super) unread: BTreeSet<PathBuf>,
}

pub(super) struct Imports {
    graph: DiGraph<PathBuf, proto_names::Import>,
    nodes: HashMap<PathBuf, NodeIndex>,
}

impl Imports {
    fn new(roots: &Roots, dir: &Path, files: impl IntoIterator<Item = PathBuf>) -> Self {
        let mut imports = Self {
            graph: DiGraph::new(),
            nodes: HashMap::new(),
        };
        let mut queue: Vec<NodeIndex> = Vec::new();
        for file in files {
            queue.extend(imports.add(file).1);
        }
        while let Some(node) = queue.pop() {
            let Some(file) = imports.graph.node_weight(node).cloned() else {
                continue;
            };
            for import in &roots.read(&file).imports {
                if let Some(imported) = roots.imported(dir, &file, &import.name) {
                    let (target, added) = imports.add(imported);
                    queue.extend(added);
                    _ = imports.graph.add_edge(node, target, import.clone());
                }
            }
        }
        imports
    }

    fn add(&mut self, file: PathBuf) -> (NodeIndex, Option<NodeIndex>) {
        if let Some(node) = self.nodes.get(&file) {
            return (*node, None);
        }
        let node = self.graph.add_node(file.clone());
        _ = self.nodes.insert(file, node);
        (node, Some(node))
    }

    fn reached(&self, start: Vec<NodeIndex>, direction: Direction) -> BTreeSet<NodeIndex> {
        let mut reached = BTreeSet::new();
        let mut queue = start;
        while let Some(node) = queue.pop() {
            if reached.insert(node) {
                queue.extend(self.graph.neighbors_directed(node, direction));
            }
        }
        reached
    }

    pub(super) fn causes(
        roots: &Roots,
        dir: &Path,
        files: &[String],
        broken: &BTreeSet<String>,
    ) -> HashMap<String, String> {
        if broken.is_empty() {
            return HashMap::new();
        }
        let imports = Self::new(roots, dir, files.iter().map(|file| dir.join(file)));
        let mut causes: HashMap<NodeIndex, &String> = HashMap::new();
        let mut queue: VecDeque<(NodeIndex, &String)> = broken
            .iter()
            .filter_map(|file| Some((*imports.nodes.get(&dir.join(file))?, file)))
            .collect();
        while let Some((node, cause)) = queue.pop_front() {
            for above in imports.graph.neighbors_directed(node, Direction::Incoming) {
                if let Entry::Vacant(place) = causes.entry(above) {
                    _ = place.insert(cause);
                    queue.push_back((above, cause));
                }
            }
        }
        let of = |file: &String| causes.get(imports.nodes.get(&dir.join(file))?);
        files
            .iter()
            .filter_map(|file| Some((file.clone(), (*of(file)?).clone())))
            .collect()
    }

    fn first_link(&self, cycle: &[NodeIndex]) -> Option<(&PathBuf, &proto_names::Import)> {
        let inside: BTreeSet<&NodeIndex> = cycle.iter().collect();
        cycle
            .iter()
            .flat_map(|node| {
                let edges = self.graph.edges_directed(*node, Direction::Outgoing);
                edges.filter_map(|edge| {
                    let file = self.graph.node_weight(*node)?;
                    inside
                        .contains(&edge.target())
                        .then_some((file, edge.weight()))
                })
            })
            .min_by(|(one, first), (other, second)| {
                (one, first.line, &first.name).cmp(&(other, second.line, &second.name))
            })
    }
}

impl Cycles {
    pub(super) fn find(
        roots: &Roots,
        dir: &Path,
        reported: &BTreeSet<PathBuf>,
        others: &BTreeSet<PathBuf>,
    ) -> Self {
        let imports = Imports::new(roots, dir, reported.union(others).cloned());
        let starts = |files: &BTreeSet<PathBuf>| -> Vec<NodeIndex> {
            let nodes = files.iter().filter_map(|file| imports.nodes.get(file));
            nodes.copied().collect()
        };
        let near = imports.reached(starts(reported), Direction::Outgoing);
        let mut links = Vec::new();
        let mut unread = BTreeSet::new();
        for cycle in petgraph::algo::kosaraju_scc(&imports.graph) {
            let Some((file, import)) = imports.first_link(&cycle) else {
                continue;
            };
            if cycle
                .iter()
                .any(|node| !near.contains(node) || unread.contains(node))
            {
                continue;
            }
            links.push(link(dir, file, import));
            unread.extend(imports.reached(cycle, Direction::Incoming));
        }
        let files = unread.iter();
        Self {
            links,
            unread: files
                .filter_map(|node| imports.graph.node_weight(*node).cloned())
                .collect(),
        }
    }
}

fn link(dir: &Path, file: &Path, import: &proto_names::Import) -> Link {
    let bytes = std::fs::read(file).unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes);
    let line = text.lines().nth(import.line.saturating_sub(1));
    let line = line.unwrap_or("").trim_start_matches('\u{feff}');
    let (before, after) = line.split_once(&*import.name).unwrap_or((line, ""));
    let start = before.rfind("import").and_then(|at| before.get(..at));
    let rest = after.split_inclusive(';').next().unwrap_or(after);
    let end = line.strip_suffix(after).unwrap_or(line);
    Link {
        path: crate::engine::relative(dir, file),
        line: import.line,
        start: start.unwrap_or("").chars().count() + 1,
        end: end.chars().chain(rest.chars()).count() + 1,
        import: import.name.clone(),
    }
}
