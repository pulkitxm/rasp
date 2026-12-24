/*!
Derived from the Go runtime of ANTLR, changed and rewritten in Rust.
Copyright (c) 2012-2023 The ANTLR Project.
Licensed under the BSD 3-Clause License, see LICENSE-BSD-3-CLAUSE and NOTICE.
*/

use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use super::EOF;
use super::atn::{Atn, context_of};
use super::closure::{Closure, Rules};
use super::configs::{
    ALWAYS, Config, Configs, Key, conflicts, has_lone_state, in_stop, single_viable, unique_alt,
};
use super::contexts::{Contexts, EMPTY};
use super::recover::Input;

const MAX_CONTEXTS: usize = 200_000;
const MAX_STATES: usize = 20_000;

#[derive(Debug, Clone, Copy)]
pub(in super::super) struct NoViable {
    pub(super) start: usize,
    pub(super) offending: usize,
}

#[derive(Debug, Clone)]
struct Target {
    configs: Rc<[Config]>,
    accept: bool,
    full: bool,
    prediction: usize,
    predicates: Option<Vec<(u8, usize)>>,
}

#[derive(Debug, Default)]
struct Dfa {
    starts: HashMap<u8, usize>,
    states: Vec<Rc<Target>>,
    known: HashMap<Vec<Key>, usize>,
    edges: HashMap<(usize, i32), Option<usize>>,
}

impl Dfa {
    fn add(&mut self, target: Target) -> usize {
        let key: Vec<Key> = target.configs.iter().map(Config::key).collect();
        if let Some(found) = self.known.get(&key) {
            return *found;
        }
        let number = self.states.len();
        self.states.push(Rc::new(target));
        self.known.insert(key, number);
        number
    }

    fn get(&self, number: usize) -> Option<Rc<Target>> {
        self.states.get(number).cloned()
    }
}

#[derive(Debug)]
pub(in super::super) struct Predictor {
    pub(super) atn: &'static Atn,
    contexts: Contexts,
    dfas: HashMap<usize, Dfa>,
}

impl Default for Predictor {
    fn default() -> Self {
        Self {
            atn: Atn::shared(),
            contexts: Contexts::default(),
            dfas: HashMap::new(),
        }
    }
}

struct Run<'a> {
    atn: &'static Atn,
    contexts: &'a mut Contexts,
    dfa: &'a mut Dfa,
    invoking: &'a [usize],
    decision: usize,
    rules: Rules,
    start: usize,
}

impl Predictor {
    pub(in super::super) fn trim(&mut self) {
        let states: usize = self.dfas.values().map(|dfa| dfa.states.len()).sum();
        if self.contexts.len() > MAX_CONTEXTS || states > MAX_STATES {
            *self = Self::default();
        }
        self.contexts.begin();
    }

    pub(in super::super) fn is_spent(&self) -> bool {
        self.contexts.is_spent()
    }

    pub(super) fn look(&mut self, state: usize, invoking: &[usize]) -> super::intervals::Intervals {
        let context = context_of(self.atn, invoking, &mut self.contexts);
        self.atn.look(state, context, &mut self.contexts)
    }

    pub(super) fn predict<I: Input>(
        &mut self,
        input: &mut I,
        decision: usize,
        precedence: u8,
        invoking: &[usize],
    ) -> Result<usize, NoViable> {
        let start = input.index();
        let state = self.atn.decision(decision);
        let recursive = self
            .atn
            .state(state)
            .filter(|state| state.precedence)
            .map(|state| state.rule);
        let mut run = Run {
            atn: self.atn,
            contexts: &mut self.contexts,
            dfa: self.dfas.entry(decision).or_default(),
            invoking,
            decision: state,
            rules: Rules {
                precedence,
                recursive,
                end: false,
            },
            start,
        };
        let result = run.predict(input);
        input.seek(start);
        result
    }
}

