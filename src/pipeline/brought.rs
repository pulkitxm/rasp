use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

use super::graph::Graph;
use super::machine::Machine;
use super::programs::{BROWSERS, Tool};

pub(super) type Seen = Vec<(PathBuf, Vec<u8>)>;
pub(super) type Machines = BTreeMap<usize, Machine>;

#[derive(Debug, Default)]
pub(super) struct Brought {
    tools: BTreeMap<String, (Arc<Tool>, Arc<Tool>)>,
    files: BTreeMap<PathBuf, Vec<u8>>,
    at_home: BTreeMap<PathBuf, Vec<u8>>,
}

pub(super) fn tool_before(brought: &[&Brought], name: &str, now: &Arc<Tool>) -> Option<Arc<Tool>> {
    let mut tool = now;
    for (before, after) in brought.iter().rev().filter_map(|one| one.tools.get(name)) {
        if after != tool {
            return None;
        }
        tool = before;
    }
    Some(Arc::clone(tool))
}

pub(super) fn files_before(brought: &[&Brought], mut now: Seen) -> Option<Seen> {
    for (path, after) in brought
        .iter()
        .flat_map(|one| one.files.iter().chain(&one.at_home))
    {
        match now.iter().position(|(listed, _)| listed == path) {
            Some(at) if now.get(at).is_some_and(|(_, seen)| seen == after) => drop(now.remove(at)),
            None if path.is_file() => {}
            _ => return None,
        }
    }
    Some(now)
}

fn bare(name: &str) -> String {
    let name = name.to_ascii_lowercase();
    let ends = [".exe", ".cmd", ".bat"];
    let bare = ends.iter().find_map(|end| name.strip_suffix(end));
    bare.map_or_else(|| name.clone(), ToOwned::to_owned)
}

fn names(machine: &Machine, program: &str) -> bool {
    machine.tools.contains_key(program) || {
        let program = bare(program);
        machine.tools.keys().any(|name| bare(name) == program)
    }
}

fn lists(files: &Seen, path: &PathBuf) -> bool {
    files.iter().any(|(listed, _)| listed == path)
}

impl Brought {
    fn between(before: &Machines, after: &Machines) -> Self {
        let mut brought = Self::default();
        for (before, after) in after
            .iter()
            .filter_map(|(index, after)| Some((before.get(index)?, after)))
        {
            for (name, tool) in &before.tools {
                if let Some(now) = after.tools.get(name).filter(|now| tool.grew_into(now)) {
                    let change = (Arc::clone(tool), Arc::clone(now));
                    drop(brought.tools.insert(name.clone(), change));
                }
            }
            if before.tools.contains_key(BROWSERS) {
                let new = after.files.iter();
                let new = new.filter(|(path, _)| !lists(&before.files, path));
                brought.files.extend(new.cloned());
            }
            let new = after.at_home.iter();
            let new = new.filter(|(path, _)| !lists(&before.at_home, path));
            brought.at_home.extend(new.cloned());
        }
        brought
    }

    fn is_empty(&self) -> bool {
        self.tools.is_empty() && self.files.is_empty() && self.at_home.is_empty()
    }

    fn take_what_is_certain(
        &mut self,
        own: &[&Machine],
        is_beside_a_setup: bool,
        beside: &[Option<Machine>],
    ) {
        let is_alone = |is_named: &dyn Fn(&Machine) -> bool| {
            let mut beside = beside.iter();
            !is_beside_a_setup && !beside.any(|other| other.as_ref().is_none_or(is_named))
        };
        self.tools.retain(|name, _| {
            own.iter().any(|machine| names(machine, name))
                || is_alone(&|machine| names(machine, name))
        });
        self.files.retain(|path, _| {
            own.iter().any(|machine| lists(&machine.files, path))
                || is_alone(&|machine| lists(&machine.files, path))
        });
        self.at_home.retain(|_, _| !is_beside_a_setup);
    }
}

#[derive(Debug, Default)]
pub(super) struct Setups {
    in_front: Vec<BTreeSet<usize>>,
    found_without: BTreeSet<usize>,
    owed: BTreeMap<usize, BTreeSet<usize>>,
    running: BTreeSet<usize>,
    beside: BTreeMap<usize, BTreeSet<usize>>,
    since: BTreeMap<usize, usize>,
    seen: BTreeMap<usize, Machines>,
    brought: Vec<(usize, Brought)>,
}

impl Setups {
    pub(super) fn new(graph: &Graph) -> Self {
        let mut all = Self {
            in_front: vec![BTreeSet::new(); graph.nodes.len()],
            ..Self::default()
        };
        if !graph.nodes.iter().any(|node| node.spec.setup) {
            return all;
        }
        for index in graph.levels.iter().flatten() {
            let Some(node) = graph.nodes.get(*index) else {
                continue;
            };
            let in_front = node.deps.iter().filter_map(|dep| all.in_front.get(*dep));
            let mut in_front: BTreeSet<usize> = in_front.flatten().copied().collect();
            if node.spec.setup {
                _ = in_front.insert(*index);
            }
            if let Some(slot) = all.in_front.get_mut(*index) {
                *slot = in_front;
            }
        }
        all
    }

