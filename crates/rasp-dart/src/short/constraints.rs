use super::arena::{Arena, NONE, RuleId, narrow};
use super::rule::MUST_SPLIT;
use super::splitter::{UNBOUND, bound, value_of};
use crate::{Error, Result};

#[derive(Clone, Copy, Debug)]
struct Bound {
    min: u32,
    max: u32,
    value: i64,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Link {
    other: u32,
    start: u32,
    middle: u32,
    end: u32,
}

#[derive(Clone, Copy, Debug)]
struct RuleNode {
    rule: RuleId,
    index: u32,
    hardened: bool,
    value_count: u32,
    first_link: u32,
    last_link: u32,
    first_reachable: u32,
    last_reachable: u32,
}

#[derive(Debug, Default)]
pub(super) struct Constraints {
    local: u32,
    nodes: Vec<RuleNode>,
    links: Vec<Link>,
    bounds: Vec<Bound>,
    reachable: Vec<u32>,
    reach_marks: Vec<u32>,
    reach_stamp: u32,
    live_marks: Vec<u32>,
    live_stamp: u32,
}

impl Constraints {
    pub(super) fn clear(&mut self) {
        self.nodes.clear();
        self.links.clear();
        self.bounds.clear();
        self.reachable.clear();
        self.reach_marks.clear();
        self.live_marks.clear();
        self.reach_stamp = 0;
        self.live_stamp = 0;
    }

    pub(super) fn compile(&mut self, arena: &mut Arena<'_>, rules: &[RuleId]) -> Result<()> {
        self.local = narrow(rules.len());
        for &rule in rules {
            self.add_node(arena, rule);
        }
        let Some(owner) = rules.first().map(|&rule| arena.rule(rule).owner) else {
            return Ok(());
        };
        let mut next = 0;
        while next < self.nodes.len() {
            self.add_links(arena, next, owner)?;
            next += 1;
        }
        self.reach_marks.resize(self.nodes.len(), 0);
        self.live_marks.resize(self.nodes.len(), 0);
        Ok(())
    }

    fn add_node(&mut self, arena: &Arena<'_>, id: RuleId) {
        let rule = arena.rule(id);
        self.nodes.push(RuleNode {
            rule: id,
            index: rule.index.unwrap_or(NONE),
            hardened: rule.hardened,
            value_count: rule.value_count(),
            first_link: 0,
            last_link: 0,
            first_reachable: NONE,
            last_reachable: NONE,
        });
    }

    fn add_links(&mut self, arena: &mut Arena<'_>, node: usize, owner: u32) -> Result<()> {
        let id = self.nodes[node].rule;
        let full = arena.rule(id).fully_split_value();
        let first = self.links.len();
        for i in 0..arena.rule(id).constraints.len() {
            let other_id = arena.rule(id).constraints[i].other;
            if arena.rule(other_id).owner != owner {
                let index = arena.rule(other_id).index;
                if !arena.rule(other_id).hardened && index.is_none_or(|index| index >= self.local) {
                    return Err(Error::Unexpected(
                        "a line depends on a rule of another line".into(),
                    ));
                }
                let other = narrow(self.nodes.len());
                let rule = arena.rule_mut(other_id);
                rule.owner = owner;
                rule.node = other;
                self.add_node(arena, other_id);
            }
            let rule = arena.rule(id);
            let target = arena.rule(other_id);
            let other = target.node;
            if self.links[first..].iter().any(|link| link.other == other) {
                continue;
            }
            let start = narrow(self.bounds.len());
            let other_full = target.fully_split_value();
            self.bounds.extend(
                rule.constraints
                    .iter()
                    .filter(|constraint| constraint.other == other_id)
                    .map(|constraint| Bound {
                        min: constraint.min,
                        max: constraint.max,
                        value: constraint.resolve(other_full),
                    }),
            );
            let middle = narrow(self.bounds.len());
            self.bounds.extend(
                target
                    .constraints
                    .iter()
                    .filter(|constraint| constraint.other == id)
                    .map(|constraint| Bound {
                        min: constraint.min,
                        max: constraint.max,
                        value: constraint.resolve(full),
                    }),
            );
            self.links.push(Link {
                other,
                start,
                middle,
                end: narrow(self.bounds.len()),
            });
        }
        self.nodes[node].first_link = narrow(first);
        self.nodes[node].last_link = narrow(self.links.len());
        Ok(())
    }

    fn links(&self, node: u32) -> std::ops::Range<usize> {
        let node = &self.nodes[node as usize];
        node.first_link as usize..node.last_link as usize
    }

    fn constrain(&self, start: u32, end: u32, value: u32) -> Option<i64> {
        if value == 0 {
            return None;
        }
        self.bounds[start as usize..end as usize]
            .iter()
            .find(|bound| bound.min <= value && value <= bound.max)
            .map(|bound| bound.value)
    }