impl Run<'_> {
    fn predict<I: Input>(&mut self, input: &mut I) -> Result<usize, NoViable> {
        let key = if self.rules.recursive.is_some() {
            self.rules.precedence
        } else {
            0
        };
        let mut current = if let Some(found) = self.dfa.starts.get(&key) {
            *found
        } else {
            let mut configs = self.start_set(EMPTY, false);
            if self.rules.recursive.is_some() {
                configs = self.filter(&configs);
            }
            let number = self.dfa.add(Target {
                configs: configs.all.into(),
                accept: false,
                full: false,
                prediction: 0,
                predicates: None,
            });
            self.dfa.starts.insert(key, number);
            number
        };
        loop {
            if self.contexts.spend() {
                return Err(NoViable {
                    start: self.start,
                    offending: self.start,
                });
            }
            let token = input.kind();
            let failure = NoViable {
                start: self.start,
                offending: input.index(),
            };
            let Some(next) = self.target(current, token) else {
                input.seek(self.start);
                let configs = self.dfa.get(current).map(|found| found.configs.clone());
                return self.finished(&configs.unwrap_or_default()).ok_or(failure);
            };
            let Some(target) = self.dfa.get(next) else {
                return Err(failure);
            };
            if target.full {
                if let Some(predicates) = &target.predicates {
                    let alts = self.holding(predicates);
                    if let (1, Some(alt)) = (alts.len(), alts.first()) {
                        return Ok(*alt);
                    }
                }
                return self.predict_full(input);
            }
            if target.accept {
                let Some(predicates) = &target.predicates else {
                    return Ok(target.prediction);
                };
                let failure = NoViable {
                    start: self.start,
                    offending: self.start,
                };
                return self.holding(predicates).first().copied().ok_or(failure);
            }
            current = next;
            if token != EOF {
                input.consume();
            }
        }
    }

    fn holding(&self, predicates: &[(u8, usize)]) -> BTreeSet<usize> {
        let level = self.rules.precedence;
        predicates
            .iter()
            .filter(|pair| pair.0 >= level)
            .map(|pair| pair.1)
            .collect()
    }

    fn target(&mut self, from: usize, token: i32) -> Option<usize> {
        if let Some(found) = self.dfa.edges.get(&(from, token)) {
            return *found;
        }
        let state = self.dfa.get(from)?;
        let next = self
            .reach(&state.configs, token, false)
            .map(|configs| self.accept(&configs));
        let number = next.map(|target| self.dfa.add(target));
        self.dfa.edges.insert((from, token), number);
        number
    }

    fn accept(&self, reach: &Configs) -> Target {
        let mut target = Target {
            configs: reach.all.as_slice().into(),
            accept: false,
            full: false,
            prediction: 0,
            predicates: None,
        };
        let alts: BTreeSet<usize> = if let Some(alt) = unique_alt(&reach.all) {
            BTreeSet::from([alt])
        } else if self.is_conflict(reach) {
            target.full = true;
            conflicts(&reach.all).into_iter().flatten().collect()
        } else {
            return target;
        };
        target.accept = true;
        target.prediction = alts.first().copied().unwrap_or_default();
        if reach.semantic() {
            target.predicates = predicates(&alts, &reach.all);
        }
        target
    }

    fn is_conflict(&self, reach: &Configs) -> bool {
        if reach.all.iter().all(|config| in_stop(self.atn, config)) {
            return true;
        }
        conflicts(&reach.all).iter().any(|alts| alts.len() > 1) && !has_lone_state(&reach.all)
    }

    fn predict_full<I: Input>(&mut self, input: &mut I) -> Result<usize, NoViable> {
        let context = context_of(self.atn, self.invoking, self.contexts);
        let mut previous = self.start_set(context, true);
        input.seek(self.start);
        loop {
            if self.contexts.spend() {
                return Err(NoViable {
                    start: self.start,
                    offending: self.start,
                });
            }
            let token = input.kind();
            let Some(reach) = self.reach(&previous.all, token, true) else {
                input.seek(self.start);
                let failure = NoViable {
                    start: self.start,
                    offending: self.start,
                };
                return self.finished(&previous.all).ok_or(failure);
            };
            let found = unique_alt(&reach.all);
            if let Some(alt) = found.or_else(|| single_viable(&conflicts(&reach.all))) {
                return Ok(alt);
            }
            previous = reach;
            if token != EOF {
                input.consume();
            }
        }
    }

    fn close(&mut self, config: Config, configs: &mut Configs, busy: &mut HashSet<Key>, end: bool) {
        let mut closure = Closure {
            atn: self.atn,
            contexts: self.contexts,
            configs,
            busy: std::mem::take(busy),
            rules: Rules { end, ..self.rules },
        };
        closure.visit(config, false, 0);
        *busy = closure.busy;
    }

    fn start_set(&mut self, context: u32, full: bool) -> Configs {
        let mut configs = Configs::new(full);
        let Some(state) = self.atn.state(self.decision) else {
            return configs;
        };
        for (index, edge) in state.edges.iter().enumerate() {
            let config = Config {
                state: edge.target(),
                alt: index + 1,
                context,
                level: ALWAYS,
                outer: 0,
                suppressed: false,
            };
            let mut closure = Closure {
                atn: self.atn,
                contexts: self.contexts,
                configs: &mut configs,
                busy: HashSet::new(),
                rules: self.rules,
            };
            closure.visit(config, true, 0);
        }
        configs
    }

    fn filter(&mut self, configs: &Configs) -> Configs {
        let mut first = HashMap::new();
        let mut kept = Configs::new(configs.full);
        for config in configs.all.iter().filter(|config| config.alt == 1) {
            if config.holds(self.rules.precedence) {
                first.insert(config.state, config.context);
                kept.add(
                    Config {
                        level: ALWAYS,
                        ..*config
                    },
                    self.contexts,
                );
            }
        }
        for config in configs.all.iter().filter(|config| config.alt != 1) {
            if config.suppressed || first.get(&config.state) != Some(&config.context) {
                kept.add(*config, self.contexts);
            }
        }
        kept
    }

    fn reach(&mut self, configs: &[Config], token: i32, full: bool) -> Option<Configs> {
        let mut moved = Configs::new(full);
        let mut skipped = Vec::new();
        for config in configs {
            if in_stop(self.atn, config) {
                if full || token == EOF {
                    skipped.push(*config);
                }
                continue;
            }
            let Some(state) = self.atn.state(config.state) else {
                continue;
            };
            for edge in state.edges.iter().filter(|edge| edge.matches(token)) {
                moved.add(
                    Config {
                        state: edge.target(),
                        ..*config
                    },
                    self.contexts,
                );
            }
        }
        let direct = skipped.is_empty()
            && token != EOF
            && (moved.all.len() == 1 || unique_alt(&moved.all).is_some());
        let mut reach = if direct {
            moved
        } else {
            let mut reach = Configs::new(full);
            let mut busy = HashSet::new();
            for config in &moved.all {
                self.close(*config, &mut reach, &mut busy, token == EOF);
            }
            if token == EOF {
                let look_to_end = reach.same(&moved);
                reach = self.only_stops(reach, look_to_end);
            }
            reach
        };
        if !full || !reach.all.iter().any(|config| in_stop(self.atn, config)) {
            for config in skipped {
                reach.add(config, self.contexts);
            }
        }
        (!reach.all.is_empty()).then_some(reach)
    }

    fn only_stops(&mut self, configs: Configs, look_to_end: bool) -> Configs {
        if configs.all.iter().all(|config| in_stop(self.atn, config)) {
            return configs;
        }
        let mut kept = Configs::new(configs.full);
        for config in configs.all {
            if in_stop(self.atn, &config) {
                kept.add(config, self.contexts);
                continue;
            }
            let Some(state) = self.atn.state(config.state) else {
                continue;
            };
            if look_to_end
                && state.only_epsilon()
                && self.atn.next_tokens(config.state).contains(super::EPSILON)
            {
                let stop = self.atn.stop(state.rule);
                kept.add(
                    Config {
                        state: stop,
                        ..config
                    },
                    self.contexts,
                );
            }
        }
        kept
    }

    fn finished(&self, configs: &[Config]) -> Option<usize> {
        let level = self.rules.precedence;
        let done = |valid: bool| {
            let chosen = configs.iter().filter(|config| config.holds(level) == valid);
            chosen
                .filter(|config| {
                    config.outer > 0
                        || (in_stop(self.atn, config)
                            && self.contexts.has_empty_path(config.context))
                })
                .map(|config| config.alt)
                .min()
        };
        done(true).or_else(|| done(false))
    }
}

fn predicates(alts: &BTreeSet<usize>, configs: &[Config]) -> Option<Vec<(u8, usize)>> {
    let level = |alt: usize| {
        let levels = configs
            .iter()
            .filter(|config| config.alt == alt)
            .map(|config| config.level);
        levels.max().unwrap_or(ALWAYS)
    };
    let pairs: Vec<(u8, usize)> = alts.iter().map(|alt| (level(*alt), *alt)).collect();
    pairs.iter().any(|pair| pair.0 != ALWAYS).then_some(pairs)
}
