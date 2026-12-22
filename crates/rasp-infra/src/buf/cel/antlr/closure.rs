/*!
Derived from the Go runtime of ANTLR, changed and rewritten in Rust.
Copyright (c) 2012-2023 The ANTLR Project.
Licensed under the BSD 3-Clause License, see LICENSE-BSD-3-CLAUSE and NOTICE.
*/

use std::collections::HashSet;

use super::EOF;
use super::atn::{Atn, Edge, Kind, State};
use super::configs::{Config, Configs, Key};
use super::contexts::{Contexts, EMPTY, EMPTY_STATE, Link};

#[derive(Debug, Clone, Copy)]
pub(super) struct Rules {
    pub(super) precedence: u8,
    pub(super) recursive: Option<usize>,
    pub(super) end: bool,
}

pub(super) struct Closure<'a> {
    pub(super) atn: &'a Atn,
    pub(super) contexts: &'a mut Contexts,
    pub(super) configs: &'a mut Configs,
    pub(super) busy: HashSet<Key>,
    pub(super) rules: Rules,
}

fn number(state: u32) -> usize {
    usize::try_from(state).unwrap_or(usize::MAX)
}

fn is_block_end(state: &State) -> bool {
    state.kind == Kind::BlockEnd
}

fn single_epsilon(state: &State) -> Option<usize> {
    match state.edges.as_slice() {
        [edge] if edge.is_epsilon() => Some(edge.target()),
        _ => None,
    }
}

impl Closure<'_> {
    pub(super) fn visit(&mut self, config: Config, collect: bool, depth: i32) {
        let mut stack = vec![config];
        while let Some(current) = stack.pop() {
            if self.contexts.spend() {
                return;
            }
            let Some(state) = self.atn.state(current.state) else {
                continue;
            };
            if state.kind == Kind::RuleStop {
                if !self.contexts.is_empty(current.context) {
                    self.leave(current, collect, depth, &mut stack);
                    continue;
                }
                if self.configs.full {
                    self.configs.add(current, self.contexts);
                    continue;
                }
            }
            self.expand(current, state, collect, depth);
        }
    }

    fn leave(&mut self, current: Config, collect: bool, depth: i32, stack: &mut Vec<Config>) {
        for Link { parent, state } in self.contexts.links(current.context) {
            if state != EMPTY_STATE {
                let state = number(state);
                stack.push(Config {
                    state,
                    context: parent,
                    suppressed: false,
                    ..current
                });
            } else if self.configs.full {
                self.configs.add(
                    Config {
                        context: EMPTY,
                        ..current
                    },
                    self.contexts,
                );
            } else if let Some(state) = self.atn.state(current.state) {
                self.expand(current, state, collect, depth);
            }
        }
    }

    fn expand(&mut self, config: Config, state: &State, collect: bool, depth: i32) {
        if !state.only_epsilon() {
            self.configs.add(config, self.contexts);
        }
        for (index, edge) in state.edges.iter().enumerate() {
            if index == 0 && self.can_drop(&config, state).unwrap_or_default() {
                continue;
            }
            let Some(mut next) = self.step(config, edge, collect && depth == 0) else {
                continue;
            };
            let mut below = depth;
            if state.kind == Kind::RuleStop {
                if let Edge::Epsilon {
                    outermost: Some(rule),
                    ..
                } = edge
                    && self.rules.recursive == Some(*rule)
                {
                    next.suppressed = true;
                }
                next.outer += 1;
                if !self.busy.insert(next.key()) {
                    continue;
                }
                self.configs.dips = true;
                below -= 1;
            } else {
                if !edge.is_epsilon() && !self.busy.insert(next.key()) {
                    continue;
                }
                if matches!(edge, Edge::Rule { .. }) && below >= 0 {
                    below += 1;
                }
            }
            self.visit(next, collect, below);
        }
    }

    fn step(&mut self, config: Config, edge: &Edge, collect: bool) -> Option<Config> {
        let next = Config {
            state: edge.target(),
            ..config
        };
        match edge {
            Edge::Epsilon { .. } => Some(next),
            Edge::Rule { follow, .. } => {
                let follow = u32::try_from(*follow).unwrap_or(EMPTY_STATE);
                Some(Config {
                    context: self.contexts.single(config.context, follow),
                    ..next
                })
            }
            Edge::Precedence { level, .. } => {
                if !collect {
                    Some(next)
                } else if self.configs.full {
                    (*level >= self.rules.precedence).then_some(next)
                } else {
                    Some(Config {
                        level: config.level.min(*level),
                        ..next
                    })
                }
            }
            Edge::Range { .. } | Edge::Set { .. } => {
                (self.rules.end && edge.matches(EOF)).then_some(next)
            }
        }
    }

    fn can_drop(&self, config: &Config, state: &State) -> Option<bool> {
        if state.kind != Kind::StarLoopEntry
            || !state.precedence
            || self.contexts.is_empty(config.context)
            || self.contexts.has_empty_path(config.context)
        {
            return Some(false);
        }
        let links = self.contexts.links(config.context);
        for link in &links {
            if self.atn.state(number(link.state))?.rule != state.rule {
                return Some(false);
            }
        }
        let block_end = self.atn.state(state.edges.first()?.target())?.end;
        for link in &links {
            if !self.returns_to_loop(number(link.state), config.state, block_end)? {
                return Some(false);
            }
        }
        Some(true)
    }

    fn returns_to_loop(&self, from: usize, entry: usize, block_end: usize) -> Option<bool> {
        let state = self.atn.state(from)?;
        let Some(target) = single_epsilon(state) else {
            return Some(false);
        };
        if (is_block_end(state) && target == entry) || from == block_end || target == block_end {
            return Some(true);
        }
        let next = self.atn.state(target)?;
        Some(is_block_end(next) && single_epsilon(next) == Some(entry))
    }
}
