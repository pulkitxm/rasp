use super::lists::Lists;
use super::{Definition, LITERAL, Source, is_a_word};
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
    pub starts_a_body: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Gap {
    Free,
    Touching,
    Spaced,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Becomes {
    Text,
    PartOfAName,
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
    pasting: FxHashSet<&'a str>,
    lists: Lists<'a>,
    glued: FxHashSet<&'a str>,
}

struct Paste<'a> {
    pieces: Vec<Option<String>>,
    owner: &'a str,
    end: usize,
    is_called: bool,
}

impl Paste<'_> {
    fn is_open(&self) -> bool {
        self.pieces.iter().all(Option::is_none)
    }

    fn makes(&self, name: &str) -> bool {
        let mut name = name;
        let mut pieces = self.pieces.as_slice();
        if let [Some(only)] = pieces {
            return name == only;
        }
        if let [Some(first), others @ ..] = pieces {
            let Some(rest) = name.strip_prefix(first.as_str()) else {
                return false;
            };
            (name, pieces) = (rest, others);
        }
        if let [others @ .., Some(last)] = pieces {
            let Some(rest) = name.strip_suffix(last.as_str()) else {
                return false;
            };
            (name, pieces) = (rest, others);
        }
        pieces.iter().flatten().all(|piece| {
            let found = name.split_once(piece.as_str());
            name = found.map_or(name, |(_, rest)| rest);
            found.is_some()
        })
    }
}

fn joined<'a>(parts: impl Iterator<Item = Option<&'a str>>) -> Vec<Option<String>> {
    let mut pieces: Vec<Option<String>> = Vec::new();
    for part in parts {
        match (pieces.last_mut(), part) {
            (Some(Some(piece)), Some(part)) => piece.push_str(part),
            _ => pieces.push(part.map(str::to_owned)),
        }
    }
    pieces
}

struct Argument {
    range: Range<usize>,
    is_expanded: bool,
}

struct Made<'p, 'a> {
    by_piece: FxHashMap<&'p str, Vec<&'p Paste<'a>>>,
    lengths: Vec<usize>,
    of_any_name: Vec<&'p Paste<'a>>,
}

impl<'p, 'a> Made<'p, 'a> {
    fn new(pastes: &'p [Paste<'a>]) -> Self {
        let mut by_piece: FxHashMap<&str, Vec<&Paste<'a>>> = FxHashMap::default();
        let mut of_any_name = Vec::new();
        for paste in pastes {
            match paste
                .pieces
                .iter()
                .flatten()
                .max_by_key(|piece| piece.len())
            {
                Some(piece) => by_piece.entry(piece).or_default().push(paste),
                None if paste.is_called => of_any_name.push(paste),
                None => {}
            }
        }
        let mut lengths: Vec<usize> = by_piece.keys().map(|piece| piece.len()).collect();
        lengths.sort_unstable();
        lengths.dedup();
        Self {
            by_piece,
            lengths,
            of_any_name,
        }
    }

    fn by(&self, name: &str) -> Vec<&'p Paste<'a>> {
        let mut makers = Vec::new();
        for &length in &self.lengths {
            for start in 0..(name.len() + 1).saturating_sub(length) {
                let pastes = name
                    .get(start..start + length)
                    .and_then(|piece| self.by_piece.get(piece));
                let making = pastes
                    .into_iter()
                    .flatten()
                    .filter(|paste| paste.makes(name));
                makers.extend(making.copied());
            }
        }
        makers
    }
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
        || text.contains("define") && includes_a_name(text)
}

