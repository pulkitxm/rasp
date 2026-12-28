use super::{Definition, Source};
use rustc_hash::FxHashSet;
use std::collections::VecDeque;
use std::ops::Range;

#[derive(Debug, Default)]
pub(super) struct Lists<'a> {
    names: FxHashSet<&'a str>,
    showing_arguments: FxHashSet<&'a str>,
    is_one_passed: bool,
}

#[derive(Debug, Default, Clone, Copy)]
struct Found {
    a_comma: bool,
    a_list: bool,
    a_parameter: bool,
}

impl<'a> Source<'a> {
    pub(super) fn lists(&self) -> Lists<'a> {
        let users = self.users();
        let mut lists = Lists::default();
        let mut queue: VecDeque<usize> = (0..self.definitions.len()).collect();
        let mut is_waiting = vec![true; self.definitions.len()];
        while let Some(index) = queue.pop_front() {
            let Some(definition) = self.definitions.get(index) else {
                continue;
            };
            if let Some(waits) = is_waiting.get_mut(index) {
                *waits = false;
            }
            let found = self.search(definition.body.clone(), Some(definition), &lists);
            let is_new = (found.a_comma || found.a_list) && lists.names.insert(definition.name)
                || found.a_parameter && lists.showing_arguments.insert(definition.name);
            if is_new {
                let users = users.get(definition.name).into_iter().flatten().copied();
                let same = self.named(definition.name).map(|(index, _)| index);
                queue.extend(users.chain(same).filter(|&index| {
                    is_waiting
                        .get_mut(index)
                        .is_some_and(|waits| !std::mem::replace(waits, true))
                }));
            }
        }
        lists.is_one_passed = !lists.names.is_empty() && self.passes_a_list(&lists);
        lists
    }

    fn passes_a_list(&self, lists: &Lists<'a>) -> bool {
        (0..self.words.len()).any(|open| {
            self.code(open) == "("
                && self.caller(open).is_some_and(|name| {
                    self.shows_its_arguments(name, None, lists)
                        || self.by_name.contains_key(self.code(name))
                })
                && self.partner(open).is_some_and(|close| {
                    (open + 1..close).any(|at| lists.names.contains(self.code(at)))
                })
        })
    }

    pub(super) fn may_be_a_list(&self, range: Range<usize>, lists: &Lists<'a>) -> bool {
        let owner = self.definition_around(range.start);
        let found = self.search(range, owner, lists);
        found.a_list || found.a_parameter && lists.is_one_passed
    }

    pub(super) fn definition_around(&self, at: usize) -> Option<&Definition<'a>> {
        let after = self
            .definitions
            .partition_point(|definition| definition.at <= at);
        let definition = self.definitions.get(after.checked_sub(1)?)?;
        definition.body.contains(&at).then_some(definition)
    }

    fn shows_its_arguments(
        &self,
        name: usize,
        owner: Option<&Definition<'a>>,
        lists: &Lists<'a>,
    ) -> bool {
        let code = self.code(name);
        lists.showing_arguments.contains(code)
            || code == "__VA_OPT__"
            || owner.is_some_and(|owner| owner.parameter(code).is_some())
            || name.checked_sub(1).is_some_and(|at| self.code(at) == "##")
    }

    fn search(
        &self,
        range: Range<usize>,
        owner: Option<&Definition<'a>>,
        lists: &Lists<'a>,
    ) -> Found {
        let mut found = Found::default();
        let rest = owner
            .filter(|owner| owner.is_variadic)
            .and_then(|owner| owner.parameters.last());
        let mut ends = Vec::new();
        let mut at = range.start;
        while at < range.end {
            let code = self.code(at);
            if ends.last() == Some(&at) {
                ends.pop();
            }
            found.a_comma |= code == "," && ends.is_empty();
            found.a_list |= rest == Some(&code) || lists.names.contains(code);
            found.a_parameter |= owner.is_some_and(|owner| owner.parameter(code).is_some())
                || lists.showing_arguments.contains(code) && self.code(at + 1) != "(";
            if code == "("
                && let Some(close) = self.partner(at)
            {
                let is_shown = self
                    .caller(at)
                    .is_some_and(|name| self.shows_its_arguments(name, owner, lists));
                if is_shown {
                    ends.push(close);
                } else {
                    at = close;
                }
            }
            at += 1;
        }
        found
    }
}
