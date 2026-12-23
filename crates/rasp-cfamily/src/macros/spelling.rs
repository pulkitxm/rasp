use super::{Definition, Source};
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
}

type Macros<'a> = FxHashMap<&'a str, Quoted>;

struct Argument {
    range: Range<usize>,
    is_expanded: bool,
}

pub fn may_quote(text: &str) -> bool {
    let mut goes_on = false;
    text.contains("define")
        && text.split('\n').any(|line| {
            let rest = if std::mem::take(&mut goes_on) {
                line
            } else {
                let Some(rest) = line.trim_start().strip_prefix('#') else {
                    return false;
                };
                if !rest.trim_start().starts_with("define") {
                    return false;
                }
                rest
            };
            goes_on = line.trim_end().ends_with('\\');
            rest.contains('#')
        })
}

impl<'a> Source<'a> {
    fn quoting(&self) -> Macros<'a> {
        let mut macros = Macros::default();
        let mut queue = Vec::new();
        for (index, definition) in self.definitions.iter().enumerate() {
            for at in definition.body.clone() {
                if matches!(self.code(at), "#" | "%:")
                    && definition.body.contains(&(at + 1))
                    && let Some(parameter) = definition.parameter(self.code(at + 1))
                {
                    let quoted = macros.entry(definition.name).or_default();
                    quoted.as_written.insert(parameter);
                    queue.push(index);
                }
            }
        }
        if macros.is_empty() {
            return macros;
        }
        let users = self.users();
        while let Some(index) = queue.pop() {
            let Some(name) = self.definitions.get(index).map(|found| found.name) else {
                continue;
            };
            for &user in users.get(name).into_iter().flatten() {
                let Some(definition) = self.definitions.get(user) else {
                    continue;
                };
                let handed_on = self.handed_on(definition, &macros);
                if handed_on.is_empty() {
                    continue;
                }
                let quoted = macros.entry(definition.name).or_default();
                let known = quoted.expanded.len();
                quoted.expanded.extend(handed_on);
                if quoted.expanded.len() > known {
                    queue.push(user);
                }
            }
        }
        macros
    }

    fn handed_on(&self, definition: &Definition<'a>, macros: &Macros<'a>) -> Vec<usize> {
        self.quoted_within(definition.body.clone(), macros)
            .into_iter()
            .flat_map(|argument| argument.range)
            .filter_map(|at| definition.parameter(self.code(at)))
            .collect()
    }

    fn quoted_within(&self, range: Range<usize>, macros: &Macros<'a>) -> Vec<Argument> {
        let mut found: Vec<Argument> = Vec::new();
        let mut is_quoted = FxHashSet::default();
        for at in range {
            if is_quoted.contains(&at) {
                continue;
            }
            for argument in self.quoted_arguments(at, macros) {
                is_quoted.extend(argument.range.clone());
                found.push(argument);
            }
        }
        found
    }

    fn quoted_arguments(&self, at: usize, macros: &Macros<'a>) -> Vec<Argument> {
        let name = self.code(at);
        let Some(quoted) = macros.get(name) else {
            return Vec::new();
        };
        if self.code(at + 1) != "(" || self.named(name).any(|(_, known)| known.at == at) {
            return Vec::new();
        }
        let Some(close) = self.partner(at + 1) else {
            return Vec::new();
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
        let macros = self.quoting();
        if macros.is_empty() {
            return Vec::new();
        }
        let mut ranges = Vec::new();
        let mut seen = FxHashSet::default();
        let mut queue = Vec::new();
        for argument in self.quoted_within(0..self.words.len(), &macros) {
            if argument.is_expanded {
                queue.extend(argument.range.clone());
            }
            ranges.push(argument.range);
        }
        while let Some(at) = queue.pop() {
            for (index, definition) in self.named(self.code(at)) {
                if seen.insert(index) {
                    queue.extend(definition.body.clone());
                    ranges.push(definition.body.clone());
                }
            }
        }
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
