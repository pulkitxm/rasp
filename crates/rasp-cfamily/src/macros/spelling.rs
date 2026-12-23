use super::{Definition, Source};
use crate::budget::is_late;
use crate::passes::splits_a_word;
use rustc_hash::{FxHashMap, FxHashSet};
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spelled {
    pub start: usize,
    pub end: usize,
    pub gap: Gap,
    pub holds_statements: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Gap {
    Free,
    Touching,
    Spaced,
}

#[derive(Debug, Default)]
struct Quoted {
    as_written: FxHashSet<usize>,
    expanded: FxHashSet<usize>,
    is_whole: bool,
}

#[derive(Default)]
struct Quoting<'a> {
    macros: FxHashMap<&'a str, Quoted>,
    calls: FxHashSet<usize>,
}

struct Argument {
    range: Range<usize>,
    is_expanded: bool,
}

fn defines_with_a_hash(rest: &str) -> bool {
    let mut end = 0;
    for line in rest.split_inclusive('\n') {
        end += line.len();
        if !line.trim_end().ends_with('\\') {
            break;
        }
    }
    let line = rest.get(..end).unwrap_or_default();
    line.contains('#') || line.contains("%:") || line.contains("/*")
}

pub fn may_quote(text: &str) -> bool {
    text.match_indices("define")
        .filter_map(|(at, _)| text.get(at..))
        .any(defines_with_a_hash)
        || splits_a_word(text) && text.contains('#')
}

struct Uses<'a> {
    places: FxHashMap<&'a str, Vec<usize>>,
    owners: Vec<usize>,
    openers: Vec<usize>,
}

