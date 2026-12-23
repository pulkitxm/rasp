use std::collections::HashSet;

use indexmap::IndexMap;

use super::{Context, Rule};
use crate::actions::ast::{Job, Pos};
use crate::actions::go::quote;
use crate::actions::report::Reports;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    New,
    Active,
    Finished,
}

struct Node {
    needs: Vec<String>,
    pos: Pos,
}

#[derive(Default)]
pub(super) struct JobNeeds {
    nodes: IndexMap<String, Node>,
}

struct Frame {
    node: usize,
    next: usize,
}

fn find_cycle(edges: &[Vec<usize>]) -> Option<Vec<usize>> {
    let mut status = vec![Status::New; edges.len()];
    let mut mark = |node: usize, value: Status| {
        status
            .get_mut(node)
            .map_or(Status::Finished, |slot| std::mem::replace(slot, value))
    };
    for root in 0..edges.len() {
        if mark(root, Status::Active) != Status::New {
            _ = mark(root, Status::Finished);
            continue;
        }
        let mut stack = vec![Frame {
            node: root,
            next: 0,
        }];
        while let Some(frame) = stack.last_mut() {
            let next = edges
                .get(frame.node)
                .and_then(|e| e.get(frame.next))
                .copied();
            frame.next += 1;
            let Some(next) = next else {
                _ = mark(frame.node, Status::Finished);
                _ = stack.pop();
                continue;
            };
            match mark(next, Status::Active) {
                Status::New => stack.push(Frame {
                    node: next,
                    next: 0,
                }),
                Status::Finished => _ = mark(next, Status::Finished),
                Status::Active => {
                    return Some(
                        stack
                            .iter()
                            .map(|frame| frame.node)
                            .skip_while(|node| *node != next)
                            .collect(),
                    );
                }
            }
        }
    }
    None
}

impl<'a> Rule<'a> for JobNeeds {
    fn job_pre(&mut self, _cx: &mut Context<'a>, job: &'a Job, out: &mut Reports) {
        let mut needs = Vec::new();
        let mut seen = HashSet::new();
        for need in &job.needs {
            let id = need.value.to_lowercase();
            if !seen.insert(id.clone()) && !id.is_empty() {
                out.add(
                    need.pos,
                    format!(
                        "job ID {} duplicates in \"needs\" section. note that job ID is case insensitive",
                        quote(&need.value)
                    ),
                );
            } else if !id.is_empty() {
                needs.push(id);
            }
        }
        let id = job.id.value.to_lowercase();
        if !id.is_empty() {
            let pos = job.id.pos;
            _ = self.nodes.insert(id, Node { needs, pos });
        }
    }

    fn workflow_post(&mut self, _cx: &mut Context<'a>, out: &mut Reports) {
        let mut edges = Vec::new();
        let mut valid = true;
        for (id, node) in &self.nodes {
            let mut resolved = Vec::new();
            for need in &node.needs {
                if let Some(index) = self.nodes.get_index_of(need) {
                    resolved.push(index);
                    continue;
                }
                valid = false;
                out.add(
                    node.pos,
                    format!(
                        "job {} needs job {} which does not exist in this workflow",
                        quote(id),
                        quote(need)
                    ),
                );
            }
            edges.push(resolved);
        }
        let Some(mut cycle) = find_cycle(&edges).filter(|_| valid) else {
            return;
        };
        let pos_of = |index: usize| self.nodes.get_index(index).map(|(_, node)| node.pos);
        let first = cycle
            .iter()
            .enumerate()
            .min_by_key(|(_, index)| pos_of(**index))
            .map_or(0, |(at, _)| at);
        cycle.rotate_left(first);
        let Some(pos) = cycle.first().and_then(|index| pos_of(*index)) else {
            return;
        };
        let names: Vec<String> = cycle
            .iter()
            .chain(cycle.first())
            .filter_map(|index| self.nodes.get_index(*index))
            .map(|(id, _)| quote(id))
            .collect();
        out.add(
            pos,
            format!(
                "cyclic dependencies in \"needs\" job configurations are detected. detected cycle is {}",
                names.join(" -> ")
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycles() {
        assert_eq!(find_cycle(&[vec![1], vec![2], vec![1]]), Some(vec![1, 2]));
        assert_eq!(find_cycle(&[vec![0]]), Some(vec![0]));
        assert_eq!(find_cycle(&[vec![1, 2], vec![2], vec![]]), None);
    }
}