    pub(super) fn are_in_front_of(&self, index: usize) -> bool {
        self.in_front.get(index).is_some_and(|all| !all.is_empty())
    }

    pub(super) fn found_without(&mut self, index: usize) {
        _ = self.found_without.insert(index);
    }

    pub(super) fn owed_to(&mut self, index: usize, deps: &[usize]) -> BTreeSet<usize> {
        let mut owed = BTreeSet::new();
        if self.found_without.is_empty() {
            return owed;
        }
        for dep in deps {
            owed.extend(self.owed.get(dep).into_iter().flatten());
            if self.found_without.contains(dep) {
                owed.extend(self.in_front.get(*dep).into_iter().flatten());
            }
        }
        if !owed.is_empty() {
            drop(self.owed.insert(index, owed.clone()));
        }
        owed
    }

    pub(super) fn is_owed(&self, setup: usize, index: usize) -> bool {
        let owed = self.owed.get(&index);
        owed.is_some_and(|owed| owed.contains(&setup))
    }

    pub(super) fn users_of(&self, task: usize) -> Vec<usize> {
        let all = self.in_front.iter().enumerate();
        all.filter(|(index, in_front)| *index == task || in_front.contains(&task))
            .map(|(index, _)| index)
            .collect()
    }

    pub(super) fn have_brought(&self, index: usize) -> Vec<&Brought> {
        let in_front = self.in_front.get(index);
        let brought = self.brought.iter();
        brought
            .filter(|(setup, _)| in_front.is_some_and(|all| all.contains(setup)))
            .map(|(_, brought)| brought)
            .collect()
    }

    fn is_setup(&self, index: usize) -> bool {
        let in_front = self.in_front.get(index);
        in_front.is_some_and(|all| all.contains(&index))
    }

    pub(super) fn brought_during(&self, index: usize) -> Vec<&Brought> {
        let since = self.since.get(&index).copied().unwrap_or(usize::MAX);
        let brought = self.brought.iter().skip(since);
        brought
            .filter(|(task, _)| *task == index || !self.is_setup(index))
            .map(|(_, brought)| brought)
            .collect()
    }

    pub(super) fn have_run_for(&self, index: usize) -> bool {
        let have_run = |setup: &usize| self.brought.iter().any(|(ran, _)| ran == setup);
        self.in_front
            .get(index)
            .is_some_and(|all| all.iter().all(have_run))
    }

    pub(super) fn start(&mut self, index: usize, seen: Option<Machines>) {
        for beside in self.beside.values_mut() {
            _ = beside.insert(index);
        }
        if let Some(seen) = seen {
            drop(self.beside.insert(index, self.running.clone()));
            drop(self.seen.insert(index, seen));
            _ = self.since.insert(index, self.brought.len());
        }
        _ = self.running.insert(index);
    }

    pub(super) fn end(&mut self, index: usize) -> Option<(Machines, BTreeSet<usize>)> {
        _ = self.running.remove(&index);
        self.seen.remove(&index).zip(self.beside.remove(&index))
    }

    pub(super) fn compare(
        &mut self,
        graph: &Graph,
        task: usize,
        before: &Machines,
        after: &Machines,
        beside: impl FnOnce() -> (bool, Vec<Option<Machine>>),
    ) {
        let mut brought = Brought::between(before, after);
        let is_setup = self.is_setup(task);
        if !brought.is_empty() {
            let own: Vec<&Machine> = [before, after]
                .iter()
                .filter_map(|machines| machines.get(&task))
                .collect();
            let (is_beside_a_setup, beside) = beside();
            if is_setup {
                brought.take_what_is_certain(&own, is_beside_a_setup, &beside);
            } else if is_beside_a_setup {
                _ = self.since.remove(&task);
                return;
            }
        }
        if !is_setup {
            if brought.is_empty() {
                return;
            }
            self.put_in_front_of_what_follows(graph, task);
        }
        for machine in self.seen.values_mut().flat_map(BTreeMap::values_mut) {
            for (name, (_, now)) in &brought.tools {
                if let Some(tool) = machine.tools.get_mut(name) {
                    *tool = Arc::clone(now);
                }
            }
            let as_listed = |(path, seen): (&PathBuf, &Vec<u8>)| (path.clone(), seen.clone());
            machine.files.extend(brought.files.iter().map(as_listed));
            let at_home = brought.at_home.iter().map(as_listed);
            machine.at_home.extend(at_home);
        }
        self.brought.push((task, brought));
    }

    fn put_in_front_of_what_follows(&mut self, graph: &Graph, task: usize) {
        let mut reached = BTreeSet::from([task]);
        for index in graph.levels.iter().flatten() {
            let Some(node) = graph.nodes.get(*index) else {
                continue;
            };
            if node.deps.iter().any(|dep| reached.contains(dep)) {
                _ = reached.insert(*index);
                if let Some(in_front) = self.in_front.get_mut(*index) {
                    _ = in_front.insert(task);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