impl<'a> Source<'a> {
    fn uses(&self) -> Uses<'a> {
        let mut uses = Uses {
            places: FxHashMap::default(),
            owners: vec![usize::MAX; self.words.len()],
            openers: vec![usize::MAX; self.words.len()],
        };
        for (index, definition) in self.definitions.iter().enumerate() {
            for owner in uses
                .owners
                .get_mut(definition.at..definition.body.end)
                .into_iter()
                .flatten()
            {
                *owner = index;
            }
        }
        let mut open = Vec::new();
        for (at, opener) in uses.openers.iter_mut().enumerate() {
            let code = self.code(at);
            if matches!(code, ")" | "}") {
                open.pop();
            }
            *opener = open.last().copied().unwrap_or(usize::MAX);
            match code {
                "(" => open.push(at),
                "{" => open.push(usize::MAX),
                _ => {}
            }
            if self.by_name.contains_key(code) && !self.only_asks_for(at) {
                uses.places.entry(code).or_default().push(at);
            }
        }
        for definition in &self.definitions {
            if let Some(places) = uses.places.get_mut(definition.name)
                && let Ok(at) = places.binary_search(&definition.at)
            {
                places.remove(at);
            }
        }
        uses
    }

    fn only_asks_for(&self, at: usize) -> bool {
        let before = at.checked_sub(1).map_or("", |before| self.code(before));
        let earlier = at.checked_sub(2).map_or("", |earlier| self.code(earlier));
        matches!(
            before,
            "ifdef" | "ifndef" | "elifdef" | "elifndef" | "undef" | "defined" | "define"
        ) || before == "(" && earlier == "defined"
    }

    fn quoting(&self) -> Quoting<'a> {
        let mut quoting = Quoting::default();
        for definition in &self.definitions {
            for at in definition.body.clone() {
                if self.code(at) == "#"
                    && definition.body.contains(&(at + 1))
                    && let Some(parameter) = definition.parameter(self.code(at + 1))
                {
                    let quoted = quoting.macros.entry(definition.name).or_default();
                    quoted.as_written.insert(parameter);
                }
            }
        }
        if quoting.macros.is_empty() {
            return quoting;
        }
        let uses = self.uses();
        let mut changed: Vec<&str> = quoting.macros.keys().copied().collect();
        let mut is_passed_on = false;
        while !changed.is_empty() && !is_late() {
            let mut readers = Vec::new();
            let mut whole = Vec::new();
            for &at in changed
                .iter()
                .filter_map(|name| uses.places.get(name))
                .flatten()
            {
                let owner = uses.owners.get(at).copied().unwrap_or(usize::MAX);
                if self.code(at + 1) == "(" {
                    readers.push(owner);
                    continue;
                }
                whole.extend(
                    self.definitions
                        .get(owner)
                        .map(|definition| definition.name),
                );
                if !std::mem::replace(&mut is_passed_on, true) {
                    readers.extend(self.calls_of_parameters(&mut quoting.calls));
                }
                let mut opener = uses.openers.get(at).copied().unwrap_or(usize::MAX);
                while let Some(name) = opener.checked_sub(1).filter(|&name| self.is_name(name)) {
                    if !quoting.calls.insert(name) {
                        break;
                    }
                    readers.push(uses.owners.get(name).copied().unwrap_or(usize::MAX));
                    opener = uses.openers.get(opener).copied().unwrap_or(usize::MAX);
                }
            }
            readers.sort_unstable();
            readers.dedup();
            changed.clear();
            for name in whole {
                let quoted = quoting.macros.entry(name).or_default();
                if !std::mem::replace(&mut quoted.is_whole, true) {
                    changed.push(name);
                }
            }
            for definition in readers
                .iter()
                .filter_map(|&index| self.definitions.get(index))
            {
                let handed_on = self.handed_on(definition, &quoting);
                if handed_on.is_empty() {
                    continue;
                }
                let quoted = quoting.macros.entry(definition.name).or_default();
                let known = quoted.expanded.len();
                quoted.expanded.extend(handed_on);
                if quoted.expanded.len() > known {
                    changed.push(definition.name);
                }
            }
        }
        quoting
    }

    fn calls_of_parameters(&self, calls: &mut FxHashSet<usize>) -> Vec<usize> {
        let mut callers = Vec::new();
        for (index, definition) in self.definitions.iter().enumerate() {
            for at in definition.body.clone() {
                if self.code(at + 1) == "(" && definition.parameter(self.code(at)).is_some() {
                    calls.insert(at);
                    callers.push(index);
                }
            }
        }
        callers
    }

    fn handed_on(&self, definition: &Definition<'a>, quoting: &Quoting<'a>) -> Vec<usize> {
        self.quoted_within(definition.body.clone(), quoting)
            .into_iter()
            .flat_map(|argument| argument.range)
            .filter_map(|at| definition.parameter(self.code(at)))
            .collect()
    }

    fn quoted_within(&self, range: Range<usize>, quoting: &Quoting<'a>) -> Vec<Argument> {
        let mut found: Vec<Argument> = Vec::new();
        let mut is_quoted = FxHashSet::default();
        for at in range {
            if is_quoted.contains(&at) {
                continue;
            }
            for argument in self.quoted_arguments(at, quoting) {
                is_quoted.extend(argument.range.clone());
                found.push(argument);
            }
        }
        found
    }

    fn quoted_arguments(&self, at: usize, quoting: &Quoting<'a>) -> Vec<Argument> {
        let name = self.code(at);
        let quoted = quoting.macros.get(name);
        let is_passed = quoting.calls.contains(&at);
        if quoted.is_none() && !is_passed {
            return Vec::new();
        }
        if self.code(at + 1) != "(" || self.named(name).any(|(_, known)| known.at == at) {
            return Vec::new();
        }
        let Some(close) = self.partner(at + 1) else {
            return Vec::new();
        };
        let Some(quoted) = quoted.filter(|quoted| !is_passed && !quoted.is_whole) else {
            return vec![Argument {
                range: at + 2..close,
                is_expanded: true,
            }];
        };
        let rest = self
            .named(name)
            .filter(|(_, definition)| definition.is_variadic)
            .map(|(_, definition)| definition.parameters.len() - 1)
            .min();
        let mut arguments = Vec::new();
        let mut start = at + 2;
        let mut index = 0;
        let mut at = start;
        while at <= close {
            let code = self.code(at);
            if at == close || code == "," && rest.is_none_or(|rest| index < rest) {
                let is_expanded = quoted.expanded.contains(&index);
                if is_expanded || quoted.as_written.contains(&index) {
                    arguments.push(Argument {
                        range: start..at,
                        is_expanded,
                    });
                }
                start = at + 1;
                index += 1;
            }
            at = match self.partner(at) {
                Some(partner) if code == "(" => partner + 1,
                _ => at + 1,
            };
        }
        arguments
    }

    fn quoted_ranges(&self) -> Vec<Range<usize>> {
        let quoting = self.quoting();
        if quoting.macros.is_empty() {
            return Vec::new();
        }
        let mut ranges = Vec::new();
        let mut seen = FxHashSet::default();
        let mut queue = Vec::new();
        for argument in self.quoted_within(0..self.words.len(), &quoting) {
            if argument.is_expanded {
                queue.extend(argument.range.clone());
            }
            ranges.push(argument.range);
        }
        let mut pastes = false;
        while let Some(at) = queue.pop() {
            pastes |= self.code(at) == "##";
            for (index, definition) in self.named(self.code(at)) {
                if seen.insert(index) {
                    queue.extend(definition.body.clone());
                    ranges.push(definition.body.clone());
                }
            }
        }
        if pastes {
            let values = self.definitions.iter().enumerate();
            ranges.extend(
                values
                    .filter(|(index, value)| value.parameters.is_empty() && !seen.contains(index))
                    .map(|(_, value)| value.body.clone()),
            );
        }
        ranges.retain(|range| !range.is_empty());
        ranges
    }

    pub fn spelled(&self) -> Vec<Spelled> {
        let mut gaps: FxHashMap<usize, (Gap, bool)> = FxHashMap::default();
        for range in self.quoted_ranges() {
            let holds_statements = range
                .clone()
                .any(|at| matches!(self.code(at), "{" | "}" | ";"));
            for at in range.clone() {
                let gap = if at == range.start {
                    Gap::Free
                } else if self.touches(at) {
                    Gap::Touching
                } else {
                    Gap::Spaced
                };
                let known = gaps.entry(at).or_insert((gap, holds_statements));
                *known = (gap.max(known.0), holds_statements || known.1);
            }
        }
        let mut spelled: Vec<Spelled> = gaps
            .into_iter()
            .filter_map(|(at, (gap, holds_statements))| {
                let word = self.words.get(at)?;
                Some(Spelled {
                    start: word.start,
                    end: word.end,
                    gap,
                    holds_statements,
                })
            })
            .collect();
        spelled.sort_unstable_by_key(|word| word.start);
        spelled
    }

    #[must_use]
    pub fn quoted_places(&self) -> Vec<Range<usize>> {
        let mut places: Vec<Range<usize>> = Vec::new();
        for word in self.spelled() {
            match places.last_mut() {
                Some(last) if word.gap != Gap::Free => last.end = word.end,
                _ => places.push(word.start..word.end),
            }
        }
        places
    }

    pub fn quoted_texts(&self) -> Vec<String> {
        let mut ranges = self.quoted_ranges();
        ranges.sort_unstable_by_key(|range| (range.start, range.end));
        ranges.dedup();
        ranges
            .into_iter()
            .map(|range| {
                let mut text = String::new();
                for at in range.clone() {
                    if at > range.start && !self.touches(at) {
                        text.push(' ');
                    }
                    text.push_str(self.code(at));
                }
                text
            })
            .collect()
    }
}