fn includes_a_name(text: &str) -> bool {
    text.match_indices("include").any(|(at, word)| {
        let before = text.get(..at).unwrap_or_default();
        let after = text.get(at + word.len()..).unwrap_or_default();
        let before = before.trim_end_matches([' ', '\t']);
        (before.ends_with('#') || before.ends_with("%:"))
            && is_a_word(after.trim_start_matches([' ', '\t']))
    })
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

    fn pastes(&self) -> Vec<Paste<'a>> {
        let mut pastes = Vec::new();
        for definition in &self.definitions {
            let mut at = definition.body.start;
            while at < definition.body.end {
                if self.code(at + 1) != "##" {
                    at += 1;
                    continue;
                }
                let piece = |at: usize| {
                    let code = self.code(at);
                    let is_open = definition.is_variadic && code == ")"
                        || definition.parameter(code).is_some();
                    (!is_open).then_some(code)
                };
                let mut pieces = vec![piece(at)];
                while self.code(at + 1) == "##" && at + 2 < definition.body.end {
                    at += 2;
                    pieces.push(piece(at));
                }
                at += 1;
                pastes.push(Paste {
                    pieces: joined(pieces.into_iter()),
                    owner: definition.name,
                    end: at - 1,
                    is_called: at < definition.body.end && self.code(at) == "(",
                });
            }
        }
        pastes
    }

    fn quoted_parameters(&self) -> FxHashMap<&'a str, Quoted> {
        let mut macros: FxHashMap<&str, Quoted> = FxHashMap::default();
        for definition in &self.definitions {
            for at in definition.body.clone() {
                if matches!(self.code(at), "#" | "#@")
                    && definition.body.contains(&(at + 1))
                    && let Some(parameter) = definition.parameter(self.code(at + 1))
                {
                    let quoted = macros.entry(definition.name).or_default();
                    quoted.as_written.insert(parameter);
                    if self.code(at + 1) == "__VA_OPT__"
                        && let Some(close) = self.partner(at + 2)
                    {
                        let inner = at + 3..close.min(definition.body.end);
                        quoted
                            .expanded
                            .extend(inner.filter_map(|at| definition.parameter(self.code(at))));
                    }
                }
            }
        }
        macros
    }

    fn pasted_parameters(&self) -> FxHashMap<&'a str, Quoted> {
        let mut macros: FxHashMap<&str, Quoted> = FxHashMap::default();
        for definition in &self.definitions {
            let mut paste = |at: usize| {
                if let Some(parameter) = definition.parameter(self.code(at)) {
                    let quoted = macros.entry(definition.name).or_default();
                    quoted.as_written.insert(parameter);
                }
            };
            for at in definition.body.clone().skip(1) {
                if self.code(at) == "##" && self.code(at - 1) != "," {
                    paste(at - 1);
                    if definition.body.contains(&(at + 1)) {
                        paste(at + 1);
                    }
                }
            }
        }
        macros
    }

    fn quoting(&self, becomes: Becomes) -> Quoting<'a> {
        let mut quoting = Quoting {
            macros: match becomes {
                Becomes::Text => self.quoted_parameters(),
                Becomes::PartOfAName => self.pasted_parameters(),
            },
            ..Quoting::default()
        };
        if quoting.macros.is_empty() {
            return quoting;
        }
        quoting.lists = self.lists();
        quoting.glued = self.glued();
        let uses = self.uses();
        let pastes = self.pastes();
        let mut made = Made::new(&pastes);
        let mut makers = std::mem::take(&mut made.of_any_name);
        let mut whole = Vec::new();
        quoting.pasting = self.pasting(&quoting, &pastes, &made);
        let mut pasting = Vec::new();
        for &at in quoting
            .pasting
            .iter()
            .filter_map(|name| uses.places.get(name))
            .flatten()
        {
            pasting.extend(uses.owners.get(at));
            self.hand_on(at, &uses, &mut quoting.calls, &mut pasting);
        }
        let mut changed: Vec<&str> = quoting.macros.keys().copied().collect();
        let mut is_passed_on = false;
        let mut climbed = FxHashSet::default();
        while !changed.is_empty() && !is_late() {
            let mut readers = std::mem::take(&mut pasting);
            makers.extend(changed.iter().flat_map(|name| made.by(name)));
            for paste in makers.drain(..) {
                whole.push(paste.owner);
                if paste.is_called && quoting.calls.insert(paste.end) {
                    readers.extend(uses.owners.get(paste.end));
                }
            }
            for &at in changed
                .iter()
                .filter_map(|name| uses.places.get(name))
                .flatten()
            {
                let owner = uses.owners.get(at).copied().unwrap_or(usize::MAX);
                let is_called = self.code(at + 1) == "(";
                let mut is_the_result = true;
                if is_called {
                    readers.push(owner);
                    let quoted = quoting.macros.get(self.code(at));
                    if !quoted.is_some_and(|quoted| quoted.is_whole) {
                        continue;
                    }
                    is_the_result = self.hand_on(at, &uses, &mut quoting.calls, &mut readers);
                }
                let owner = self.definitions.get(owner).filter(|_| is_the_result);
                whole.extend(owner.map(|definition| definition.name));
                if !std::mem::replace(&mut is_passed_on, true) {
                    readers.extend(self.calls_of_parameters(&uses, &mut quoting.calls));
                }
                if is_called {
                    continue;
                }
                let mut opener = uses.openers.get(at).copied().unwrap_or(usize::MAX);
                while let Some(name) = self.caller(opener) {
                    if !climbed.insert(opener) {
                        break;
                    }
                    quoting.calls.insert(name);
                    readers.push(uses.owners.get(name).copied().unwrap_or(usize::MAX));
                    if !self.may_hand_on(name, &uses) || !self.ends_an_argument(name) {
                        break;
                    }
                    opener = uses.openers.get(opener).copied().unwrap_or(usize::MAX);
                }
            }
            readers.sort_unstable();
            readers.dedup();
            changed.clear();
            for name in whole.drain(..) {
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

    fn pasting(
        &self,
        quoting: &Quoting<'a>,
        pastes: &[Paste<'a>],
        made: &Made<'_, 'a>,
    ) -> FxHashSet<&'a str> {
        let users = self.users();
        let mut leading = FxHashSet::default();
        let mut pasting = FxHashSet::default();
        let of_any_name = pastes.iter().filter(|paste| paste.is_open());
        let mut queue: Vec<(&str, bool)> = of_any_name.map(|paste| (paste.owner, true)).collect();
        queue.extend(quoting.macros.keys().map(|name| (*name, false)));
        while let Some((name, is_pasting)) = queue.pop() {
            let is_new = leading.insert(name);
            if is_new {
                queue.extend(made.by(name).into_iter().map(|paste| (paste.owner, true)));
            }
            if is_pasting && pasting.insert(name) || is_new {
                let users = users.get(name).into_iter().flatten();
                queue
                    .extend(users.filter_map(|&index| {
                        Some((self.definitions.get(index)?.name, is_pasting))
                    }));
            }
        }
        pasting
    }

    fn hand_on(
        &self,
        at: usize,
        uses: &Uses<'a>,
        calls: &mut FxHashSet<usize>,
        owners: &mut Vec<usize>,
    ) -> bool {
        let mut inner = at;
        while self.ends_an_argument(inner) {
            let Some(&opener) = uses.openers.get(inner).filter(|at| **at != usize::MAX) else {
                return true;
            };
            inner = opener;
            if let Some(name) = self.caller(opener) {
                if !self.may_hand_on(name, uses) {
                    return false;
                }
                if calls.insert(name) {
                    owners.extend(uses.owners.get(name));
                }
                inner = name;
            }
        }
        false
    }

    fn may_hand_on(&self, name: usize, uses: &Uses<'a>) -> bool {
        let code = self.code(name);
        let is_a_parameter = || {
            let owner = uses.owners.get(name).copied().unwrap_or(usize::MAX);
            let definition = self.definitions.get(owner);
            definition.is_some_and(|definition| definition.parameter(code).is_some())
        };
        self.by_name.contains_key(code)
            || code == "__VA_OPT__"
            || name.checked_sub(1).is_some_and(|at| self.code(at) == "##")
            || is_a_parameter()
    }

    fn glued(&self) -> FxHashSet<&'a str> {
        let is_glued = |definition: &&Definition<'a>| {
            let last = definition.parameters.last();
            definition.is_variadic
                && definition
                    .body
                    .clone()
                    .any(|at| self.code(at) == "##" && last == Some(&self.code(at + 1)))
        };
        let glued = self.definitions.iter().filter(is_glued);
        glued.map(|definition| definition.name).collect()
    }

    pub(super) fn caller(&self, opener: usize) -> Option<usize> {
        let mut before = opener.checked_sub(1)?;
        while self.code(before) == ")" {
            before = self.partner(before)?.checked_sub(1)?;
        }
        self.is_name(before).then_some(before)
    }

    fn ends_an_argument(&self, at: usize) -> bool {
        let mut next = if self.code(at) == "(" { at } else { at + 1 };
        while self.code(next) == "("
            && let Some(close) = self.partner(next)
        {
            next = close + 1;
        }
        matches!(self.code(next), "" | ")" | "," | "(" | "#" | "##") || self.is_name(next)
    }

    fn calls_of_parameters(&self, uses: &Uses<'a>, calls: &mut FxHashSet<usize>) -> Vec<usize> {
        let mut callers = Vec::new();
        for (index, definition) in self.definitions.iter().enumerate() {
            for at in definition.body.clone() {
                if definition.parameter(self.code(at)).is_none() {
                    continue;
                }
                let mut name = Some(at);
                let mut inner = at;
                loop {
                    if let Some(name) = name
                        && self.takes_a_result(name, name == at)
                        && calls.insert(name)
                    {
                        callers.push(index);
                    }
                    let opener = uses.openers.get(inner).filter(|at| **at != usize::MAX);
                    let Some(&opener) = opener.filter(|_| self.ends_an_argument(inner)) else {
                        break;
                    };
                    name = self.caller(opener);
                    if name.is_some_and(|name| !self.may_hand_on(name, uses)) {
                        break;
                    }
                    inner = name.unwrap_or(opener);
                }
            }
        }
        callers
    }

    fn takes_a_result(&self, name: usize, is_the_name: bool) -> bool {
        let next = if is_the_name {
            Some(name + 1)
        } else {
            self.partner(name + 1).map(|close| close + 1)
        };
        next.is_some_and(|next| self.code(next) == "(")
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
        let is_pasting = quoting.pasting.contains(name);
        if quoted.is_none() && !is_passed && !is_pasting {
            return Vec::new();
        }
        if self.code(at + 1) != "(" || self.named(name).any(|(_, known)| known.at == at) {
            return Vec::new();
        }
        let Some(close) = self.partner(at + 1) else {
            return Vec::new();
        };
        let is_whole = is_passed || quoted.is_some_and(|quoted| quoted.is_whole);
        let mut arguments = Vec::new();
        if is_whole || is_pasting {
            let mut open = close + 1;
            while self.code(open) == "("
                && let Some(close) = self.partner(open)
            {
                arguments.push(Argument {
                    range: open + 1..close,
                    is_expanded: true,
                });
                open = close + 1;
            }
        }
        if is_whole || is_pasting && self.named(name).any(|(_, known)| !known.is_called()) {
            let is_only_passed = !is_pasting && !quoted.is_some_and(|quoted| quoted.is_whole);
            let names_alone = if is_only_passed {
                self.names_alone(at, close, quoted, &quoting.lists)
            } else {
                Vec::new()
            };
            let mut start = at + 2;
            for &alone in &names_alone {
                arguments.push(Argument {
                    range: start..alone,
                    is_expanded: true,
                });
                start = alone + 1;
            }
            arguments.push(Argument {
                range: start..close,
                is_expanded: true,
            });
            if !names_alone.is_empty() {
                arguments.push(Argument {
                    range: at + 2..close,
                    is_expanded: false,
                });
            }
        }
        let Some(quoted) = quoted.filter(|_| !is_whole) else {
            return arguments;
        };
        let written = self.written_arguments(at + 2, close);
        let list = written
            .iter()
            .position(|range| self.may_be_a_list(range.clone(), &quoting.lists));
        for (index, range) in written.iter().enumerate() {
            let holds = |indexes: &FxHashSet<usize>| {
                indexes.contains(&index)
                    || list.is_some_and(|list| list <= index)
                        && indexes.iter().any(|quoted| *quoted > index)
            };
            let is_expanded = holds(&quoted.expanded);
            if is_expanded || holds(&quoted.as_written) {
                arguments.push(Argument {
                    range: range.clone(),
                    is_expanded,
                });
            }
        }
        for (_, definition) in self.named(name) {
            let rest = definition.parameters.len().wrapping_sub(1);
            let is_expanded = quoted.expanded.contains(&rest);
            if !definition.is_variadic || !is_expanded && !quoted.as_written.contains(&rest) {
                continue;
            }
            let first = list.map_or(rest, |list| list.min(rest));
            if let Some(range) = written.get(first) {
                let takes_the_comma = first > 0 && quoting.glued.contains(name);
                arguments.push(Argument {
                    range: range.start - usize::from(takes_the_comma)..close,
                    is_expanded,
                });
            }
        }
        arguments
    }

    fn names_alone(
        &self,
        at: usize,
        close: usize,
        quoted: Option<&Quoted>,
        lists: &Lists<'a>,
    ) -> Vec<usize> {
        let is_alone = |range: &Range<usize>| {
            let mut known = self.named(self.code(range.start)).peekable();
            range.len() == 1
                && known.peek().is_some()
                && known.all(|(_, definition)| definition.is_called())
        };
        let written = self.written_arguments(at + 2, close);
        if written
            .iter()
            .any(|range| !is_alone(range) && self.may_be_a_list(range.clone(), lists))
        {
            return Vec::new();
        }
        let is_variadic = self
            .named(self.code(at))
            .any(|(_, known)| known.is_variadic);
        let is_expanded = |index: usize| {
            quoted.is_some_and(|quoted| {
                quoted.expanded.contains(&index) || is_variadic && !quoted.expanded.is_empty()
            })
        };
        let alone = written.iter().enumerate();
        alone
            .filter(|(index, range)| !is_expanded(*index) && is_alone(range))
            .map(|(_, range)| range.start)
            .collect()
    }

    fn written_arguments(&self, start: usize, close: usize) -> Vec<Range<usize>> {
        let mut written = Vec::new();
        let mut start = start;
        let mut at = start;
        while at <= close {
            let code = self.code(at);
            if at == close || code == "," {
                written.push(start..at);
                start = at + 1;
            }
            at = match self.partner(at) {
                Some(partner) if code == "(" && partner < close => partner + 1,
                _ => at + 1,
            };
        }
        written
    }

    fn quoted_options(&self) -> Vec<Argument> {
        let places = self
            .definitions
            .iter()
            .filter(|definition| definition.is_variadic)
            .flat_map(|definition| definition.body.clone())
            .filter(|&at| self.code(at) == "#" && self.code(at + 1) == "__VA_OPT__");
        places
            .filter_map(|at| {
                Some(Argument {
                    range: at + 3..self.partner(at + 2)?,
                    is_expanded: false,
                })
            })
            .collect()
    }

    fn included_names(&self) -> Vec<Argument> {
        let includes = self.words.iter().enumerate().filter(|(at, word)| {
            word.breaks
                && word.code == "#"
                && matches!(self.code(at + 1), "include" | "include_next" | "import")
                && self.by_name.contains_key(self.code(at + 2))
        });
        includes
            .map(|(at, _)| Argument {
                range: at + 2..self.end_of_line(at + 1),
                is_expanded: true,
            })
            .collect()
    }

    fn ranges(&self, becomes: Becomes) -> Vec<Range<usize>> {
        let quoting = self.quoting(becomes);
        let mut arguments = match becomes {
            Becomes::Text => self.included_names(),
            Becomes::PartOfAName => Vec::new(),
        };
        if !quoting.macros.is_empty() {
            if becomes == Becomes::Text {
                arguments.extend(self.quoted_options());
            }
            arguments.extend(self.quoted_within(0..self.words.len(), &quoting));
        }
        let mut ranges = Vec::new();
        let mut seen = FxHashSet::default();
        let mut queue = Vec::new();
        for argument in arguments {
            if argument.is_expanded {
                queue.extend(argument.range.clone());
            }
            ranges.push(argument.range);
        }
        let mut words = FxHashSet::default();
        while let Some(at) = queue.pop() {
            words.insert(self.code(at));
            for (index, definition) in self.named(self.code(at)) {
                if seen.insert(index) {
                    queue.extend(definition.body.clone());
                    ranges.push(definition.body.clone());
                }
            }
        }
        if words.contains("##") {
            let may_be_made = |value: &Definition<'_>| {
                value.parameters.is_empty()
                    || value.name.char_indices().skip(1).any(|(at, _)| {
                        let (start, end) = value.name.split_at(at);
                        words.contains(start) || words.contains(end)
                    })
            };
            let values = self.definitions.iter().enumerate();
            ranges.extend(
                values
                    .filter(|(index, value)| !seen.contains(index) && may_be_made(value))
                    .map(|(_, value)| value.body.clone()),
            );
        }
        ranges.retain(|range| !range.is_empty());
        ranges.sort_unstable_by_key(|range| (range.start, range.end));
        ranges.dedup();
        ranges
    }

    fn is_beside_a_paste(&self, at: usize) -> bool {
        let paste = if self.code(at) == "##" {
            at
        } else {
            at.wrapping_sub(1)
        };
        self.code(paste) == "##"
            && paste
                .checked_sub(1)
                .is_some_and(|before| self.code(before) != ",")
            && self
                .definition_around(paste)
                .is_some_and(|definition| definition.body.contains(&at))
    }

    pub fn spelled(&self) -> Vec<Spelled> {
        let mut gaps: FxHashMap<usize, (Gap, bool)> = FxHashMap::default();
        for range in self.ranges(Becomes::Text) {
            let holds_statements = range
                .clone()
                .any(|at| matches!(self.code(at), "{" | "}" | ";"));
            for at in range.clone() {
                let gap = if at == range.start || self.is_beside_a_paste(at) {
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
        let bodies: FxHashSet<usize> = self
            .definitions
            .iter()
            .map(|definition| definition.body.start)
            .collect();
        let mut spelled: Vec<Spelled> = gaps
            .into_iter()
            .filter_map(|(at, (gap, holds_statements))| {
                let word = self.words.get(at)?;
                Some(Spelled {
                    start: word.start,
                    end: word.end,
                    gap,
                    holds_statements,
                    starts_a_body: bodies.contains(&at),
                })
            })
            .collect();
        spelled.sort_unstable_by_key(|word| word.start);
        spelled
    }

    fn joined_words(&self) -> impl Iterator<Item = Range<usize>> {
        self.definitions.iter().flat_map(|definition| {
            let body = definition.body.clone();
            let hashes = body.clone().filter(|&at| self.code(at) == "##");
            hashes
                .flat_map(|at| [at.saturating_sub(1), at + 1])
                .filter(move |at| body.contains(at))
                .map(|at| at..at + 1)
        })
    }

    #[must_use]
    pub fn places_to_keep(&self) -> Vec<Range<usize>> {
        let mut ranges = self.ranges(Becomes::Text);
        ranges.extend(self.ranges(Becomes::PartOfAName));
        ranges.extend(self.joined_words());
        ranges.sort_unstable_by_key(|range| range.start);
        let mut places: Vec<Range<usize>> = Vec::new();
        for range in ranges {
            let (Some(first), Some(last)) =
                (self.words.get(range.start), self.words.get(range.end - 1))
            else {
                continue;
            };
            match places.last_mut() {
                Some(known) if first.start < known.end => known.end = known.end.max(last.end),
                _ => places.push(first.start..last.end),
            }
        }
        places
    }

    pub fn places_of_quoted_macros(&self) -> Vec<usize> {
        let mut places: Vec<usize> = self
            .ranges(Becomes::Text)
            .into_iter()
            .flatten()
            .filter(|&at| self.by_name.contains_key(self.code(at)))
            .filter_map(|at| self.words.get(at))
            .map(|word| word.start)
            .collect();
        places.sort_unstable();
        places
    }

    pub fn quoted_texts(&self) -> Vec<String> {
        let text = |range: Range<usize>| {
            let mut text = String::new();
            for at in range.clone() {
                if at > range.start && !self.touches(at) && !self.is_beside_a_paste(at) {
                    text.push(' ');
                }
                text.push_str(self.code(at));
            }
            text
        };
        self.ranges(Becomes::Text).into_iter().map(text).collect()
    }

    pub fn pasted_texts(&self) -> Vec<String> {
        let text = |range: Range<usize>| {
            let words = self.words.get(range).unwrap_or_default();
            let mut codes: Vec<&str> = words
                .iter()
                .map(|word| {
                    if word.kind.is_string_literal() {
                        LITERAL
                    } else {
                        word.code
                    }
                })
                .collect();
            codes.dedup_by(|next, last| *next == LITERAL && *last == LITERAL);
            codes.join(" ")
        };
        let ranges = self.ranges(Becomes::PartOfAName);
        ranges
            .into_iter()
            .chain(self.joined_words())
            .map(text)
            .collect()
    }
}
