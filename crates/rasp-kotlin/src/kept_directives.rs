use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use crate::rules::ktlint_suppression::{Kept, kept, valid_rules};
use crate::suppression::{Rules, applies};
use crate::tree::{Node, Tree};

pub const TAGS: [&str; 2] = ["ktlint-disable", "ktlint-enable"];

#[derive(Debug, Default)]
struct Region {
    rules: Rules,
    spans: Vec<(Node, Option<Node>)>,
}

#[derive(Debug, Default)]
pub struct KeptDirectives {
    owned: HashMap<Node, Node>,
    owners: HashMap<Node, BTreeMap<Node, Rules>>,
    borders: HashMap<Node, (bool, Rules)>,
    regions: Vec<Region>,
    changed: bool,
}

impl KeptDirectives {
    pub fn is_empty(&self) -> bool {
        self.owners.is_empty() && self.borders.is_empty()
    }

    fn forget(&mut self, node: Node) {
        self.changed |= self.borders.remove(&node).is_some();
        if let Some(owner) = self.owned.remove(&node)
            && let Some(comments) = self.owners.get_mut(&owner)
        {
            _ = comments.remove(&node);
            if comments.is_empty() {
                _ = self.owners.remove(&owner);
            }
        }
    }

    pub fn update(&mut self, tree: &Tree, node: Node) {
        self.forget(node);
        if !tree.is_attached(node) {
            return;
        }
        let Some((kept, words)) = kept(tree, node) else {
            return;
        };
        let Some(rules) = valid_rules(&words).map(Rc::new) else {
            return;
        };
        match kept {
            Kept::Owner(owner) => {
                _ = self.owned.insert(node, owner);
                _ = self.owners.entry(owner).or_default().insert(node, rules);
            }
            Kept::From | Kept::Until => {
                let opens = matches!(kept, Kept::From);
                _ = self.borders.insert(node, (opens, rules));
                self.changed = true;
            }
        }
    }

    pub fn refresh(&mut self, tree: &mut Tree) {
        if !std::mem::take(&mut self.changed) {
            return;
        }
        tree.refresh_offsets();
        self.regions.clear();
        let mut borders: Vec<(usize, Node, bool, &Rules)> = self
            .borders
            .iter()
            .map(|(node, (opens, rules))| (tree.start(*node), *node, *opens, rules))
            .collect();
        borders.sort_by_key(|(start, ..)| *start);
        let mut known: HashMap<&BTreeSet<String>, usize> = HashMap::new();
        for (_, node, opens, rules) in borders {
            let at = *known.entry(rules).or_insert_with(|| {
                self.regions.push(Region {
                    rules: Rc::clone(rules),
                    spans: Vec::new(),
                });
                self.regions.len() - 1
            });
            let Some(region) = self.regions.get_mut(at) else {
                continue;
            };
            let open = region.spans.last_mut().filter(|(_, last)| last.is_none());
            match (opens, open) {
                (false, Some((_, last))) => *last = Some(node),
                (true, None) => region.spans.push((node, None)),
                _ => {}
            }
        }
    }

    pub fn names(&self, rule: &str) -> bool {
        let owned = self.owners.values().flat_map(BTreeMap::values);
        let regions = self.regions.iter().map(|region| &region.rules);
        owned.chain(regions).any(|rules| applies(rules, rule))
    }

    pub fn rules_at(&self, tree: &Tree, node: Node) -> Vec<Rules> {
        let mut found = Vec::new();
        if !self.owners.is_empty() {
            let owners = std::iter::once(node).chain(tree.parents(node));
            found.extend(
                owners
                    .filter_map(|owner| self.owners.get(&owner))
                    .flat_map(BTreeMap::values)
                    .map(Rc::clone),
            );
        }
        let (offset, end) = (tree.start(node), tree.end(node));
        for region in &self.regions {
            let after = region
                .spans
                .partition_point(|(first, _)| tree.start(*first) <= offset);
            let last = after.checked_sub(1).and_then(|at| region.spans.get(at));
            if last.is_some_and(|(_, last)| last.is_none_or(|last| end <= tree.start(last))) {
                found.push(Rc::clone(&region.rules));
            }
        }
        found
    }
}