    pub(super) fn value_count(&self, node: u32) -> u32 {
        self.nodes[node as usize].value_count
    }

    pub(super) fn contains(&self, values: &[u32], node: u32) -> bool {
        let node = &self.nodes[node as usize];
        node.hardened || values[node.index as usize] != UNBOUND
    }

    pub(super) fn value(&self, values: &[u32], node: u32) -> u32 {
        let node = &self.nodes[node as usize];
        if node.hardened {
            node.value_count - 1
        } else {
            value_of(values[node.index as usize])
        }
    }

    pub(super) fn try_bind(
        &self,
        values: &mut [u32],
        node: u32,
        value: u32,
        must_split: &mut Vec<u32>,
    ) -> bool {
        values[self.nodes[node as usize].index as usize] = bound(value);
        for link in &self.links[self.links(node)] {
            let constraint = self.constrain(link.start, link.middle, value);
            if self.contains(values, link.other) {
                let other_value = self.value(values, link.other);
                if !allows(constraint, other_value)
                    || !allows(self.constrain(link.middle, link.end, other_value), value)
                {
                    return false;
                }
                continue;
            }
            let Some(constraint) = constraint else {
                continue;
            };
            let other_value = if constraint != MUST_SPLIT {
                u32::try_from(constraint).unwrap_or(0)
            } else if self.value_count(link.other) == 2 {
                1
            } else {
                must_split.push(link.other);
                continue;
            };
            if !self.try_bind(values, link.other, other_value, must_split) {
                return false;
            }
        }
        true
    }

    fn reachable(&mut self, node: u32) -> std::ops::Range<usize> {
        let known = self.nodes[node as usize];
        if known.first_reachable != NONE {
            return known.first_reachable as usize..known.last_reachable as usize;
        }
        self.reach_stamp += 1;
        let start = self.reachable.len();
        self.reachable.push(node);
        self.reach_marks[node as usize] = self.reach_stamp;
        let mut next = start;
        while next < self.reachable.len() {
            for link in self.links(self.reachable[next]) {
                let other = self.links[link].other;
                if self.reach_marks[other as usize] != self.reach_stamp {
                    self.reach_marks[other as usize] = self.reach_stamp;
                    self.reachable.push(other);
                }
            }
            next += 1;
        }
        let end = self.reachable.len();
        self.nodes[node as usize].first_reachable = narrow(start);
        self.nodes[node as usize].last_reachable = narrow(end);
        start..end
    }

    pub(super) const fn start_live_rules(&mut self) {
        self.live_stamp += 1;
    }

    pub(super) fn add_live_rules(&mut self, values: &[u32], node: u32, live: &mut Vec<u32>) {
        for i in self.reachable(node) {
            let other = self.reachable[i];
            if self.live_marks[other as usize] != self.live_stamp {
                self.live_marks[other as usize] = self.live_stamp;
                if !self.contains(values, other) {
                    live.push(other);
                }
            }
        }
    }

    pub(super) fn on_unbound(&self, values: &[u32]) -> Vec<(u32, i64)> {
        let mut found: Vec<(u32, i64)> = Vec::new();
        for node in 0..self.local {
            if !self.contains(values, node) {
                continue;
            }
            let value = self.value(values, node);
            for link in &self.links[self.links(node)] {
                if link.other >= self.local || self.contains(values, link.other) {
                    continue;
                }
                let Some(constraint) = self.constrain(link.start, link.middle, value) else {
                    continue;
                };
                match found.iter_mut().find(|(rule, _)| *rule == link.other) {
                    Some(entry) => entry.1 = constraint,
                    None => found.push((link.other, constraint)),
                }
            }
        }
        found.sort_unstable();
        found
    }

    pub(super) fn disallowed_values(&self, values: &[u32]) -> Vec<(u32, u32)> {
        let mut found = Vec::new();
        for node in 0..self.local {
            if self.contains(values, node) {
                continue;
            }
            let first = found.len();
            for link in &self.links[self.links(node)] {
                if link.other >= self.local || !self.contains(values, link.other) {
                    continue;
                }
                let other_value = self.value(values, link.other);
                for value in 1..self.value_count(node) {
                    let constraint = self.constrain(link.start, link.middle, value);
                    if !allows(constraint, other_value) && !found[first..].contains(&(node, value))
                    {
                        found.push((node, value));
                    }
                }
            }
            found[first..].sort_unstable();
        }
        found
    }
}

fn allows(constraint: Option<i64>, value: u32) -> bool {
    match constraint {
        None => true,
        Some(MUST_SPLIT) => value != 0,
        Some(expected) => expected == i64::from(value),
    }
}
